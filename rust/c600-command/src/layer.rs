//! The command layer for one session: invocations, receipts, the preview slot, the commit steps, undo and redo.
//!
//! Chapter 08 section 7's commit steps run in [`CommandLayer::invoke`] for `operation.execute`, in this order: the
//! retry lookup (KN5.21, before lane admission or a token is consumed); the envelope's epoch, the caller's rights and
//! the argument form; the token's authenticator, session, epoch and nonce (step 3); commit-lane admission (step 4);
//! the token's binding to this invocation, and its preview against the pending one and its literal (step 5);
//! `fresh(p)` (step 6); the head hash (step 7); the protection recheck (step 8); the durable transaction (step 9);
//! adoption (step 10). Step 1 is the shell's gate and step 2 its minting ([`crate::Shell`]). A refusal at any step
//! leaves every digest and counter unchanged (CT-ONE-11).
//!
//! `session.undo` and `session.redo` take LI.9's hint and a token and use the commit lane with no `not_busy` gate
//! (KN5.20). They follow M6's move tree: every commit adds a node (keyed by its action order) under the head, every
//! undoable action (a commit, a `protection.orbit.set`, a `protection.policy.set` or a record write) pushes its order
//! on the undo stack of its own history (below) and drops the redo stack there, and an undo or redo inverts or repeats
//! the change on top of its stack. A head change derives the inverse of the node's recipe, or the recipe again, from the
//! current state through the kernel under the protection set and policy in force (LI.26's normal permission path) and
//! adopts the result only when it reaches the recorded node; a protection change that releases an orbit needs `confirm`.
//! The journal keeps recipes, digests, protected orbits, policies and record values, not states.
//!
//! ADR-D01.14's layout history (owner, 22 November 2026, item 4; draft) sits beside that move history:
//! [`LAYOUT_UNDO_ROW`] and [`LAYOUT_REDO_ROW`] take the same hint and token and step only the completions of workspace
//! rows whose undo class is `layout` (`UndoClass::Layout`), which `session.undo` and `session.redo` never reach. Each
//! history keeps its own undo and redo stacks over the shared change map, and a step of one cuts the other's actions
//! that wrote one of its records, so no record is held by both. A layout step journals as a workspace transaction and
//! its undo or redo as an undo or redo whose row names the history, so a replay rebuilds both. While the explore state
//! ([`EXPLORE_ROW`]; ADR-D01.39) is on, every commit row but the two layout rows and the two desk rows is refused with
//! `KN5:capability.commits_paused` before its token is spent; the state is transient and a restart clears it.
//!
//! The desk has a third one (ADR-D01.14 as amended; owner, 31 December 2026): a change of the row of steps, of macros,
//! roles and records goes into it, which is every action of a row whose undo class is `workspace`
//! (`UndoClass::Workspace`), and [`DESK_UNDO_ROW`] and [`DESK_REDO_ROW`] step it. So the move history holds commits
//! only, and a change of the draft throws no undone commit away. A change of the locks or of their policy, and an
//! arrangement by hand, stand in no history: no undo and no redo opens or closes a lock. The transaction says where it
//! stands ([`Transaction::history`]), and a replay goes by that and never by the table: the changes of an older journal
//! stay in the move history, where `session.undo` takes them back in their turn. When a new change of the desk writes a
//! record that such an older change wrote, the older one goes over to the history of the desk with it
//! ([`CommandLayer::take_over`]), so that it can still be taken back and no record is held by two histories.
//!
//! The protection policy ([`CommandLayer::policy`]) is Net from a session's start; `protection.policy.set`
//! ([`POLICY_ROW`]) switches it. Net judges the end of the complete operation; Strict judges every executed literal
//! prefix, so a word with an identity net map can pass Net and fail Strict (KN2.7, LB2.3). The policy in force decides
//! how a preview is built, how step 8 judges it again, and how an undo or redo derives its path.
//!
//! Only an action that moves the puzzle advances the state revision, ends the pending preview and cancels the jobs that
//! read the revision it replaces, except file jobs (KN5.18). A protection or policy change advances the workspace and
//! protection revisions, and a record write or a workspace completion the workspace revision; they keep the preview
//! slot and the jobs, and every durable action takes the next action order (LI.9). The inverse of a protection or
//! policy change or of a record write is a workspace inverse (`UndoClass::Workspace`): it answers `committed` with
//! equal puzzle hashes, the head and the state revision unchanged, and advances the workspace revision and the versions
//! it touches (KN5.20, LI.26).
//!
//! A preview is computed from inputs of its own ([`computing`]; K2 P4, draft), by [`CommandLayer::run_jobs`] where it
//! stands or, for a long word, by a host's worker, which the layer never waits for.
//!
//! KN5's stage 3, the workspace store ([`crate::workspace`]): `workspace.set` ([`RECORD_ROW`]) writes one record, and
//! a draft `{"record": name}` previews the letters the record holds, with the record's content digest and version in
//! its draft digest (KN0.8), after the host's provenance reader admits the record's block (KN5.26) with the part
//! blocks the session keeps (CT-BND-27; [`crate::workspace`]). LB7.2's work
//! sheets ([`crate::worksheet`]) are records too: `worksheet.save` writes one from a draft record, and `worksheet.load`
//! places its piece roles again and writes it again, so a preview of the sheet goes stale (CT-LB2-03). KN5's stage 5
//! ([`crate::frame`]): [`CommandLayer::present`] reads the adapter's frame reports, only a frame that shows the pending
//! preview through the built-in chain presents it, and a word commit's token binds that frame's stamp (ONE.41).
//!
//! `twist.apply` ([`TWIST_ROW`]) is a live twist (ONE.46, ONE.78): a commit with no preview whose token binds the state
//! and protection revisions (LI.6). Its `cap` and `rotation` carry KN3.7's exact request binding ([`crate::twist`]),
//! which the layer resolves against the twist menu the host pinned ([`CommandLayer::pin_menu`]); on 600-cell-Full the
//! resolved item becomes its retained word, which the kernel derives under the protection policy in force at the
//! current revision. Like a word commit it ends the pending preview and cancels the jobs that read the replaced
//! revision, except file jobs (LI.32).
//!
//! `jumble.on` ([`JUMBLE_ON_ROW`]) is A5's entry (ONE.54, ONE.55, ONE.80; draft): a crossing commit from Jumble off
//! into Jumble on under the pinned menu ([`crate::jumble`]). Its witness (JI.25, JI.26) is the active exit's root when
//! the path from the head climbs through retained commits only to an exit: the retained suffix from the exit to the
//! head, replayed in the jumbling engine from the exit's own poses, which must have been made under the pinned menu
//! (`KN1:input.identity_mismatch`). With no active exit it is the solved witness, the chronological literal retained
//! path from the session's start, which must be solved, to the head, replayed from solved. Labels alone are refused
//! (`KN5:input.jumble_on_labels_only`). The crossing is a node of the move tree that holds no retained recipe; the
//! revision's mode becomes [`JUMBLE_ON_MODE`] and its digest the pose digest. With Jumble on, the retained workflow's
//! rows (`operation.execute`, `twist.apply`), a retained draft of `operation.preview` and `jumble.on` itself are refused
//! with `KN5:input.retained_tool_needs_jumble_off` (LG2.8); `jumble.twist.menu`, a preview of a menu word and the
//! protection, policy and record rows stay. An undo of the entry returns to the exact Jumble off state before it, and a redo makes the same entry again,
//! which must reach the same poses and record (ONE.81, JI.27, JI.29, FP.31).
//!
//! `jumble.twist.menu` ([`JUMBLE_TWIST_ROW`]) is JI.35's menu twist (FP.31, JI.27; draft), live like `twist.apply`: its
//! `letter` carries KN3.7's binding without its cap, resolved against the pinned menu. With Jumble off a retained item
//! commits its retained word as `twist.apply` does, and a jumble item is refused
//! (`KN5:input.menu_word_needs_jumble_on`). With Jumble on every item is a pose move, journaled as `jumble_move`
//! ([`TransactionKind::JumbleMove`]): a node of the move tree that holds the item's exact twist, derived in the
//! jumbling engine from the head's value under the policy in force, with the engine's pieces that carry the
//! protected orbits as pose-protected pieces (finding B5, the owner's reading of 18 November 2026): a pose move that
//! would move one is the engine's `KN2:protection.piece_would_move`. Each derivation keeps the head's flat
//! reachability claim flat (`levels::derive_flat`), so a move costs the same however long the session, and a reopen
//! replays the stored moves in time linear in their number. An undo applies the exact inverse twist when the menu
//! holds it and replays the journal otherwise, a redo applies the twist again, and each must reach the move's recorded
//! poses.
//!
//! `jumble.word.commit` ([`JUMBLE_WORD_ROW`]; ADR-D01.12, revision 6; ADR-D02's finding D02-01; draft) commits the word
//! the solver picked with Jumble on, such as a three-twist repair from `jumble.repair.list`, whole. Each letter is
//! `jumble.twist.menu`'s `cap` and `letter`, resolved against the pinned menu as that row resolves it, and the word is
//! derived from the head's value under the protection in force in one derivation. Its `revision`, `orbits` and `post`
//! must be the head revision, the protected set and the word's final pose digest. Every check comes before the one
//! durable transaction, journaled as `jumble_word` ([`TransactionKind::JumbleWord`]) with the letters' rotation records
//! in order; its node holds the whole word, so one undo takes it back and one redo applies it again.
//!
//! `jumble.off` ([`JUMBLE_OFF_ROW`]) is A5's exit (ONE.54, JI.27; draft): a crossing commit from Jumble on back to
//! Jumble off, allowed exactly at A5's label checkpoint ([`jumble::exit`]): every piece on the lattice, every centre in
//! its own chamber, ν = 0, and the head's poses witnessed from solved by the jumbling journal. A refusal names the fact
//! only (`KN5:input.jumble_off_pieces_off_lattice`, `KN5:input.jumble_off_nu_nonzero`,
//! `KN5:input.jumble_off_not_shown_reachable`). The exit is a node of the move tree that holds no retained recipe and
//! has the exit's label digest: the poses' labels become the retained state, the revision's mode becomes [`MODE`],
//! and the journal keeps the exit's record, not the poses. The retained rows work from the exit's state again, and the
//! jumbling journal runs on through the exit, which moves no piece. An undo of the exit returns to the exact poses
//! before it with the retained state the entry left, and a redo checks the checkpoint again. While only retained
//! commits follow it on the path to the head, the exit stays active, and the next `jumble.on` enters from its root
//! (JI.26). The exit checks no protected orbit; the protected set and the policy stay.
//!
//! [`CommandLayer::open`] reopens a session from a [`Reopen`] store: it replays every durable transaction through the
//! kernel, restores the revision, the protected set, the move tree and the durable receipts, and draws a fresh random
//! epoch (KN5.23, L10). A session that crossed into Jumble on reopens with [`CommandLayer::open_with_menu`], which pins
//! the menu before the replay.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON;
use c600_jumble::levels::{self, Base, Derived, WordDigest};
use c600_jumble::q5::{identity4, transpose};
use c600_jumble::rotation;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{
    CellComparison, Derivation, Effect, IdentityBlock, Kernel, LayerCounts, LayerMembers, PiecePosition, ProtectedSet,
    Protection, ProtectionMode, Recipe, Snapshot, Step, SupportRow,
};

use crate::assistance::Import;
use crate::availability::Availability;
use crate::budget::Budget;
use crate::customisation::{self, OverlayStep, LAYOUT_RECORD, OVERLAY_PREFIX, OVERLAY_RECORD};
use crate::documents::{BOX_PREFIX, BOX_ROW, LOG_SUMMARY_ROW};
use crate::filter::{self, FilterPreview, FilterPreviewDeps, FRESH_FILTER_PREVIEW};
use crate::forms;
use crate::frame::{FrameChain, FrameStamp, PresentedFrame, ShownPreview};
use crate::grip::{slot_map_digest, SlotMap, GRIP_PREFIX, GRIP_REBIND_ROW, SLOT_MAP_PROVENANCE, SLOT_MAP_RECORD};
use crate::journal::{self, EntryKind, JournalEntry, JournalPage, JOURNAL_PAGE_LIMIT};
use crate::jumble::{self, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW};
use crate::macros::{macro_record, menu_codes, Alphabet, Macro, MACRO_PREFIX, MACRO_PROVENANCE, MACRO_SAVE_ROW};
use crate::palette::FIND_ROW;
use crate::receipt::{
    code, digest, ActionHint, CancelReason, Completion, CompletionKind, Direction, Error, PreviewDeps, Receipt,
    ResultRef, Revision, Status,
};
use crate::recording::{
    JOB_STOP_ROW, RECORDING_CONVERT_ROW, RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, STRETCH_ROW,
};
use crate::repair::{self, REPAIR_LIST_ROW};
use crate::sets::{saved_set_record, SavedSet, REPLACE, SAVED_SET_PREFIX, SET_SAVE_RECORD, SET_SAVE_ROW};
use crate::store::{
    class_before, identity_json, policy_from_name, policy_name, Fate, Genesis, MemoryStore, Profile, Reopen, Stands,
    Store, Transaction, TransactionKind, LOCKED, POLICY,
};
use crate::table::{Binding, Kind, Lane, Metadata, Overlay, Registration, Row, Table, UndoClass};
use crate::token::{args_digest, fresh_epoch, Secret, Token, TokenBinding};
use crate::twist::{self, Twists, TWIST_ROW};
use crate::values::ValueStore;
use crate::view::{ViewSourceRef, Views, VIEW_CLOSE_ROW, VIEW_OPEN_ROW};
use crate::worksheet::{
    compare_inputs, MacroVersion, Occupancy, Placement, Resolution, Worksheet, WorksheetRef, WORKSHEET_COMPARE_ROW,
    WORKSHEET_LOAD_ROW, WORKSHEET_SAVE_ROW,
};
use crate::workspace::{
    PickOrigin, Provenance, RecordRead, RecordValue, RecordWrite, ResolvedDraft, WorkspaceRecord, RECORD_ROW,
};
use library::MACRO_SELECT_ROW;
use locks::{End, Judged, Locks, Motion, Turned};
use macro_notes::{MACRO_METADATA_ROW, NOTE_PREFIX};
use marks::{MARK_PREFIX, RESTORE_ROW, SAVE_ROW};
use solve_record::{COMPLETION_ROW, SOLVE_NOTE_PREFIX, SOLVE_NOTE_ROW};

mod ahead;
pub mod block_reference;
pub(crate) mod blocks;
pub mod branches;
pub mod certificate;
pub mod check;
pub mod compare;
pub mod completion;
pub mod compose;
pub mod computing;
mod documents;
mod earlier;
pub mod effort;
pub mod endgame;
mod filter_check;
pub(crate) mod filter_eval;
mod filter_preview;
mod filter_writes;
mod filters;
pub mod frame;
pub mod goals;
pub mod history;
pub mod kept;
pub mod library;
mod lifecycle;
pub mod listing;
pub(crate) mod lock_rows;
pub mod locks;
pub mod look;
pub mod macro_notes;
pub mod marks;
mod names;
pub mod next;
pub mod notes;
mod origins;
pub mod piece;
pub mod plan;
mod playback;
pub mod preview;
mod record_file;
pub mod reference;
pub mod roles;
mod run_preview;
pub mod scramble;
pub mod setups;
mod shelves;
pub mod sockets;
pub mod solve_record;
pub mod solving;
mod stretches;
pub mod things;
pub mod timer;
pub mod variants;
use timer::{REPORT, START, STOP};

use check::{Check, CHECK_ROW};
use computing::Held;
pub use lifecycle::WayHere;
use listing::Listing;
pub use names::{
    object_copy_args, CanonicalObjectRef, CopyForm, ExpectedKind, FindResult, NameReadError, NameReason, NamesBuild,
    NamesTable, Object, ResolvedObject, FIND_LIMIT, OBJECT_COPY_ROW,
};
pub use notes::Origin;
use preview::{Drafted, Ends, Slot, WordDraft};
pub use preview::{PreviewHead, WordPreview, PREVIEW};
pub use run_preview::{run_is_stale, RunEnd, RunWord};
use scramble::{jumble_scramble_letters, JUMBLE_SCRAMBLE_RECORD, JUMBLE_SCRAMBLE_ROW};

/// The mode of a revision with Jumble off: a session starts with Jumble off.
pub const MODE: &str = "jumble_off";
/// The mode of a revision with Jumble on, after [`JUMBLE_ON_ROW`]'s crossing (KN0.2).
pub const JUMBLE_ON_MODE: &str = "jumble_on";
/// H-08's row that sets the protection policy, Net or Strict.
pub const POLICY_ROW: &str = "protection.policy.set";
/// ADR-D01.14's layout-history undo row (owner, 22 November 2026, item 4; draft): it inverts the layout history's top
/// step, as `session.undo` inverts the move history's.
pub const LAYOUT_UNDO_ROW: &str = "layout.undo";
/// ADR-D01.14's layout-history redo row (draft): it repeats the layout history's top undone step.
pub const LAYOUT_REDO_ROW: &str = "layout.redo";
/// The desk history's undo row (ADR-D01.14; owner, 31 December 2026): it takes back the newest change of the row of steps,
/// of macros, roles and records, as `session.undo` takes back the newest commit. No undo opens or closes a lock.
pub const DESK_UNDO_ROW: &str = "desk.undo";
/// The desk history's redo row.
pub const DESK_REDO_ROW: &str = "desk.redo";
/// H-08's rows of a claim, which the research host answers as it answers the rows of its panel (ADR-D02.1).
pub const CLAIM_MAKE_ROW: &str = "research.claim.make";
pub const CLAIM_EDIT_ROW: &str = "research.claim.edit";
/// H-08's row of a check, which a script of the research panel starts from a claim only.
const CLAIM_CHECK_ROW: &str = "research.check.run";
pub(crate) const HAND: &str = "overlay/hand1";

// Opaque to the engine. Only the window decodes the two arrangements. The existing
// overlay/ reservation excludes workspace.set and program outputs, including old rows.
fn hand_data(data: &Value) -> bool {
    data.as_str().is_some_and(|s| {
        (4..=8192).contains(&s.len())
            && s.len() % 4 == 0
            && s.len() - s.trim_end_matches('=').len() <= 2
            && s.trim_end_matches('=').bytes().all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b))
    })
}
/// How the data of an arrangement begin that the solver made by hand (owner, 31 December 2026, Q2.3): three zero bytes,
/// with which no packed step of the window begins. Such an arrangement is kept for the next opening and is no step of a
/// history. One without them is a step: a run of a script that the window keeps, or what an older window stored.
const BY_HAND: &str = "AAAA";

fn marked(data: &Value) -> bool {
    data.as_str().is_some_and(|data| data.starts_with(BY_HAND))
}

impl Transaction {
    /// The history that the action is a step of, `None` for none (ADR-D01.14). Everything that follows the stacks of a
    /// journal asks here: this layer, live and in a replay, the backup and the session's log. A stored action says so
    /// itself, and one that says nothing stands where the build that wrote it put it ([`class_before`]): no table of a
    /// later build changes where an older action stands. No undo reaches a completion that writes no record and so changes
    /// nothing that an undo could restore, and what the solver arranged by hand. An undo or a redo is no step either; its
    /// row names the history that it steps. The answer needs the value of an arrangement in its place
    /// ([`Transaction::keeps_an_arrangement`]).
    pub fn stands_in(&self, table: &Table) -> Option<History> {
        match self.history {
            _ if matches!(self.kind, TransactionKind::Undo | TransactionKind::Redo) => None,
            _ if self.kind == TransactionKind::Workspace && self.records.is_empty() => None,
            _ if self.arranged_by_hand() => None,
            Some(Stands::Desk) => Some(History::Desk),
            Some(Stands::Nowhere) => None,
            None => stood_in(self.kind, &self.row, table),
        }
    }

    /// Where the builds until 31 December 2026 counted the action when they made a backup: as [`Transaction::stands_in`],
    /// and a completion that writes no record or keeps what the solver arranged by hand was a step as well. No history goes
    /// by it; it is there to read the place that such a backup names.
    pub fn was_counted_in(&self, table: &Table) -> Option<History> {
        match self.history {
            _ if matches!(self.kind, TransactionKind::Undo | TransactionKind::Redo) => None,
            Some(Stands::Desk) => Some(History::Desk),
            Some(Stands::Nowhere) => None,
            None => stood_in(self.kind, &self.row, table),
        }
    }

    /// The histories in which the action ends the steps that wrote one of its records: an undo there would write over its
    /// write. A step inverts the ones beneath it in order, so it ends those of the other histories alone. What the solver
    /// arranged by hand ends nothing: the window puts it over the step that an undo brings.
    pub fn ends(&self, table: &Table) -> &'static [History] {
        match self.stands_in(table) {
            _ if matches!(self.kind, TransactionKind::Undo | TransactionKind::Redo) || self.arranged_by_hand() => &[],
            Some(History::Moves) => &[History::Layout, History::Desk],
            Some(History::Layout) => &[History::Moves, History::Desk],
            Some(History::Desk) => &[History::Moves, History::Layout],
            None => &[History::Moves, History::Layout, History::Desk],
        }
    }

    /// Whether the action keeps an arrangement that the solver made by hand. Nothing but the value says it.
    pub fn arranged_by_hand(&self) -> bool {
        matches!(self.records.as_slice(), [RecordWrite { name, value: Some(value) }]
            if name == HAND && value.payload.as_str().is_some_and(|data| data.starts_with(BY_HAND)))
    }

    /// Whether the action's one record keeps an arrangement of the window. A journal holds the value beside the action, and
    /// without it nobody knows who arranged ([`Transaction::arranged_by_hand`]).
    pub fn keeps_an_arrangement(&self) -> bool {
        matches!(self.records.as_slice(), [RecordWrite { name, value: Some(_) }] if name == HAND)
    }
}
/// ADR-D01.39's explore state (draft): while it is on, the commit rows of the move history are paused.
pub const EXPLORE_ROW: &str = "explore.set";
/// ADR-D01.15's partial undo (owner, 22 November 2026, item 4; draft): a commit that steps back inside the head's
/// journal entry to one of its moves, recorded as its own action naming the entry and the move, so nothing is
/// rewritten.
pub const PARTIAL_UNDO_ROW: &str = "session.undo.partial";
/// ADR-D01.15's multi-step rollback (owner, 22 November 2026, item 4; draft; the integrator's ruling of 22 November
/// 2026): one solver action that undoes or redoes the move history to the state just after a target action, as k
/// ordinary undo or redo steps under one gesture, each its own transaction with its own admission and receipt.
pub const ROLLBACK_ROW: &str = "session.rollback";
/// ADR-D01.9's settle interval until Look Lab tunes it and stores it as token data (owner, 22 November 2026, item 4;
/// draft): a preview that replaced one the solver was shown commits only once this long has passed since the first
/// frame that shows it.
pub const SETTLE_DRAFT: Duration = Duration::from_millis(250);

/// The monotonic clock the layer measures ADR-D01.9's settle interval with: the time since a fixed start. The layer
/// starts with the process's clock ([`MonotonicClock`]); a host may give it another ([`CommandLayer::set_clock`]).
pub trait Clock: Send + Sync {
    fn now(&self) -> Duration;
}

/// The process's monotonic clock, the layer's default.
#[derive(Debug)]
pub struct MonotonicClock(Instant);

impl MonotonicClock {
    pub fn new() -> MonotonicClock {
        MonotonicClock(Instant::now())
    }
}

impl Default for MonotonicClock {
    fn default() -> Self {
        MonotonicClock::new()
    }
}

impl Clock for MonotonicClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}
/// 0.4's word limit: a partial undo's inverse enters the kernel in word steps of at most this many letters, since an
/// entry's expansion may be longer than one word step allows.
const WORD_CHUNK: usize = 100_000;

/// ADR-D01.12's one-key preview-and-commit of the solver's own macro (owner, 22 November 2026, item 4; draft): one
/// press prepares the macro's preview, checks it as `operation.execute` checks a presented one, and commits it.
pub const ONE_KEY_ROW: &str = "operation.preview.commit";
/// Whether a run's preview is admitted only inside a command the solver invoked (finding B2 of the KN5 boundary attack,
/// ONE.34; the owner's reading of 18 November 2026). The check is on, so a host must start its runs through a tool row
/// the shell invokes, as LP3's host does on both its hosts.
const SOLVER_COMMAND_CHECK: bool = true;
/// A star certificate failure has no registered code yet (draft).
pub const CERTIFICATE: &str = "KN2:consistency.star_certificate";

/// Who invokes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    /// The shell, for a solver's press or click.
    Shell,
    /// The language runtime, for one run. It never holds a token.
    Runtime { run: String },
}

impl Caller {
    /// The caller's command-ID space (ruling 4): a record is keyed by it and the command ID, so the runtime's
    /// IDs never reach the shell's records. Each run has a space of its own, `runtime/<run>`, so a command ID one run
    /// used is not used up for another run (finding G1 of the KN5 boundary attack; the owner's reading of 18 November
    /// 2026).
    pub fn scope(&self) -> String {
        match self {
            Caller::Shell => "shell".to_owned(),
            Caller::Runtime { run } => format!("runtime/{run}"),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Caller::Shell => Value::String("shell".into()),
            Caller::Runtime { run } => json::object([("runtime", Value::String(run.clone()))]),
        }
    }

    pub fn from_json(value: &Value) -> Option<Caller> {
        match value {
            Value::String(name) if name == "shell" => Some(Caller::Shell),
            Value::Object(fields) if fields.len() == 1 => {
                Some(Caller::Runtime { run: fields.get("runtime")?.as_str()?.to_owned() })
            }
            _ => None,
        }
    }
}

/// LI.5's envelope. `args` holds the absolute arguments, without the token. The envelope names no caller: the host
/// stamps the caller from the channel the envelope came on ([`CommandLayer::invoke`]; PHS.52 ruling 4, owner decision
/// of 16 November 2026).
#[derive(Clone, Debug)]
pub struct Invocation {
    pub command: String,
    pub row: String,
    pub args: Value,
    pub token: Option<Token>,
    /// The originating engine epoch. The request digest covers it, and a transport retry keeps the whole envelope, so
    /// a retry finds its receipt after a restart.
    pub epoch: u64,
    /// The budget the invocation declares for a program row's job ([`crate::budget`]; KN7.7; draft): explicit, beside
    /// the epoch and the token, never in the arguments. A row an entry serves refuses an invocation without one
    /// (`KN7:input.budget_not_declared`) or over the ceiling (`KN7:resource_limit.budget_ceiling`); another row runs
    /// no program and reads none. The request digest covers a declared budget.
    pub budget: Option<Budget>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewState {
    Building,
    Ready,
    Presented,
    Committed,
    Replaced,
    Cancelled,
    Discarded,
}

/// The engine's preview object (KN5.9 to KN5.11).
#[derive(Clone, Debug)]
pub struct Preview {
    pub head: PreviewHead,
    /// For a draft that names a workspace record, what its draft digest covers: the draft, the letters the record held
    /// and the records read, each with its content digest and version at admission (KN0.8). `None` for an inline
    /// recipe, whose draft digest is the digest of the draft.
    pub resolved: Option<ResolvedDraft>,
    pub base: Snapshot,
    /// `None` when a protected orbit would move: the preview is still built, and execute refuses it (KN5.9).
    pub end: Option<Snapshot>,
    pub recipe: Recipe,
    pub effect: Effect,
    pub protection: Protection,
    /// The protected orbits it was judged under.
    pub protected: Vec<usize>,
    /// What the closed locks said of it.
    pub judged: Judged,
    /// The provenance block of a run's word ([`CommandLayer::finish_run`]), which no record holds; `None` for every other
    /// preview, whose block, if any, is its records' ([`CommandLayer::commit_block`]). A part has its whole's.
    pub block: Option<String>,
}

fn rows_json(rows: &[SupportRow]) -> Value {
    Value::Array(
        rows.iter()
            .map(|row| {
                json::object([
                    ("orbit", Value::Int(row.orbit as i64)),
                    ("stickers", Value::Int(row.stickers as i64)),
                    ("pieces", Value::Int(row.pieces as i64)),
                ])
            })
            .collect(),
    )
}

impl Preview {
    /// The preview's typed result: what the shell shows, and what its result digest covers. A Strict preview also names
    /// its mode and its first refused prefix (`null` when clear), whose net map its conflicts are; a Net preview's
    /// summary has neither, so its digest is what it was before the Strict mode (draft).
    pub fn summary(&self) -> Value {
        let verdict = if self.judged.is_free() { "clear" } else { "moves" };
        let mut summary = json::object([
            ("id", Value::Int(self.id as i64)),
            ("literal", Value::String(self.literal.clone())),
            ("deps", self.deps.to_json()),
            ("base", Value::String(self.base.digest().to_owned())),
            ("end", self.end.as_ref().map_or(Value::Null, |s| Value::String(s.digest().to_owned()))),
            ("net_sha256", Value::String(self.effect.net_sha256.clone())),
            ("net_moved_stickers", Value::Int(self.effect.moved_stickers() as i64)),
            ("net_moved_pieces", Value::Int(self.effect.moved_pieces as i64)),
            ("primitive_count", Value::Int(self.effect.primitive_count as i64)),
            ("support", rows_json(&self.effect.support)),
            ("conflicts", rows_json(&self.protection.conflicts)),
            ("verdict", Value::String(verdict.into())),
        ]);
        if let (Value::Object(fields), ProtectionMode::Strict) = (&mut summary, self.protection.mode) {
            fields.insert("mode".to_owned(), Value::String(policy_name(ProtectionMode::Strict).to_owned()));
            let prefix = self.judged.first_step().map_or(Value::Null, |n| Value::Int(n as i64));
            fields.insert("first_refused_prefix".to_owned(), prefix);
        }
        // ADR-D01.9's mark: only a replacement names the preview it replaced, so every other summary is as before.
        if let (Value::Object(fields), Some(replaced)) = (&mut summary, self.replaced) {
            fields.insert("replaced".to_owned(), Value::Int(replaced as i64));
        }
        // OV-5's label: only a program's word names its source, so every other summary is as before.
        if let (Value::Object(fields), Some(source)) = (&mut summary, &self.source) {
            fields.insert("source".to_owned(), source.clone());
        }
        Import::mark(summary, self.import)
    }
}

/// A language-defined row's run. The layer has no interpreter, so a host outside this crate takes the job, runs the
/// entry and reports the result.
#[derive(Clone, Debug)]
pub struct ProgramJob {
    pub job: u64,
    pub command: String,
    pub row: String,
    pub kind: Kind,
    pub args: Value,
    pub caller: Caller,
    /// The revision the job reads.
    pub revision: Revision,
    pub overlay: Overlay,
    /// The provenance blocks of the job's arguments (BND.22; LP2 draft), as the caller's host gave them with
    /// [`CommandLayer::invoke_with_inputs`], in their order; empty after [`CommandLayer::invoke`]. The layer checked
    /// each block with the host's reader and holds it as given. The host runs the entry with them as its run's inputs.
    pub inputs: Vec<Vec<u8>>,
    /// The budget the invocation declared, admitted under the ceiling ([`CommandLayer::budget_ceiling`]): the host runs
    /// the entry under it (KN7.7; draft).
    pub budget: Budget,
    /// The module digest a recorded step names, for a job a playback's step started (EV4.10, EV4.14; LP4-9 draft): the
    /// hex SHA-256 of the closure of the module's version that was active when the step was recorded. The host binds
    /// the job to that version and no other (`Modules::bind_pinned`), so a module of the same name never stands in for
    /// it. `None` for every other job, which binds the active version.
    pub module: Option<String>,
}

impl ProgramJob {
    /// The name of the job's run, `job-<job>`: the host runs the job's entry as this run, on the channel
    /// [`Caller::Runtime`] with this name. While the host holds the job, between [`CommandLayer::take_program_job`] and
    /// its report, the run is inside the command that invoked the job, and when the shell invoked it the run may prepare
    /// a preview (ONE.34; finding B2 of the KN5 boundary attack, the owner's reading of 18 November 2026).
    pub fn run(&self) -> String {
        run_name(self.job)
    }

    /// The job whose run `run` is, if `run` is a job's run name.
    fn job_of(run: &str) -> Option<u64> {
        let job = run.strip_prefix("job-")?.parse().ok()?;
        (run_name(job) == run).then_some(job)
    }
}

/// The name of the run of program job `job` ([`ProgramJob::run`]).
fn run_name(job: u64) -> String {
    format!("job-{job}")
}

/// A program job's output as the runtime's sinks gave it (LP3's C6, its second common need; draft): the value its
/// entry returned, the views it published, in order, and the workspace records it wrote, by name. The runtime's
/// boundary keeps a record's last write, so a name appears once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobOutput {
    pub value: Value,
    pub views: Vec<Value>,
    pub records: BTreeMap<String, RecordValue>,
}

impl JobOutput {
    /// An output that publishes no view and writes no record: what [`CommandLayer::finish_program_job`] reports.
    pub fn of(value: Value) -> JobOutput {
        JobOutput { value, views: Vec::new(), records: BTreeMap::new() }
    }

    /// The digest a completion's result reference carries (draft): the value's own digest when the job published no
    /// view and wrote no record, so [`CommandLayer::finish_program_job`]'s receipts keep their digest; otherwise the
    /// SHA-256 of the canonical `{"records", "value", "views"}`, each record in [`RecordWrite::to_json`]'s form.
    pub fn digest(&self) -> String {
        if self.views.is_empty() && self.records.is_empty() {
            return digest(&self.value);
        }
        let records = self
            .records
            .iter()
            .map(|(name, value)| RecordWrite { name: name.clone(), value: Some(value.clone()) }.to_json())
            .collect();
        digest(&json::object([
            ("records", Value::Array(records)),
            ("value", self.value.clone()),
            ("views", Value::Array(self.views.clone())),
        ]))
    }
}

enum JobKind {
    Preview {
        recipe: Recipe,
        drafted: Drafted,
        caller: Caller,
    },
    /// A menu word's preview, with Jumble on ([`preview`]).
    Word(Box<WordDraft>),
    /// A preview that the host took to compute it on a worker ([`computing`]).
    Computing(Box<Held>),
    Program(ProgramJob),
    /// `worksheet.compare`'s job: the saved sheet and the draft record it is compared with.
    Compare {
        sheet: WorksheetRef,
        draft: String,
    },
    /// `jumble.repair.list`'s job: the cap the invocation named, and how many pairs the kernel looks at in one piece.
    Repair {
        cap: i64,
        chunk: usize,
    },
    /// A repair list that the host took to compute it on a worker ([`listing`]).
    Listing(Box<Listing>),
    /// `jumble.scramble`'s job: the seed, jumble length and per-step retry bound.
    JumbleScramble {
        seed: u64,
        length: u64,
        retry_bound: u64,
    },
    /// A jumbled scramble that the host took to compute it on a worker ([`scramble`]).
    Scrambling(Box<scramble::Scrambling>),
    /// `operation.check`'s job, which waits or which a worker computes ([`check`]).
    Check(Box<Check>),
    /// `endgame.check`'s job, which waits or which a worker computes ([`endgame`]).
    Endgame(Box<endgame::Checking>),
    /// The job of a row that compares or checks macros, which waits or which a worker computes ([`compare`]).
    Macros(Box<compare::Checking>),
    /// A document or log job (`file.document.compile`, `file.log.check`, `file.log.export`; LP4-14): its row and the
    /// invocation's arguments, which the host's document service runs, and what an export's admission took for it. A
    /// backup's arguments are its file and its basis ([`documents`]).
    Document {
        row: String,
        args: Value,
        reserved: crate::documents::Reserved,
    },
}

struct Job {
    id: u64,
    command: String,
    /// The invoking caller's command-ID space.
    scope: String,
    lane: Lane,
    kind: JobKind,
}

impl Job {
    /// Whether the job builds a preview: the exclusive lane also holds `worksheet.compare`'s job, which is no preview
    /// to show, cancel or discard.
    fn previews(&self) -> bool {
        matches!(self.kind, JobKind::Preview { .. } | JobKind::Word(_) | JobKind::Computing(_))
    }
}

/// A node of the move tree: the start (node 0), a commit, a crossing, a pose move or an exit, keyed by its action
/// order. The journal keeps the recipe or the twist and the digest, not the state.
#[derive(Clone, Debug)]
struct Node {
    parent: u64,
    /// A commit's retained recipe; `None` for the start, a crossing, a pose move and an exit.
    recipe: Option<Recipe>,
    /// A pose move's exact twist, or a word commit's exact twists in the order they apply (draft); empty for every
    /// other node.
    twists: Vec<Twist>,
    /// An exit's mark: the SHA-256 of its exit record's canonical JSON, the value an `exit_root` entry names
    /// ([`jumble::exit_root_record`]); `None` for every other node. A crossing is the node with none of the three,
    /// which is not the start. The journal query reads the node's kind from these alone ([`CommandLayer::journal`]),
    /// since an exit's change leaves `changes` with the redo stack.
    exit: Option<String>,
    /// A partial undo's place (ADR-D01.15; draft): the action order of the journal entry it steps back inside and how
    /// many of that entry's literal moves stay applied; `None` for every other node.
    partial: Option<(u64, usize)>,
    /// Whether this Full node has a verified legal word from solved (draft, Astra IR-05).
    full_witnessed: bool,
    digest: String,
    depth: u64,
}

/// An undoable action's change, kept by its action order while an undo or redo can reach it.
#[derive(Clone, Debug)]
enum Change {
    Head {
        before: u64,
        after: u64,
    },
    Protection {
        before: Vec<usize>,
        after: Vec<usize>,
    },
    /// A record write: the record's value before and after it, each with its origin.
    Record {
        name: String,
        before: Option<RecordValue>,
        after: Option<RecordValue>,
        origins: origins::ChangeOrigins,
    },
    /// A workspace completion of a row whose undo class is `workspace`, a language-defined row or a stored one (draft;
    /// LP3's C6, LP2's reading 18): its records' values before and after it, in the order of their names, each with its
    /// origin.
    Records {
        before: Vec<RecordWrite>,
        after: Vec<RecordWrite>,
        origins: origins::ChangeOrigins,
    },
    /// A protection-policy change: the policy before and after it.
    Policy {
        before: ProtectionMode,
        after: ProtectionMode,
    },
    /// A crossing into Jumble on: the head before it, its own node, the jumbling identity block it was made under,
    /// which a redo needs pinned again, and its crossing record, which a redo must make again (FP.31).
    Crossing {
        before: u64,
        after: u64,
        identity: IdentityBlock,
        record: Value,
    },
    /// A pose move with Jumble on (`jumble.twist.menu`) or a word commit (`jumble.word.commit`; draft): the head before
    /// it and its own node, which holds the move's twist or the word's twists.
    Pose {
        before: u64,
        after: u64,
    },
    /// An action that moved the puzzle, in a layer that only judges a journal and never saw the turns
    /// ([`CommandLayer::replay_unseen`]): it stands on its stack like a commit, and it writes nothing.
    Unseen,
    /// A move of the head to the node of another step, which made no node ([`branches`]).
    Branch {
        before: u64,
        after: u64,
    },
    /// An exit to Jumble off (`jumble.off`; draft): the head before it, its own node, and what an undo restores and a
    /// redo checks ([`ExitPoint`]).
    Exit {
        before: u64,
        after: u64,
        point: Box<ExitPoint>,
    },
}

/// What an adoption does to the move tree and the stacks.
#[derive(Clone, Debug)]
enum Tree {
    /// A new undoable action, which drops the redo stack.
    Push {
        node: Option<(u64, Node)>,
        change: Change,
    },
    Undo,
    Redo,
    /// A new step of ADR-D01.14's layout history ([`History::Layout`]): a workspace completion of a stored row whose
    /// undo class is `layout`, which drops the layout history's redo stack and leaves the move history's stacks.
    LayoutPush(Change),
    LayoutUndo,
    LayoutRedo,
    /// A new step of the desk's history ([`History::Desk`]), which drops that history's redo stack and leaves the move
    /// history's redo stack.
    DeskPush(Change),
    DeskUndo,
    DeskRedo,
    /// An action that no undo reaches: a change of a lock or of the arrangement, a workspace completion of a stored row
    /// whose undo class is `none`, or one that writes no record.
    None,
}

/// ADR-D01.14's histories (owner, 22 November 2026, item 4, and 31 December 2026; draft). The move history holds the
/// commits, and `session.undo` and `session.redo` step it; the layout history holds the completions of the rows whose
/// undo class is `layout` (the settings), and `layout.undo` and `layout.redo` step it; the desk's history holds the
/// changes of the rows whose undo class is `workspace` (the row of steps, macros, roles and records), and `desk.undo`
/// and `desk.redo` step it. None holds another's steps. A change of a lock and one of the arrangement stand in none: no
/// undo and no redo opens or closes a lock. An older journal's changes stay where that build put them: the move history
/// holds its workspace changes and its locks too. All share the session's action order, so a step of any takes the next
/// order, and all survive a restart and a reopen, since the journal keeps every step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    Moves,
    Layout,
    Desk,
}

impl History {
    /// The history and direction an undo or redo row steps: `session.undo` and `session.redo` the move history,
    /// `layout.undo` and `layout.redo` the layout history, `desk.undo` and `desk.redo` the desk's; no other row steps one.
    fn of(row: &str) -> Option<(History, Direction)> {
        match row {
            "session.undo" => Some((History::Moves, Direction::Undo)),
            "session.redo" => Some((History::Moves, Direction::Redo)),
            LAYOUT_UNDO_ROW => Some((History::Layout, Direction::Undo)),
            LAYOUT_REDO_ROW => Some((History::Layout, Direction::Redo)),
            DESK_UNDO_ROW => Some((History::Desk, Direction::Undo)),
            DESK_REDO_ROW => Some((History::Desk, Direction::Redo)),
            _ => None,
        }
    }
}

/// The outcome of the last multi-step rollback since the layer opened or restarted (ADR-D01.15; draft): its gesture
/// (the press's command ID), the action whose state it rolls to (0: the session's start), the direction, the k steps
/// it planned and the j that landed, and the status of the step that stopped it, if one did.
#[derive(Clone, Debug, PartialEq)]
pub struct Rollback {
    pub gesture: String,
    pub target: u64,
    pub direction: Direction,
    pub of: u64,
    pub landed: u64,
    pub stop: Option<Status>,
}

/// Where one of the histories stands (ADR-D01.14; K2 P1, draft): how many of its steps an undo and a redo can still
/// reach, and the action order at the top of each stack, which its next undo or redo names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryPosition {
    pub undo: u64,
    pub redo: u64,
    pub undo_target: Option<u64>,
    pub redo_target: Option<u64>,
}

/// What a host compares before and after a command to learn what it changed (K2 P1, draft): the revision, the newest
/// action's order, and where the move history, the layout history and the desk's history stand, all read together
/// ([`CommandLayer::position`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub revision: Revision,
    pub order: u64,
    pub moves: HistoryPosition,
    pub layout: HistoryPosition,
    pub desk: HistoryPosition,
    /// The moments the session has earned, oldest first ([`completion`]): those after the earlier position's `order`
    /// are the ones the command earned. Of the turns that placed a piece only the newest of each solve is here, so the
    /// list stays short in a long solve.
    pub moments: Vec<completion::Moment>,
}

/// A live job (K2 P1, draft; [`CommandLayer::live_jobs`]): its ID, the command and request that started it, its row, and
/// whether it runs (the host took it, or it is a playback) or still waits. `progress` is how much of a running repair list
/// is done and how much there is, in pairs, once the kernel has counted them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveJob {
    pub id: u64,
    pub command: String,
    pub request: String,
    pub row: String,
    pub running: bool,
    pub progress: Option<(u64, u64)>,
}

/// A command an unattended playback step dispatched (EV4.22; K2 P1, draft): no shell sent it, so the host learns of it,
/// and of what it changed, only from [`CommandLayer::played`]. The numbers rise from 1 in this layer's life.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    pub number: u64,
    pub command: String,
    pub request: String,
    pub row: String,
    pub args: Value,
    pub before: Position,
    pub after: Position,
}

/// The gesture, step i and step count k of a multi-step rollback's step from its command ID, `{gesture}#{i}/{k}` with
/// 1 <= i <= k, both in plain decimal (ADR-D01.15; draft; R2-5, owner, 23 November 2026, decision 4.2). The history
/// dock groups the steps by the gesture, and k makes "j of k" durable: after a reopen the step ID alone tells a gesture
/// cut at j of k from a whole one. The older form `{gesture}#{i}` names no step.
pub fn rollback_step(command: &str) -> Option<(&str, u64, u64)> {
    let (gesture, tail) = command.rsplit_once('#')?;
    let (step, of) = tail.split_once('/')?;
    let decimal = |text: &str| text.parse::<u64>().ok().filter(|n| n.to_string() == text);
    let (step, of) = (decimal(step)?, decimal(of)?);
    (!gesture.is_empty() && 1 <= step && step <= of).then_some((gesture, step, of))
}

/// The last action's place in a multi-step rollback when it was one of its steps (ADR-D01.15; draft), so a replay
/// admits a step after the first only when it follows its gesture's step before it.
#[derive(Clone, Debug)]
struct StepAt {
    gesture: String,
    step: u64,
    of: u64,
    kind: TransactionKind,
    epoch: u64,
}

/// Who turned ADR-D01.39's explore state on (draft): the solver, by `explore.set` from the shell, or a run inside a
/// command the solver invoked. The state may only pause commits, never enable them, so no run ends a pause the solver
/// set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Explorer {
    Solver,
    Run,
}

/// The jumbling engine's value at the head while Jumble is on, with its pose digest. Its reachability claim is flat
/// (`levels::derive_flat`): it names solved and the whole word from solved, so it keeps a fixed size however long the
/// session.
#[derive(Clone, Debug)]
pub(crate) struct Jumbled {
    pub(crate) derived: Derived,
    pub(crate) digest: String,
}

/// The jumbling engine's value after `word` from `head`, unless one of `locks` refuses it
/// ([`CommandLayer::pose_word`], which says what it refuses).
fn derived_after(
    twists: &Twists,
    head: &Jumbled,
    locks: &Locks,
    word: &[Twist],
    go_on: &mut dyn FnMut(usize) -> bool,
) -> Result<Option<Jumbled>, Error> {
    let ctx = &*twists.context;
    let (base, identity) = (Base::Derived(&head.derived), head.derived.identity());
    // The engine turns no further than to the first turn that a lock refuses. Which locks those are says the judge.
    let watch = locks.watch(ctx, head.derived.state())?.map_err(Judged::refusal)?;
    let derivation = levels::derive_flat_while(ctx, base, identity, word, locks.policy(), watch.guard(), go_on);
    let engine = |error| Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {error}"));
    let Some(derivation) = derivation.map_err(engine)? else { return Ok(None) };
    match derivation {
        Err(refusal) => Err(refusal.into()),
        Ok(levels::Derivation::Refused(refused)) => Err(locks.refused(ctx, head.derived.state(), word, refused)),
        Ok(levels::Derivation::Derived(derived)) => {
            let digest = derived.digest(ctx);
            Ok(Some(Jumbled { derived, digest }))
        }
    }
}

/// What an exit's undo restores and its redo checks: the head's poses before the exit, the retained state the entry
/// left, and the exit's record. The digest of the journal to the exit's poses is kept too, so that a later exit does
/// not read the journal from solved again.
#[derive(Clone, Debug)]
struct ExitPoint {
    poses: Jumbled,
    retained: Snapshot,
    record: Value,
    journal: WordDigest,
}

/// What an adoption does to the mode.
#[derive(Clone, Debug)]
enum Side {
    /// The mode stays.
    Stay,
    /// Jumble is on at this value: a crossing turns it on, and a pose move, or its undo or redo, moves the poses.
    On(Jumbled),
    /// Jumble turns off: an undo of an entry keeps the retained state the entry left, and an exit adopts its labels as
    /// the retained state.
    Off,
}

/// Everything step 10 applies, computed before step 9.
struct Adoption {
    transaction: Transaction,
    /// The new state of an action that moves the puzzle.
    state: Option<Snapshot>,
    /// The new protected set of a protection change.
    protected: Option<ProtectedSet>,
    head: u64,
    tree: Tree,
    /// The preview a word commit commits.
    preview: Option<u64>,
    /// What the action does to the mode: a crossing turns Jumble on and an exit turns it off, and their undos do the
    /// reverse; a pose move moves the poses.
    side: Side,
}

/// Who asked for an action, as its transaction records it.
#[derive(Clone)]
struct Meta {
    caller: Caller,
    command: String,
    row: String,
    request: String,
    /// Whether the solver confirmed a release (LI.26).
    confirm: bool,
    /// Of a stored action, what its transaction says of where it stands. A live action's row says it
    /// ([`CommandLayer::stands`]).
    stored: Option<Option<Stands>>,
}

/// Whether the solver confirmed what `invocation` asks for.
fn confirms(invocation: &Invocation) -> bool {
    invocation.args.get("confirm") == Some(&Value::Bool(true))
}

impl Meta {
    fn of(caller: &Caller, invocation: &Invocation, request: &str) -> Meta {
        Meta {
            caller: caller.clone(),
            command: invocation.command.clone(),
            row: invocation.row.clone(),
            request: request.to_owned(),
            confirm: confirms(invocation),
            stored: None,
        }
    }

    /// A stored transaction's, for its replay: a replayed release counts only the confirmation stored with it, so a
    /// release stored without one does not replay (finding B7; the owner's reading of 18 November 2026).
    fn replay(transaction: &Transaction) -> Meta {
        Meta {
            caller: transaction.caller.clone(),
            command: transaction.command.clone(),
            row: transaction.row.clone(),
            request: transaction.request.clone(),
            confirm: transaction.confirm,
            stored: Some(transaction.history),
        }
    }
}

/// A receipt under its caller's scope and command ID.
#[derive(Clone, Debug)]
struct Record {
    request: String,
    receipt: Receipt,
    /// A durable receipt was written with its action's effect and survives a restart and a reopen (KN5.23).
    durable: bool,
}

/// A caller's command-ID space and a command ID (ruling 4).
type Key = (String, String);

/// A recipe's steps in the kernel's JSON form, or the steps of its inverse.
pub(crate) fn steps_json(recipe: &Recipe, inverse: bool) -> Vec<Value> {
    let step = |step: &Step| match step {
        Step::Word(letters) => {
            let moves: Vec<Value> = match inverse {
                false => letters.iter().map(|&m| Value::Int(m as i64)).collect(),
                true => letters.iter().rev().map(|&m| Value::Int(-(m as i64))).collect(),
            };
            json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))])
        }
        Step::Star(star) => {
            let sign = if inverse { -star.sign() } else { star.sign() };
            json::object([
                ("kind", Value::String("star".into())),
                ("orbit", Value::Int(star.orbit() as i64)),
                ("node", Value::Int(star.node() as i64)),
                ("sign", Value::Int(sign as i64)),
            ])
        }
    };
    match inverse {
        false => recipe.steps().iter().map(step).collect(),
        true => recipe.steps().iter().rev().map(step).collect(),
    }
}

/// `letters` as one recipe of word steps, of which it has far fewer than the words that they come from.
pub(crate) fn word_steps(kernel: &Kernel, letters: &[i64]) -> Result<Recipe, Error> {
    let steps = letters.chunks(100_000).map(|chunk| {
        json::object([
            ("kind", Value::String("word".into())),
            ("moves", Value::Array(chunk.iter().copied().map(Value::Int).collect())),
        ])
    });
    Ok(kernel.recipe(&Value::Array(steps.collect()))?)
}

/// Whether a stored transaction agrees with its replay: every field the replay recomputes, the epoch aside. A replay
/// recomputes no block: the host's reader checked it before the write (PS1.16).
fn agrees(planned: &Transaction, stored: &Transaction) -> bool {
    let epochless = |revision: &Revision| Revision { epoch: 0, ..revision.clone() };
    planned.kind == stored.kind
        && planned.event == stored.event
        && planned.order == stored.order
        && planned.target == stored.target
        && planned.literal == stored.literal
        && planned.pre == stored.pre
        && planned.post == stored.post
        && planned.orbits == stored.orbits
        && planned.job == stored.job
        && planned.result == stored.result
        && planned.record == stored.record
        && planned.policy == stored.policy
        && planned.records == stored.records
        && planned.crossing == stored.crossing
        && planned.budget == stored.budget
        && planned.history == stored.history
        && epochless(&planned.revision) == epochless(&stored.revision)
}

fn refused(code: &'static str, detail: impl Into<String>) -> Result<(Option<u64>, Status), Error> {
    Err(Error::new(code, detail))
}

/// Whether `id` is a row that a script of the research panel may run as its researcher does (ADR-D02.1): the two of a
/// claim, and the check that it starts from one ([`from_claim`]). A solve has no claims.
fn claims(id: &str) -> bool {
    matches!(id, CLAIM_MAKE_ROW | CLAIM_EDIT_ROW | CLAIM_CHECK_ROW)
}

/// Whether the arguments of a check name one of the researcher's own claims, as the text it is started for.
fn from_claim(args: &Value) -> bool {
    let group = args.as_object().and_then(|args| args.get("group")).and_then(Value::as_str);
    group.and_then(|group| group.strip_prefix("claim/")).is_some_and(|id| !id.is_empty())
}

/// Whether `id` is a row of the round of the ADR changes, one of the rows that make a macro or a draft of macros, or an
/// older one of the same owner, that is the solver's hand only: no program reaches it. The two rows of the desk history
/// are commit rows, which no program reaches either.
fn seated(id: &str) -> bool {
    goals::row(id)
        || branches::row(id)
        || locks::row(id)
        || plan::row(id)
        || next::row(id)
        || frame::row(id)
        || block_reference::row(id)
        || sockets::row(id)
        || compose::row(id)
        || variants::row(id)
        || endgame::row(id)
        || compare::row(id)
        || reference::row(id)
        || matches!(id, BOX_ROW | LOG_SUMMARY_ROW)
}

/// The refusal of a row that nothing here carries out.
fn not_built(id: &str) -> Error {
    Error::new(code::ROW_NOT_BUILT, format!("`{id}` is not in this build yet"))
}

/// The argument checks an invocation makes before its row's own: the arguments are an object, a confirmable row's
/// `confirm` and `set.save`'s `replace` are booleans, and the names fit the row's arguments. Returns the arguments.
fn argument_names<'a>(row: &Row, args: &'a Value) -> Result<&'a BTreeMap<String, Value>, Error> {
    let Some(args) = args.as_object() else {
        return Err(Error::new(code::ARGUMENT_FORM, "the arguments are not an object"));
    };
    // A row that confirms a release takes an optional boolean `confirm` beside its table arguments (draft; LI.26).
    let confirmable =
        row.has_gate("confirm") || row.action_guard.is_some() || [POLICY_ROW, SAVE_ROW].contains(&&*row.id);
    if confirmable && args.get("confirm").is_some_and(|confirm| !matches!(confirm, Value::Bool(_))) {
        return Err(Error::new(code::ARGUMENT_FORM, "`confirm` is a boolean"));
    }
    // `set.save` takes the optional boolean `replace` (`Bool?` since the freeze, CM.17; U1-057, [`crate::sets`]).
    let replaceable = row.id == SET_SAVE_ROW;
    if replaceable && args.get(REPLACE).is_some_and(|replace| !matches!(replace, Value::Bool(_))) {
        return Err(Error::new(code::ARGUMENT_FORM, "`replace` is a boolean"));
    }
    // `jumble.scramble` takes `{seed?, length?}` per K2 task contract (superseding frozen table's `policy`).
    if row.id == JUMBLE_SCRAMBLE_ROW {
        if !args.keys().all(|name| matches!(name.as_str(), "seed" | "length")) {
            return Err(Error::new(code::ARGUMENT_FORM, format!("`{JUMBLE_SCRAMBLE_ROW}` takes `seed` and `length`")));
        }
        return Ok(args);
    }
    // `jumble.word.commit` names the preview it commits beside its row's arguments (K2 P4, rule 2; draft).
    let shown = row.id == JUMBLE_WORD_ROW;
    let macro_import = row.id == crate::documents::MACRO_IMPORT_ROW;
    let names = args.keys().map(String::as_str).filter(|name| {
        !(confirmable && *name == "confirm")
            && !(replaceable && *name == REPLACE)
            && !(shown && *name == PREVIEW)
            && !(macro_import && matches!(*name, "leave_out" | "rename"))
    });
    if !forms::names_fit(row, names) {
        return Err(Error::new(code::ARGUMENT_FORM, format!("`{}` takes {:?}", row.id, row.arguments)));
    }
    Ok(args)
}

/// What a preview's summary reports of a derivation from `base`, and its gains and losses ([`CommandLayer::analyse`]).
fn analysis(
    kernel: &Kernel,
    base: &Snapshot,
    end: Option<&Snapshot>,
    effect: &Effect,
    protection: &Protection,
    judged: &Judged,
) -> Result<Value, Error> {
    let (gains, losses) = gains_and_losses(kernel, base, effect)?;
    let verdict = if judged.is_free() { "clear" } else { "moves" };
    let positions = |list: Vec<i64>| Value::Array(list.into_iter().map(Value::Int).collect());
    Ok(json::object([
        ("literal", Value::String(effect.expansion_sha256.clone())),
        ("base", Value::String(base.digest().to_owned())),
        ("end", end.map_or(Value::Null, |s| Value::String(s.digest().to_owned()))),
        ("net_sha256", Value::String(effect.net_sha256.clone())),
        ("net_moved_stickers", Value::Int(effect.moved_stickers() as i64)),
        ("net_moved_pieces", Value::Int(effect.moved_pieces as i64)),
        ("primitive_count", Value::Int(effect.primitive_count as i64)),
        ("support", rows_json(&effect.support)),
        ("conflicts", rows_json(&protection.conflicts)),
        ("verdict", Value::String(verdict.into())),
        ("mode", Value::String(policy_name(protection.mode).to_owned())),
        ("first_refused_prefix", judged.first_step().map_or(Value::Null, |n| Value::Int(n as i64))),
        ("gains", positions(gains)),
        ("losses", positions(losses)),
    ]))
}

/// LB2's gains and losses of `effect` applied to `base` (0.4's exact gains and losses; draft): the positions,
/// each named by its home piece as KN2.4's `positions` row names it, in increasing order, whose home piece is not
/// solved in `base` and is solved after the effect (gains), and the reverse (losses). A position is finished when
/// every sticker of its home piece is in its home slot ([`PiecePosition::solved`]), on all labels, whatever a
/// filter shows (LB2.2).
fn gains_and_losses(kernel: &Kernel, base: &Snapshot, effect: &Effect) -> Result<(Vec<i64>, Vec<i64>), Error> {
    let labels = base.labels();
    let mut end = labels.to_vec();
    for (&source, &destination) in effect.source().iter().zip(effect.destination()) {
        end[destination as usize] = labels[source as usize];
    }
    let all: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
    let (mut gains, mut losses) = (Vec::new(), Vec::new());
    for piece in kernel.positions(base, &all)? {
        let after = piece.home.iter().all(|&slot| end[slot as usize] == slot);
        match (piece.solved(), after) {
            (false, true) => gains.push(piece.piece as i64),
            (true, false) => losses.push(piece.piece as i64),
            _ => {}
        }
    }
    Ok((gains, losses))
}

pub(crate) fn kernel_error(error: c600_kernel::Error) -> Error {
    match error {
        c600_kernel::Error::Refusal(refusal) => refusal.into(),
        c600_kernel::Error::Certificate(error) => Error::new(CERTIFICATE, error.0),
    }
}

fn nat(value: Option<&Value>) -> Option<u64> {
    value.and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok())
}

/// The names of what an action wrote: one for a record write, each of a workspace completion's, [`LOCKED`] or [`POLICY`]
/// for a change of either, none otherwise.
fn written(change: &Change) -> Box<dyn Iterator<Item = &str> + '_> {
    match change {
        Change::Record { name, .. } => Box::new(std::iter::once(name.as_str())),
        Change::Records { after, .. } => Box::new(after.iter().map(|write| write.name.as_str())),
        Change::Protection { .. } => Box::new(std::iter::once(LOCKED)),
        Change::Policy { .. } => Box::new(std::iter::once(POLICY)),
        _ => Box::new(std::iter::empty()),
    }
}

/// The history that the builds before the desk had one gave an action of `kind` under `row`.
fn stood_in(kind: TransactionKind, row: &str, table: &Table) -> Option<History> {
    if kind != TransactionKind::Workspace {
        return Some(History::Moves);
    }
    match (class_before(row), table.row(row)) {
        (Some(UndoClass::Layout), _) => Some(History::Layout),
        (Some(UndoClass::None), _) => None,
        (None, Some(row)) if row.kind != Kind::Workspace => None,
        // A replay runs before the host registers its language-defined rows again, so a row that nobody knows is one of
        // them.
        _ => Some(History::Moves),
    }
}

/// The actions of an undo or redo `stack` that a write no step reaches cuts off (draft): walked from the top, in the
/// order the steps would take them, an action that wrote a record of `cut` leaves the stack, since its step would write
/// over that write. The records it wrote then join the cut for the actions beneath it. On the undo stack its writes
/// stand beyond every step, so an undo beneath it would write over them; on the redo stack its writes are undone and
/// stay so, so a redo beneath it would start from values its own undo does not expect. An action above one that leaves
/// keeps its place: its step finds what it wrote.
fn cut_stack(changes: &BTreeMap<u64, Change>, stack: &[u64], cut: &BTreeSet<String>) -> BTreeSet<u64> {
    let mut cut = cut.clone();
    let mut dropped = BTreeSet::new();
    for &order in stack.iter().rev() {
        let Some(change) = changes.get(&order) else { continue };
        if written(change).any(|name| cut.contains(name)) {
            cut.extend(written(change).map(str::to_owned));
            dropped.insert(order);
        }
    }
    dropped
}

/// What the jumbling kernel rows read at a layer's head (T2 draft; [`CommandLayer::tower_at_head`]).
pub struct TowerAtHead<'a> {
    /// The head's jumbling value with Jumble on; `None` with Jumble off.
    pub head: Option<&'a Derived>,
    pub revision: &'a Revision,
    /// The locks that are closed.
    pub locks: Locks,
    pub values: &'a mut ValueStore,
}

/// The command layer for one session.
pub struct CommandLayer<S: Store = MemoryStore> {
    kernel: Arc<Kernel>,
    table: Table,
    secret: Secret,
    store: S,
    /// The session's profile (BND.15, BND.17; draft): the host sets it when it creates the session, the journal keeps
    /// it, and no program or command changes it.
    pub(crate) profile: Profile,
    /// The host saves open text independently and the journal is authoritative for exit.
    journal_exit: bool,
    /// One input only. The durable host coordinates the two locked solves
    /// when undoing the opening action (possibly a two-action start).
    opening_undo: Option<lifecycle::OpeningUndo<S>>,
    protected: ProtectedSet,
    /// The protection policy in force: Net from a session's start, then what the last policy action left.
    policy: ProtectionMode,
    pub(crate) revision: Revision,
    pub(crate) current: Snapshot,
    /// The state at which the session began: solved, or an imported solve's head.
    start: Snapshot,
    /// The digest of the identity block's canonical JSON, which a token binds (L9).
    identity: String,
    /// The current durable action-order number (LI.9).
    order: u64,
    /// The move tree: node 0 is the start, every other node a commit under its action order.
    nodes: BTreeMap<u64, Node>,
    head: u64,
    changes: BTreeMap<u64, Change>,
    ledger: history::Ledger,
    /// The layers of locks ([`lock_rows`]).
    layers: lock_rows::Followed,
    /// The facts of the head and the moments of its solve (K2 SM-04; [`completion`]).
    completion: completion::Completion,
    /// Which phases of the draft are committed and empty (`layer/solving.rs`). A replay rebuilds it.
    drafted: solving::Drafted,
    timer: Box<timer::Timer>,
    /// The working orbit over the running time ([`plan`]).
    hours: plan::Hours,
    marks: marks::Marks,
    /// The solve as a tree of lines (ADR-D01.16; [`crate::tree`]).
    lines: branches::Lines,
    undo: Vec<u64>,
    redo: Vec<u64>,
    /// The actions on these two stacks that wrote something else than the puzzle: the opening's record and the workspace
    /// changes of an older journal. A long solve has thousands of commits, and only these few are looked at when another
    /// history writes.
    writers: BTreeSet<u64>,
    /// ADR-D01.14's layout history: the undo and redo stacks of the completions whose row's undo class is `layout`
    /// ([`History::Layout`]). Their changes sit in `changes` beside the move history's, under their own action orders.
    layout_undo: Vec<u64>,
    layout_redo: Vec<u64>,
    /// The desk's history ([`History::Desk`]): the undo and redo stacks of the changes of the rows whose undo class is
    /// `workspace`, in the same way.
    desk_undo: Vec<u64>,
    desk_redo: Vec<u64>,
    /// ADR-D01.39's explore state (draft): while it is on, every commit row but the undo and redo of the layout history
    /// and of the desk's is refused before its token is spent ([`code::COMMITS_PAUSED`]). It only pauses commits and
    /// never makes one. It is transient: a restart and a reopen clear it, since the runs that provided it end with
    /// them. It holds who turned it on ([`Explorer`]).
    explore: Option<Explorer>,
    /// Whether the action being replayed is a stand-in for one that moved the puzzle ([`CommandLayer::replay_unseen`]).
    unseen: bool,
    /// Every epoch of the session, so no open or restart draws one again (L10).
    pub(crate) epochs: BTreeSet<u64>,
    jobs_issued: u64,
    /// The range of job IDs this opening holds alone, once it needs one ([`CommandLayer::next_opening_job`]).
    opening_range: Option<u64>,
    jobs: VecDeque<Job>,
    running: BTreeMap<u64, ProgramJob>,
    /// The running jobs that have stood at a limit of theirs ([`CommandLayer::let_stand`]).
    stood: BTreeSet<u64>,
    /// View runners a newer request of their row fenced (LI.23): settled as superseded, they hold their row's runner
    /// slot until the host reports them, and their result is dropped.
    fenced: BTreeMap<u64, ProgramJob>,
    program_capacity: usize,
    /// The host's budget ceiling, if it set one ([`CommandLayer::set_budget_ceiling`]).
    host_ceiling: Option<Budget>,
    slot: Option<Slot>,
    /// How the last preview ended ([`CommandLayer::preview_status`]).
    ends: Ends,
    /// The newest frame the adapter reported (RM.26).
    frame: Option<PresentedFrame>,
    /// The pending preview's presentation run: its ID, the stamp of the frame that started showing it (ONE.41) and the
    /// clock's time when the layer read that frame (ADR-D01.9's settle interval).
    run: Option<(u64, FrameStamp, Duration)>,
    /// The clock and the settle interval of ADR-D01.9 ([`CommandLayer::set_clock`], [`CommandLayer::set_settle`]).
    clock: Arc<dyn Clock>,
    settle_interval: Duration,
    /// The preview the solver last saw, while no action of theirs has ended it (ADR-D01.9's mark; draft): a frame the
    /// layer read presented it, also when that presentation has lapsed since. A preview built now carries it as the
    /// mark of the change, also into a slot that a run's cancel emptied. The solver's cancel, a state move and a restart
    /// clear it.
    last_seen: Option<u64>,
    /// The workspace records by name (KN5's stage 3).
    records: BTreeMap<String, WorkspaceRecord>,
    /// What each version of a macro held, by its record and version. A step taken back and taken again writes the same macro
    /// at a later version, and it is still the one that a plan named before ([`plan`]). A replay rebuilds it.
    macro_versions: BTreeMap<(String, u64), Arc<RecordValue>>,
    /// The values the solver kept with `workspace.set`, as record name and value digest (ADR-D01.12; draft): what the
    /// one-key commit takes as the solver's own macro. A replay rebuilds them.
    kept: BTreeSet<(String, String)>,
    /// The last multi-step rollback's outcome (ADR-D01.15; draft); a restart clears it.
    rollback: Option<Rollback>,
    /// The gesture, step and kind of the last action when it was a rollback's step (ADR-D01.15; draft), so a replay
    /// admits a step after the first only when it follows the gesture's step before it.
    last_step: Option<StepAt>,
    /// The command IDs of the rollback steps the layer journaled or tried, by caller scope, for LI.30's lookup of a
    /// gesture's steps (ADR-D01.15): an ordinary command whose ID looks like a step is no step.
    step_ids: BTreeSet<Key>,
    /// The step count k of each rollback gesture the layer journaled or tried, by caller scope and gesture ID
    /// (ADR-D01.15; R2-5): LI.30's lookup builds the step IDs `{gesture}#{i}/{k}` from it, and one gesture ID names
    /// one gesture whatever its k.
    gestures: BTreeMap<Key, u64>,
    /// The part blocks the session keeps, each block's text by the SHA-256 hex of its bytes (BND.24, BND.85,
    /// CT-BND-27; draft). Record writes and workspace completions journal them; a replay keeps them again. A practice copy
    /// that is being made may hold them too ([`things::Things`]).
    blocks: Arc<BTreeMap<String, String>>,
    /// The journal action that each record's value comes from. A `FilterRef` names a stored filter by the job in it
    /// ([`crate::filter`]; draft). A replay rebuilds it.
    origins: BTreeMap<String, origins::RecordOrigin>,
    /// The filter previews of completed `filter.preview` jobs, by job, while they are fresh (KN0.9; draft). They are
    /// transient: a reopen keeps none.
    filters: BTreeMap<u64, Arc<FilterPreview>>,
    /// The filter editor's preparations, the dynamic atoms, and what the filter rows' jobs carry (`layer/filters.rs`).
    filter_state: filters::FilterState,
    /// The newest completed `worksheet.compare` job and its comparison (draft). It is transient: a reopen keeps none.
    comparison: Option<(u64, Value)>,
    /// The newest completed `endgame.check` job and its answer (draft). It is transient: a reopen keeps none.
    endgame: Option<(u64, Value)>,
    /// The newest answer of each row that compares or checks macros (draft). They are transient: a reopen keeps none.
    macro_checks: BTreeMap<&'static str, compare::Answered>,
    /// The newest complete list of `jumble.repair.list`, by its job, and after it a newer job's answer without rows, of a
    /// blocked or a closed cap (draft). They are transient: a reopen keeps none.
    repairs: Vec<(u64, Value)>,
    /// Engine-private witness of the staged jumbled scramble; transient, never exported or read out.
    staged_jumble: Option<Arc<scramble::StagedJumble>>,
    /// Metadata-only summaries of completed `jumble.scramble` jobs, by job ID; transient.
    jumble_scramble_results: BTreeMap<u64, Value>,
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    scramble_retry_bound: Option<u64>,
    /// The newest check's job, its answer and what it was made from ([`check`]). It is transient: a reopen keeps none.
    checked: Option<(u64, Value, computing::Basis)>,
    /// The host's provenance reader (PS1.16, KN5.26). Without one, record writes are refused, and so are record
    /// previews and comparisons in a solving session.
    provenance: Option<Box<dyn Provenance>>,
    /// The host's view model (EV3.2, RPI.83). Without one, `view.open` and `view.close` are refused.
    views: Option<Box<dyn Views>>,
    /// The twist menu the host pinned (KN3.8). Without one, `twist.apply` and `jumble.on` are refused.
    pub(crate) twists: Option<Twists>,
    /// The jumbling engine's value at the head while Jumble is on (draft; [`crate::jumble`]). `None` with Jumble off.
    pub(crate) jumbled: Option<Jumbled>,
    /// [`CommandLayer::beginnings`].
    beginnings: u64,
    history: BTreeMap<u64, PreviewState>,
    used: BTreeSet<u64>,
    receipts: BTreeMap<Key, Record>,
    /// Records whose transient receipts a restart lost, with their request digests.
    lost: BTreeMap<Key, String>,
    /// Refusals of envelopes that do not authenticate, kept for the epoch under the envelope's full digest and never
    /// attached to the command ID (ruling 4).
    retained: BTreeMap<Key, Receipt>,
    commit_held: bool,
    recovery: Option<Error>,
    limbo: Option<Adoption>,
    generation: u64,
    /// Capture and playback (LP4-9; [`crate::recording`]): the host's recorder, the capture in progress, the stored
    /// recordings and playback states, and the live playback jobs and children.
    rec: playback::Rec,
    /// The document and log rows (LP4-14; [`crate::documents`]): the host's document service and its answers.
    docs: documents::Docs,
    /// The change of the customisations that waits for the solver, and the last one made ([`crate::customisation`]).
    desk: customisation::Desk,
    /// The keys in force, while the host has the customisations in use.
    keys: Option<Arc<dyn customisation::KeysInForce>>,
    /// What a host hears of the action that runs now ([`effort`]).
    told: effort::Told,
    /// While an opening replays an action: its word, when it was played ahead ([`ahead`]).
    ahead: Option<c600_kernel::Played>,
    /// Mathematical names, working orbit and `object.copy` answers (K2, N1; [`names`]).
    names: names::NamesState,
    /// The macro `macro.select` marked (P4-04; [`library`]). It is view state: a reopen keeps none.
    selected: Option<RecordRead>,
    /// The value store of the epoch (T2 draft; [`crate::values`]): the derived and imported values of the runs' kernel
    /// rows and the handles that name them. It is not durable: a restart replaces it (ONE.70).
    values: ValueStore,
}

impl<S: Store> CommandLayer<S> {
    pub(crate) fn empty(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        revision: Revision,
        initial: Snapshot,
        protected: ProtectedSet,
    ) -> CommandLayer<S> {
        let identity = digest(&identity_json(&kernel.identity()));
        let solved = kernel.solved();
        let full_witnessed = initial.model_id() == solved.model_id() && initial.digest() == solved.digest();
        let values = ValueStore::new(revision.epoch);
        let ledger = history::Ledger::at(&initial);
        let completion = completion::Completion::at(&kernel, &initial);
        let start = Node {
            parent: 0,
            recipe: None,
            twists: Vec::new(),
            exit: None,
            partial: None,
            full_witnessed,
            digest: initial.digest().to_owned(),
            depth: 0,
        };
        CommandLayer {
            kernel,
            table: table.with_drafts(),
            secret,
            store,
            profile: Profile::Solving,
            journal_exit: false,
            opening_undo: None,
            protected,
            policy: ProtectionMode::Net,
            epochs: BTreeSet::from([revision.epoch]),
            revision,
            start: initial.clone(),
            current: initial,
            identity,
            order: 0,
            nodes: BTreeMap::from([(0, start)]),
            head: 0,
            changes: BTreeMap::new(),
            ledger,
            completion,
            marks: marks::Marks::default(),
            lines: branches::Lines::default(),
            layers: lock_rows::Followed::default(),
            timer: Box::default(),
            hours: plan::Hours::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            writers: BTreeSet::new(),
            layout_undo: Vec::new(),
            layout_redo: Vec::new(),
            desk_undo: Vec::new(),
            desk_redo: Vec::new(),
            unseen: false,
            explore: None,
            jobs_issued: 0,
            opening_range: None,
            jobs: VecDeque::new(),
            running: BTreeMap::new(),
            stood: BTreeSet::new(),
            fenced: BTreeMap::new(),
            program_capacity: 1,
            host_ceiling: None,
            slot: None,
            ends: Ends::default(),
            frame: None,
            run: None,
            clock: Arc::new(MonotonicClock::new()),
            settle_interval: SETTLE_DRAFT,
            last_seen: None,
            records: BTreeMap::new(),
            macro_versions: BTreeMap::new(),
            kept: BTreeSet::new(),
            rollback: None,
            last_step: None,
            drafted: solving::Drafted::default(),
            step_ids: BTreeSet::new(),
            gestures: BTreeMap::new(),
            origins: BTreeMap::new(),
            filters: BTreeMap::new(),
            filter_state: filters::FilterState::default(),
            comparison: None,
            endgame: None,
            macro_checks: BTreeMap::new(),
            repairs: Vec::new(),
            staged_jumble: None,
            jumble_scramble_results: BTreeMap::new(),
            #[cfg(any(debug_assertions, feature = "test-hooks"))]
            scramble_retry_bound: None,
            checked: None,
            blocks: Arc::default(),
            provenance: None,
            views: None,
            twists: None,
            jumbled: None,
            beginnings: 0,
            history: BTreeMap::new(),
            used: BTreeSet::new(),
            receipts: BTreeMap::new(),
            lost: BTreeMap::new(),
            retained: BTreeMap::new(),
            commit_held: false,
            recovery: None,
            limbo: None,
            generation: 0,
            rec: playback::Rec::default(),
            docs: documents::Docs::default(),
            desk: customisation::Desk::default(),
            keys: None,
            told: effort::Told::default(),
            ahead: None,
            names: names::NamesState::default(),
            selected: None,
            values,
        }
    }

    /// A new session `session` at `initial` with the protected set `protected`, in epoch 1, in the solving profile
    /// ([`CommandLayer::new_with_profile`]). The store records the session's start ([`Store::begin`]); a store that
    /// does not answer durably leaves the layer in read-only recovery.
    pub fn new(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        session: &str,
        initial: Snapshot,
        protected: ProtectedSet,
    ) -> CommandLayer<S> {
        Self::new_with_profile(kernel, table, secret, store, session, initial, protected, Profile::Solving)
    }

    /// [`CommandLayer::new`] in the profile `profile` (BND.17; draft). The host sets it from the place the session
    /// starts: an ordinary session and the practice copy are `solving` (OV-5: the practice copy is a solving session,
    /// BND.15). The session's
    /// start records it ([`Genesis::profile`]), a reopen reads it back ([`CommandLayer::open`]), and no row changes it.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_profile(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        session: &str,
        initial: Snapshot,
        protected: ProtectedSet,
        profile: Profile,
    ) -> CommandLayer<S> {
        let revision = Revision {
            session: session.to_owned(),
            epoch: 1,
            identity: kernel.identity().model_id,
            mode: MODE,
            head: "e0".to_owned(),
            state: 0,
            workspace: 0,
            protection: 0,
            digest: initial.digest().to_owned(),
        };
        let genesis = Genesis {
            session: session.to_owned(),
            identity: kernel.identity(),
            epoch: 1,
            labels: initial.labels().to_vec(),
            digest: initial.digest().to_owned(),
            orbits: protected.orbits().to_vec(),
            profile,
        };
        let mut layer = Self::empty(kernel, table, secret, store, revision, initial, protected);
        layer.profile = profile;
        let fate = layer.store.begin(&genesis);
        layer.settle_fate(fate, "the session's start");
        layer
    }

    /// Reopens the session a [`Reopen`] store holds (KN5.23). Every durable transaction is replayed through the kernel
    /// from the session's start and must reach its recorded digests and revision; the revision, the protected set, the
    /// move tree, the stacks and the durable receipts are restored, and the layer starts a fresh random epoch that no
    /// earlier open of the session drew (L10). A transaction that does not replay, or a record the store could not
    /// read, leaves the layer in read-only recovery after the last transaction that replayed. A command ID the store
    /// does not hold answers `unknown_outcome` ([`CommandLayer::kernel_outcome`], LI.30). A crossing into Jumble on
    /// replays only under its twist menu ([`CommandLayer::open_with_menu`]); here it leaves the layer in read-only
    /// recovery before it.
    ///
    /// The replay checks again what the live path admitted for two kinds of action (finding B7; the owner's reading of
    /// 18 November 2026): a commit replays only from the shell's caller and derives under the protected set and the
    /// policy in force at its place in the journal, and a protection change, or the undo or redo of one, that releases
    /// an orbit replays only with the confirmation stored with it. A journal action that fails either check leaves the
    /// layer in read-only recovery before it with `KN5:consistency.unadmitted_journal_action` (draft), so the session
    /// does not open as an intact writable one. A journal carries no authentication: an edit that rewrites a
    /// program-made action as the solver's own (its caller, its command ID) and that the live path would have admitted
    /// from the shell is not detected.
    pub fn open(kernel: Arc<Kernel>, table: Table, secret: Secret, store: S) -> Result<CommandLayer<S>, Error>
    where
        S: Reopen,
    {
        Self::open_inner(kernel, table, secret, store, None, ahead::helpers(), &mut |_, _| true)
    }

    /// [`CommandLayer::open`] with the twist menu `menu`, read in the exact model `context`, pinned before the replay
    /// ([`CommandLayer::pin_menu`]; draft), so a crossing into Jumble on replays its witness under it. A crossing made
    /// under another menu does not replay, and the layer stays in read-only recovery before it. A `context` of another
    /// model is refused as `pin_menu` refuses it (`KN1:input.identity_mismatch`), and the layer does not open.
    pub fn open_with_menu(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        context: Arc<Context>,
        menu: Menu,
    ) -> Result<CommandLayer<S>, Error>
    where
        S: Reopen,
    {
        Self::open_with_menu_while(kernel, table, secret, store, context, menu, &mut |_, _| true)
    }

    /// [`CommandLayer::open_with_menu`], which asks `goes_on` before each transaction it replays and after the last one,
    /// with the number replayed and the number there are. At a `false` the opening ends with [`code::BY_USER`]. The
    /// answer decides nothing else.
    pub fn open_with_menu_while(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        context: Arc<Context>,
        menu: Menu,
        goes_on: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CommandLayer<S>, Error>
    where
        S: Reopen,
    {
        Self::open_inner(kernel, table, secret, store, Some((context, menu)), ahead::helpers(), goes_on)
    }

    /// `helpers` threads play the journal's words ahead of the replay ([`ahead`]); how many there are changes no answer.
    fn open_inner(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        mut store: S,
        pin: Option<(Arc<Context>, Menu)>,
        helpers: usize,
        goes_on: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CommandLayer<S>, Error>
    where
        S: Reopen,
    {
        let history = store.history()?;
        let genesis = &history.genesis;
        kernel.check_identity(&genesis.identity)?;
        let initial = kernel.state_from_labels(genesis.labels.clone()).filter(|s| s.digest() == genesis.digest);
        let Some(initial) = initial else {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "the session's start state does not match its digest"));
        };
        let orbits: Vec<i64> = genesis.orbits.iter().map(|&orbit| orbit as i64).collect();
        let protected = kernel.protected_set(&orbits)?;
        if protected.orbits() != genesis.orbits.as_slice() {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "the session's protected orbits are not in order"));
        }
        let revision = Revision {
            session: genesis.session.clone(),
            epoch: genesis.epoch,
            identity: kernel.identity().model_id,
            mode: MODE,
            head: "e0".to_owned(),
            state: 0,
            workspace: 0,
            protection: 0,
            digest: initial.digest().to_owned(),
        };
        let profile = genesis.profile;
        let mut layer = Self::empty(kernel.clone(), table, secret, store, revision, initial, protected);
        layer.profile = profile;
        if let Some((context, menu)) = pin {
            layer.pin_menu(context, menu)?;
        }
        layer.epochs.extend(history.epochs.iter().copied());
        let (total, stopped) = (history.transactions.len(), || Error::new(code::BY_USER, "the opening was stopped"));
        ahead::Ahead::of(&kernel, &history.transactions, helpers, |words| {
            for (done, transaction) in history.transactions.iter().enumerate() {
                if !goes_on(done, total) {
                    return Err(stopped());
                }
                layer.ahead = words.take(done);
                let replayed = layer.replay(transaction);
                layer.ahead = None;
                if let Err(error) = replayed {
                    layer.recovery = Some(error);
                    break;
                }
            }
            Ok(())
        })?;
        if !goes_on(total, total) {
            return Err(stopped());
        }
        if layer.recovery.is_none() {
            layer.recovery = history.damaged.clone();
        }
        layer.ledger.notes = layer.store.notes();
        layer.recall_handed_out();
        layer.next_epoch();
        layer.interrupt_timer();
        Ok(layer)
    }

    /// Replays `stand_in`, which has the form of a policy change that changes nothing and stands for an action that moved
    /// the puzzle: a reader of a journal plays the turns itself, and asks the layer about all the rest.
    pub(crate) fn replay_unseen(&mut self, stand_in: &Transaction) -> Result<(), Error> {
        self.unseen = true;
        let judged = self.replay(stand_in);
        self.unseen = false;
        judged
    }

    /// Replays one durable transaction at a reopen and adopts it as stored.
    pub(crate) fn replay(&mut self, stored: &Transaction) -> Result<(), Error> {
        let broken = |detail: &str| Error::new(code::READ_ONLY_RECOVERY, format!("{}: {detail}", stored.event));
        let unadmitted =
            |detail: &str| Error::new(code::UNADMITTED_JOURNAL_ACTION, format!("{}: {detail}", stored.event));
        // A release replays only with its stored confirmation (B7).
        let release = |error: Error| match error.code {
            code::CONFIRMATION_REQUIRED => unadmitted("a release of a protected orbit without its confirmation"),
            _ => error,
        };
        if stored.order != self.order + 1 {
            return Err(broken("the action order is broken"));
        }
        // The rollback row journals only its undo and redo steps (ADR-D01.15).
        if stored.row == ROLLBACK_ROW && !matches!(stored.kind, TransactionKind::Undo | TransactionKind::Redo) {
            return Err(unadmitted("a rollback row whose action is not an undo or redo step"));
        }
        self.replay_solve_note(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_goal(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_line(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_lock(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_block(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_stretch(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_plan(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_next(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_frame(stored).map_err(|detail| unadmitted(&detail))?;
        self.replay_block_reference(stored).map_err(|detail| unadmitted(&detail))?;
        if !self.timer_valid(stored) {
            return Err(unadmitted("invalid solve timer entry"));
        }
        let meta = Meta::replay(stored);
        let writes = matches!(stored.kind, TransactionKind::Record | TransactionKind::Workspace);
        if solving::row(&stored.row) && !writes {
            return Err(unadmitted("a solving row writes records and nothing else"));
        }
        if roles::row(&stored.row) {
            self.replay_role_action(stored).map_err(|detail| unadmitted(&detail))?;
        }
        if !self.may_return(stored) {
            return Err(unadmitted("a return that was not confirmed, or that ends at no mark of the solve"));
        }
        self.replay_mark(stored).map_err(|detail| unadmitted(&detail))?;
        if stored.row == BOX_ROW {
            self.replay_box(stored).map_err(|detail| unadmitted(&detail))?;
        }
        let planned = match stored.kind {
            _ if lifecycle::commit_row(&stored.row) => {
                let plan = self.plan_lifecycle(meta)?;
                if plan.transaction.recipe != stored.recipe || plan.transaction.rotations != stored.rotations {
                    return Err(unadmitted("the lifecycle action does not carry its exact witness"));
                }
                plan
            }
            // A twist's rotation record is adopted as stored: the replay derives the recorded recipe and runs neither
            // the producer nor the chooser again (KN3.9).
            TransactionKind::Commit => {
                if self.jumbled.is_some() {
                    return Err(broken("a retained commit while Jumble is on"));
                }
                // Only the solver's own action commits (KN5.11, KN5.15), and the live path derives a commit under the
                // protected set and the policy in force (B7).
                if !matches!(stored.caller, Caller::Shell) {
                    return Err(unadmitted("a commit whose caller is not the shell"));
                }
                let recipe = self.kernel.recipe(&stored.recipe)?;
                // A partial undo steps back inside the head's entry, as the live path builds it (ADR-D01.15).
                if stored.row == PARTIAL_UNDO_ROW && !self.steps_back_inside(&recipe) {
                    return Err(unadmitted("a partial undo that does not step back inside the head's entry"));
                }
                let inside = self.head_entry().filter(|_| stored.row == PARTIAL_UNDO_ROW);
                if inside.is_some_and(|(entry, _)| self.may_undo_part(entry).is_err()) {
                    return Err(unadmitted("a partial undo of a scramble or a reset"));
                }
                // A one-key commit commits the word of a value the solver kept, as the live press does (ADR-D01.12).
                if stored.row == ONE_KEY_ROW && !self.kept_word(&recipe, stored.block.as_deref()) {
                    return Err(unadmitted("a one-key commit of a word that no record the solver kept holds"));
                }
                let turned = self.turned(&self.current, &recipe, &self.locks())?;
                if !turned.judged.is_free() {
                    return Err(unadmitted("a commit that moves what is locked"));
                }
                self.commit_adoption(meta, recipe, turned.state, turned.word, None)
            }
            TransactionKind::Undo | TransactionKind::Redo => {
                let direction = match stored.kind {
                    TransactionKind::Undo => Direction::Undo,
                    _ => Direction::Redo,
                };
                // Only the solver's own action steps a history: the undo and redo rows are commit rows, which no run
                // reaches (KN5.15, B7).
                if !matches!(stored.caller, Caller::Shell) {
                    return Err(unadmitted("an undo or redo whose caller is not the shell"));
                }
                // The row names the history and the direction: `layout.undo` and `layout.redo` step the layout history,
                // `desk.undo` and `desk.redo` the desk's (ADR-D01.14), `session.undo` and `session.redo` the move
                // history. A multi-step rollback's step is a
                // move-history step under command `{gesture}#{i}/{k}`, and a step after the first follows its
                // gesture's step before it with the same k in the same direction, as the live gesture writes them
                // (ADR-D01.15; R2-5).
                let history = match (History::of(&stored.row), stored.row == ROLLBACK_ROW) {
                    (Some((history, named)), false) if named == direction => history,
                    (None, true) => {
                        let Some((gesture, step, of)) = rollback_step(&stored.command) else {
                            return Err(unadmitted("a rollback step whose command names no gesture, step and count"));
                        };
                        let follows = self.last_step.as_ref().is_some_and(|last| {
                            last.gesture == gesture
                                && step.checked_sub(1) == Some(last.step)
                                && last.of == of
                                && last.kind == stored.kind
                                && last.epoch == stored.revision.epoch
                        });
                        if step > 1 && !follows {
                            return Err(unadmitted(
                                "a rollback step that does not follow its gesture's step before it in its epoch",
                            ));
                        }
                        let gesture_key = (stored.caller.scope(), gesture.to_owned());
                        if step == 1
                            && (self.receipts.contains_key(&gesture_key) || self.gestures.contains_key(&gesture_key))
                        {
                            return Err(unadmitted("a rollback whose gesture ID an earlier action used"));
                        }
                        if self.receipts.contains_key(&(stored.caller.scope(), stored.command.clone())) {
                            return Err(unadmitted("a rollback step whose command ID an earlier action used"));
                        }
                        History::Moves
                    }
                    _ => {
                        return Err(broken("an undo or redo action whose row is not its direction's undo or redo row"))
                    }
                };
                if stored.target != self.stack(history, direction).last().copied() {
                    return Err(broken("the action does not invert or repeat the top of its stack"));
                }
                self.plan_step(meta, history, direction, &Locks::none()).map_err(release)?
            }
            TransactionKind::Protection => {
                let orbits: Vec<i64> = stored.orbits.iter().map(|&orbit| orbit as i64).collect();
                let set = self.kernel.protected_set(&orbits)?;
                self.plan_orbits(meta, set).map_err(release)?
            }
            TransactionKind::Workspace => {
                let (Some(job), Some(result)) = (stored.job, stored.result.as_deref()) else {
                    return Err(broken("a workspace completion names no job and result"));
                };
                // No run reaches a stored workspace row's job (ONE.52, findings B3 and B4: [`Self::runtime_may`]), a
                // layout-history step included (ADR-D01.14), so a completion the journal gives to a run was never
                // admitted (B7). A script of a research session may write a claim and start its check (ADR-D02.1).
                let stored_workspace = self.table.row(&stored.row).is_some_and(|row| row.kind == Kind::Workspace);
                let by_script = claims(&stored.row) && self.profile == Profile::Research;
                if stored_workspace && !by_script && !matches!(stored.caller, Caller::Shell) {
                    return Err(unadmitted("a workspace row's completion whose caller is not the shell"));
                }
                // No job's completion writes the applied grip map or the macro base, and none comes under their rows,
                // which run no job and write only their own record (EV4.8, EV4.9).
                if [GRIP_REBIND_ROW, MACRO_SAVE_ROW, variants::CREATE].contains(&&*stored.row) {
                    return Err(unadmitted("a job's completion under the grip map's or the macro base's row"));
                }
                let things = stored.row == things::ROW;
                let note = |write: &RecordWrite| macro_notes::read(&write.name, write.value.as_ref()?);
                if stored.row != crate::documents::MACRO_IMPORT_ROW
                    && !things
                    && stored.records.iter().any(|write| note(write).is_some())
                {
                    return Err(unadmitted("a job's completion that writes a macro's note"));
                }
                let sockets = |write: &RecordWrite| sockets::read(&write.name, write.value.as_ref()?);
                if !things && stored.records.iter().any(|write| sockets(write).is_some()) {
                    return Err(unadmitted("a job's completion that writes a macro's sockets"));
                }
                let constructed = |write: &RecordWrite| endgame::read(&write.name, write.value.as_ref()?);
                if !things && stored.records.iter().any(|write| constructed(write).is_some()) {
                    return Err(unadmitted("a job's completion that writes the values of a construction"));
                }
                let referred = |write: &RecordWrite| reference::read(&write.name, write.value.as_ref()?);
                if !things && stored.records.iter().any(|write| referred(write).is_some()) {
                    return Err(unadmitted("a job's completion that writes the solver's reference"));
                }
                if things {
                    self.replay_things(stored).map_err(|detail| unadmitted(&detail))?;
                } else if stored.row == JUMBLE_SCRAMBLE_ROW {
                    self.replay_jumble_scramble(stored)?;
                } else if stored.row == crate::documents::MACRO_IMPORT_ROW {
                    self.replay_macro_import(stored).map_err(|detail| unadmitted(&detail))?;
                } else if setups::row(&stored.row) {
                    self.replay_setup(stored)?;
                } else if compose::row(&stored.row) {
                    self.replay_composition(stored).map_err(|detail| unadmitted(&detail))?;
                } else if solving::row(&stored.row) {
                    self.replay_solving_writes(stored).map_err(|detail| unadmitted(&detail))?;
                } else if !roles::switches(&stored.row)
                    && stored.records.iter().any(|write| reserved_by_row(&write.name))
                {
                    return Err(unadmitted("a job's completion that writes the grip map or the macro base"));
                }
                if !things && stored.records.iter().any(|write| write.name == HAND) && !hand_record(stored) {
                    return Err(unadmitted("invalid hand layout"));
                }
                if customisation::change_in(stored).is_err() {
                    return Err(unadmitted(
                        "a change of the customisations that the solver did not confirm as it stands",
                    ));
                }
                let writes = self.checked_writes(&stored.row, result, Cow::Borrowed(&stored.records));
                let writes = writes.map_err(|error| unadmitted(&error.detail))?;
                self.jobs_issued = self.jobs_issued.max(job);
                // The records' blocks were read when the job finished (PS1.16), so the replay needs no reader.
                let mut planned = self.workspace_adoption(meta, job, writes, stored.budget);
                planned.transaction.target = stored.target.filter(|_| stored.row == branches::TAKE);
                planned
            }
            // The record's block was read when the record was written (PS1.16), so the replay needs no reader. The
            // applied grip map and the macro base are written only by their own rows from the shell, as the live path
            // writes them (EV4.8, EV4.9; B7).
            TransactionKind::Record => match &stored.record {
                Some(write @ RecordWrite { name, value: Some(value) }) => {
                    reserved_write(stored, name, value, self).map_err(|detail| unadmitted(&detail))?;
                    self.check_filter_writes(&stored.row, stored.kind, std::slice::from_ref(write), None)
                        .map_err(|error| unadmitted(&error.detail))?;
                    self.plan_record(meta, name.clone(), value.clone())
                }
                _ => return Err(broken("a record write names no record and value")),
            },
            TransactionKind::Policy => match stored.policy {
                Some(policy) => self.plan_policy(meta, policy),
                None => return Err(broken("a policy change names no policy")),
            },
            // A crossing replays its witness under the menu pinned before the replay, and its record must be the one
            // the replay makes ([`agrees`]).
            TransactionKind::Crossing => {
                if stored.row != JUMBLE_ON_ROW || self.jumbled.is_some() {
                    return Err(broken("a crossing is not an entry from Jumble off"));
                }
                if self.twists.is_none() {
                    return Err(broken("a crossing replays only under its twist menu (open_with_menu)"));
                }
                self.plan_entry(meta)?
            }
            // A pose move replays its recorded exact twist, which must be an item of the pinned menu, from the head's
            // poses; neither the producer nor the chooser runs again (KN3.9).
            TransactionKind::JumbleMove => {
                if stored.row != JUMBLE_TWIST_ROW || self.jumbled.is_none() {
                    return Err(broken("a jumble move is not a pose move of `jumble.twist.menu` with Jumble on"));
                }
                let (Some(twists), Some(record)) = (&self.twists, &stored.rotation) else {
                    return Err(broken("a jumble move replays only under its twist menu, with its rotation"));
                };
                let twist = rotation::replay(&twists.context, record)
                    .map_err(|error| broken(&format!("the rotation record does not replay: {error}")))?;
                if !twists.menu.contains(&twists.context, &twist) {
                    return Err(broken("the recorded rotation is not an item of the pinned menu"));
                }
                self.plan_pose(meta, twist, record.clone())?
            }
            // A word commit replays its recorded exact twists in order, each an item of the pinned menu other than its
            // identity, from the head's poses under the protection in force at its place in the journal, as the live
            // row derives it; neither the producer nor the chooser runs again (KN3.9). Only the solver's own action
            // commits a word (KN5.15).
            TransactionKind::JumbleWord => {
                if ![JUMBLE_WORD_ROW, RESTORE_ROW].contains(&&*stored.row) || self.jumbled.is_none() {
                    return Err(broken("a word commit is not a menu word of `jumble.word.commit` with Jumble on"));
                }
                if !matches!(stored.caller, Caller::Shell) {
                    return Err(unadmitted("a word commit whose caller is not the shell"));
                }
                let Some(twists) = &self.twists else {
                    return Err(broken("a word commit replays only under its twist menu"));
                };
                if stored.rotations.is_empty() {
                    return Err(broken("a word commit names no rotation"));
                }
                let mut word = Vec::with_capacity(stored.rotations.len());
                for record in &stored.rotations {
                    let twist = rotation::replay(&twists.context, record)
                        .map_err(|error| broken(&format!("a rotation record does not replay: {error}")))?;
                    if !twists.menu.contains(&twists.context, &twist) {
                        return Err(broken("a recorded rotation is not an item of the pinned menu"));
                    }
                    if *twist.matrix == identity4() {
                        return Err(unadmitted("a word commit with the menu's identity item"));
                    }
                    word.push(twist);
                }
                self.plan_word(meta, word, stored.rotations.clone())?
            }
            // An exit checks A5's label checkpoint again at the replayed poses, and its record must be the one the
            // check makes ([`agrees`]).
            TransactionKind::Exit => {
                if stored.row != JUMBLE_OFF_ROW || self.jumbled.is_none() {
                    return Err(broken("an exit is not `jumble.off` with Jumble on"));
                }
                self.plan_exit(meta)?
            }
            TransactionKind::Branch => self.replay_branch(meta, stored)?,
        };
        if !agrees(&planned.transaction, stored) {
            return Err(broken("the replay does not reach the recorded action"));
        }
        // An action journals only the part blocks the session did not keep yet ([`Self::parts_to_keep`]).
        if stored.blocks.iter().any(|block| self.blocks.contains_key(&sha256_hex(block.as_bytes()))) {
            return Err(broken("the action keeps a part block the session keeps already"));
        }
        self.adopt(Adoption { transaction: stored.clone(), ..planned });
        Ok(())
    }

    /// Draws a fresh random epoch that the session never had and records it (L10).
    fn next_epoch(&mut self) {
        let epoch = fresh_epoch(&self.epochs);
        self.epochs.insert(epoch);
        self.revision.epoch = epoch;
        self.values = ValueStore::new(epoch);
        self.names.end_copies();
        // A recovery reader still needs a fresh command-ID space. Never append
        // to a session whose replay has already failed.
        if self.recovery.is_none() {
            let fate = self.store.begin_epoch(epoch);
            self.settle_fate(fate, "the new epoch");
        }
    }

    /// Puts the layer into read-only recovery unless a write of `what` was durable.
    fn settle_fate(&mut self, fate: Fate, what: &str) {
        match fate {
            Fate::Durable => {}
            Fate::RolledBack(error) => self.recovery = Some(error),
            Fate::Unknown => {
                self.recovery =
                    Some(Error::new(code::COMMIT_FATE, format!("the store cannot say whether {what} landed")))
            }
        }
    }

    /// The digest of the identity block's canonical JSON, which a token binds (L9).
    pub fn identity_binding(&self) -> String {
        self.identity.clone()
    }

    pub fn kernel(&self) -> &Arc<Kernel> {
        &self.kernel
    }

    pub fn table(&self) -> &Table {
        &self.table
    }

    /// Registers a language-defined row (KN5.3) with no label and no grant: [`CommandLayer::register_overlay_with`]
    /// with the default [`Registration`], so a `file` row is refused.
    pub fn register_overlay(
        &mut self,
        id: &str,
        kind: Kind,
        arguments: &[(&str, &str)],
        overlay: Overlay,
    ) -> Result<(), Error> {
        self.register_overlay_with(id, kind, arguments, overlay, Registration::default())
    }

    /// Registers a language-defined row with its label and the capabilities the solver granted its module (KN5.3,
    /// EV4.1). [`Table::register_overlay_with`] says what is refused. The generation advances, since the overlay rows
    /// are an input of availability (LI.21); a refusal changes nothing.
    pub fn register_overlay_with(
        &mut self,
        id: &str,
        kind: Kind,
        arguments: &[(&str, &str)],
        overlay: Overlay,
        registration: Registration,
    ) -> Result<(), Error> {
        self.table.register_overlay_with(id, kind, arguments, overlay, registration)?;
        self.generation += 1;
        Ok(())
    }

    /// Serves stored row `id` with a built-in tool's entry (draft; LP3's C6). An invocation of the row admits a program
    /// job for the entry, as for an overlay row, and the row keeps H-08's shape. [`Table::serve_row`] says which rows
    /// can be served and what is refused. The generation advances as for a registration.
    pub fn serve_row(&mut self, id: &str, overlay: Overlay) -> Result<(), Error> {
        self.table.serve_row(id, overlay)?;
        self.generation += 1;
        Ok(())
    }

    /// Stores language-defined row `id`'s metadata (draft; KN5.5, KN5.7, LI.20), which its availability reads with no
    /// language code running ([`CommandLayer::availability`]). [`Table::declare`] says what is refused. The generation
    /// advances, since the static verdicts are an input of availability (LI.21); a refusal changes nothing.
    pub fn declare_overlay(&mut self, id: &str, metadata: Metadata) -> Result<(), Error> {
        self.table.declare(id, metadata)?;
        self.generation += 1;
        Ok(())
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// The store, to inject its faults. A test hook: a write through it bypasses every gate, so it exists only in the
    /// builds of [`CommandLayer::hold_commit_lane`] (draft; L15).
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    pub fn revision(&self) -> &Revision {
        &self.revision
    }

    /// The retained state at the head. With Jumble on, the retained state the crossing entered from;
    /// [`CommandLayer::jumbled`] is the head's value.
    pub fn snapshot(&self) -> &Snapshot {
        &self.current
    }

    /// Whether the Full head has a verified witness from solved (draft, Astra IR-05).
    /// A label-only genesis supplies no witness, and a retained replay keeps its base's claim.
    pub fn full_head_witnessed(&self) -> bool {
        let head = &self.nodes[&self.head];
        head.full_witnessed && head.digest == self.current.digest()
    }

    /// The jumbling engine's value at the head with Jumble on, under the pinned menu; `None` with Jumble off (draft).
    pub fn jumbled(&self) -> Option<&Derived> {
        self.jumbled.as_ref().map(|jumbled| &jumbled.derived)
    }

    /// How often another solve began here, or the solver went back to the one before, or Jumble went on or off. The number
    /// only grows, so what was asked for at an earlier one is of a solve that is over, also where the state is the same.
    pub fn beginnings(&self) -> u64 {
        self.beginnings
    }

    /// The epoch's value store (T2 draft; [`crate::values`]): the derived and imported values that the runs' kernel
    /// rows made in this epoch, and their handles. A restart replaces it ([`CommandLayer::restart`]).
    pub fn values(&self) -> &ValueStore {
        &self.values
    }

    /// The epoch's value store, for a host bridge that serves the kernel rows (T2 draft).
    pub fn values_mut(&mut self) -> &mut ValueStore {
        &mut self.values
    }

    /// What the jumbling kernel rows read at the head (T2 draft): the head's jumbling value with Jumble on, the
    /// revision, the locks that are closed and the epoch's value store, borrowed together.
    pub fn tower_at_head(&mut self) -> TowerAtHead<'_> {
        let locks = self.locks();
        TowerAtHead {
            head: self.jumbled.as_ref().map(|jumbled| &jumbled.derived),
            revision: &self.revision,
            locks,
            values: &mut self.values,
        }
    }

    /// KN2.4's `positions` row at the head (draft; CT-LB2-04): where each named piece's stickers are, as
    /// [`Kernel::positions`] reads them, with its refusal of a piece outside 0 to 177,119. It is a row of the retained
    /// workflow, so Jumble on refuses it (LG2.8): the retained state is then the one the crossing entered from. A read
    /// changes nothing.
    pub fn positions(&self, pieces: &[i64]) -> Result<Vec<PiecePosition>, Error> {
        self.retained_mode()?;
        Ok(self.kernel.positions(&self.current, pieces)?)
    }

    /// KN2.4's `labels` row at the head, read for whole positions (draft; a work sheet's position roles, U1-057): the
    /// piece whose stickers fill each named position, or `None` while no one piece fills it ([`Kernel::occupants`]), with
    /// its refusal of a position outside 0 to 177,119. Jumble on refuses it, as it refuses [`CommandLayer::positions`],
    /// even when no position is named. A read changes nothing.
    fn occupants(&self, positions: &[i64]) -> Result<Vec<Option<i64>>, Error> {
        self.retained_mode()?;
        let found = self.kernel.occupants(&self.current, positions)?;
        Ok(found.into_iter().map(|piece| piece.map(|piece| piece as i64)).collect())
    }

    /// The structure row that `structure.compare` reads (draft; LP3's C6, step 1 item 3): two cells compared, as
    /// [`Kernel::compare_cells`] counts their face steps, with its refusal of a cell outside 0 to 599. Jumble on
    /// refuses it, as it refuses [`CommandLayer::positions`] (LG2.8). A read changes nothing.
    pub fn compare_cells(&self, first: i64, second: i64) -> Result<CellComparison, Error> {
        self.retained_mode()?;
        Ok(self.kernel.compare_cells(first, second)?)
    }

    /// The counts that `filter.preview` reads for a layer predicate (draft; LP3's C6, step 1 item 3): the positions
    /// and slots of each layer around `cell`, as [`Kernel::cell_layers`] counts them. Jumble on refuses it, as it
    /// refuses [`CommandLayer::positions`] (LG2.8), since the positions are the retained model's. A read changes
    /// nothing.
    pub fn cell_layers(&self, cell: i64) -> Result<Vec<LayerCounts>, Error> {
        self.retained_mode()?;
        Ok(self.kernel.cell_layers(cell)?)
    }

    /// One layer of [`CommandLayer::cell_layers`], as [`Kernel::layer_counts`] counts it, with its refusal of a layer
    /// past the cell's last.
    pub fn layer_counts(&self, cell: i64, layer: i64) -> Result<LayerCounts, Error> {
        self.retained_mode()?;
        Ok(self.kernel.layer_counts(cell, layer)?)
    }

    /// The members that `structure.layer` reads for a layer predicate (draft; LP3's C6): the positions of one layer
    /// around `cell` and their home slots, as [`Kernel::layer_members`] gives them, with the refusals of
    /// [`CommandLayer::layer_counts`]. A read changes nothing.
    pub fn layer_members(&self, cell: i64, layer: i64) -> Result<LayerMembers, Error> {
        self.retained_mode()?;
        Ok(self.kernel.layer_members(cell, layer)?)
    }

    /// KN4.3's journal query (draft; LP3's C8): at most `limit` events of the move tree, newest first, from the event
    /// `from` (the head for `None`) along its parents toward the start ([`journal`]). `cursor` continues an earlier
    /// page of the same walk at its `next`. The move tree is durable, so the walk answers for the events of every
    /// epoch, with Jumble on or off; its cost is linear in the page and flat in the history, and a read changes
    /// nothing. Refusals, in this order: a `limit` of 0 or above [`JOURNAL_PAGE_LIMIT`], `KN5:input.argument_form`; a
    /// `from` the move tree does not hold, `KN2:stale.revision_gone`; a cursor of another walk, session or launch,
    /// `KN5:input.argument_form`.
    pub fn journal(&self, from: Option<u64>, limit: u64, cursor: Option<&str>) -> Result<JournalPage, Error> {
        if limit == 0 || limit > JOURNAL_PAGE_LIMIT {
            let detail = format!("a journal page holds 1 to {JOURNAL_PAGE_LIMIT} events");
            return Err(Error::new(code::ARGUMENT_FORM, detail));
        }
        let first = from.unwrap_or(self.head);
        if !self.nodes.contains_key(&first) {
            let detail = format!("the move tree holds no event {}", journal::event_name(first));
            return Err(Error::new(code::REVISION_GONE, detail));
        }
        let session = &self.revision.session;
        let mut node = match cursor {
            None => first,
            Some(cursor) => journal::cursor_next(cursor, &self.secret, session, from)
                .filter(|next| self.nodes.contains_key(next))
                .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "the cursor continues another walk"))?,
        };
        let mut entries = Vec::new();
        loop {
            entries.push(self.journal_entry(node));
            if node == 0 {
                return Ok(JournalPage { entries, next: None });
            }
            node = self.nodes[&node].parent;
            if entries.len() as u64 == limit {
                return Ok(JournalPage { entries, next: Some(journal::cursor(&self.secret, session, from, node)) });
            }
        }
    }

    /// The journal entry of the move tree's node `order`, which the tree holds. Its kind follows from the node alone:
    /// the start is node 0, a commit keeps its recipe, a pose move its twist and a word commit its twists (both
    /// `pose`), an exit its mark, and a crossing is the node with none of them.
    fn journal_entry(&self, order: u64) -> JournalEntry {
        let node = &self.nodes[&order];
        let kind = if order == 0 {
            EntryKind::Start
        } else if node.recipe.is_some() {
            EntryKind::Commit
        } else if !node.twists.is_empty() {
            EntryKind::Pose
        } else if node.exit.is_some() {
            EntryKind::Exit
        } else {
            EntryKind::Crossing
        };
        let letters = node.recipe.as_ref().map_or(0, |recipe| recipe.primitive_count() as u64);
        let solved = order == 0 && node.digest == self.kernel.solved().digest();
        JournalEntry { order, kind, letters, solved, exit: node.exit.clone() }
    }

    /// The digest of the state at the head: the labels' digest with Jumble off, the pose digest with Jumble on. The
    /// revision's digest and an action's `pre` and `post` are this digest.
    fn state_digest(&self) -> &str {
        match &self.jumbled {
            Some(jumbled) => &jumbled.digest,
            None => self.current.digest(),
        }
    }

    /// LG2.8: the retained workflow's rows need Jumble off (`KN5:input.retained_tool_needs_jumble_off`).
    fn retained_mode(&self) -> Result<(), Error> {
        match self.jumbled {
            Some(_) => Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "the retained workflow needs Jumble off")),
            None => Ok(()),
        }
    }

    /// Whether `row`, a query of the jumbling engine's poses, can read them: the host pinned a twist menu
    /// (`KN5:input.row_not_built` otherwise) and Jumble is on (`KN5:input.menu_word_needs_jumble_on` otherwise; draft:
    /// the registry has no code of its own for a jumbling query with Jumble off).
    fn jumble_mode(&self, row: &str) -> Result<(), Error> {
        match (&self.twists, &self.jumbled) {
            (None, _) => Err(Error::new(code::ROW_NOT_BUILT, format!("`{row}` needs the host's pinned twist menu"))),
            (Some(_), None) => {
                Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, format!("`{row}` reads the poses: Jumble is off")))
            }
            (Some(_), Some(_)) => Ok(()),
        }
    }

    pub fn protected(&self) -> &ProtectedSet {
        &self.protected
    }

    /// The protection policy in force, Net or Strict: Net from a session's start, then what the last
    /// `protection.policy.set`, or the undo or redo of one, left.
    pub fn policy(&self) -> ProtectionMode {
        self.policy
    }

    /// The session's profile (BND.15, BND.17; draft), set when the host created the session and read back by a reopen.
    /// A host sets a run's profile from it (BND.17).
    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// Turns `recipe` from `base` and asks `locks` about it: Net judges the end of the complete operation, Strict every
    /// executed literal prefix (KN2.7, LB2.3). A word that an opening played ahead is not played again.
    fn turned(&self, base: &Snapshot, recipe: &Recipe, locks: &Locks) -> Result<Turned, Error> {
        let (net, none) = (ProtectionMode::Net, ProtectedSet::none());
        let turned = match self.ahead.as_ref().filter(|played| played.recipe() == recipe) {
            Some(played) => self.kernel.derive_played(net, base, played, &none),
            None => {
                let mut done = self.told.done();
                let mut next = || {
                    self.told.reach(done);
                    done += 1;
                    true
                };
                let turned = self.kernel.derive_while(net, base, recipe, &none, &mut next);
                turned.map(|turned| turned.expect("nothing stops it"))
            }
        };
        locks.turned(&self.kernel, base, recipe, turned.map_err(kernel_error)?)
    }

    /// The pending preview of a retained word; a menu word's is [`CommandLayer::word_preview`].
    pub fn preview(&self) -> Option<&Preview> {
        match self.slot.as_ref()? {
            Slot::Retained(preview) => Some(preview),
            Slot::Word(_) => None,
        }
    }

    /// The preview the solver is shown: the pending preview while a frame presents it.
    fn shown(&self) -> Option<&PreviewHead> {
        self.slot.as_deref().filter(|p| p.state == PreviewState::Presented)
    }

    /// Whether run `run` may prepare a preview now. Only inside a command the solver invoked (finding B2 of the KN5
    /// boundary attack, ONE.34; the owner's reading of 18 November 2026, `docs/wiki/decisions/owner-decisions-2026-11-18.md`):
    /// the one check is here, not in each host, and it is on ([`SOLVER_COMMAND_CHECK`]). Such a run may replace the
    /// preview the solver is shown (ADR-D01.9, which answers KN5.12; owner, 22 November 2026, and supersedes the
    /// refusal of findings B1 and L17's reading): the replacement takes a new ID when it builds, carries the mark of the
    /// change ([`Preview::replaced`]), and its commit waits out the settle interval ([`Self::settled`]). A recording
    /// never replaces a preview: a run inside a `recording.play` job is refused while a preview is pending
    /// (`LG3:capability.not_granted`).
    fn run_may_preview(&self, run: &str) -> Result<(), Error> {
        if SOLVER_COMMAND_CHECK && !self.inside_solver_command(run) {
            let detail = format!("run `{run}` is not inside a command the solver invoked (ONE.34)");
            return Err(Error::new(code::OUTSIDE_SOLVER_COMMAND, detail));
        }
        if let Some(pending) = self.slot.as_ref().filter(|_| self.in_recording(run)) {
            let detail = format!("a recording never replaces a preview (ADR-D01.9): preview {} is pending", pending.id);
            return Err(Error::new(code::NOT_GRANTED, detail));
        }
        Ok(())
    }

    /// Whether run `run` runs inside a `recording.play` job: its job, or a job of a run that invoked it, is an unattended
    /// step a playback started ([`CommandLayer::played_child`]). A chain that does not get older is not followed.
    fn in_recording(&self, run: &str) -> bool {
        let mut run = run.to_owned();
        let mut below = u64::MAX;
        loop {
            let Some(job) = ProgramJob::job_of(&run).filter(|&job| job < below) else {
                return false;
            };
            let Some(program) = self.running.get(&job) else {
                return false;
            };
            if self.played_child(program) {
                return true;
            }
            match &program.caller {
                Caller::Shell => return false,
                Caller::Runtime { run: parent } => (run, below) = (parent.clone(), job),
            }
        }
    }

    /// The mark a preview built now carries (ADR-D01.9): the preview the solver last saw, while no action of theirs has
    /// ended it (`last_seen`). A replacement of an unseen replacement, or a preview built into a slot that a
    /// run's cancel emptied, keeps the mark of the preview the solver did see. The host reports each frame before the
    /// input that follows it (RM.26), so a preview on screen is one the layer has read.
    fn replacing(&self) -> Option<u64> {
        self.last_seen
    }

    /// Whether a press of the commit key on `p` waits out the settle interval: `p` replaced a preview the solver saw
    /// (ADR-D01.9), or a run prepared it (draft reading: a key-down never commits on its first frame a word a program
    /// prepared, also when it replaced a preview the solver had not yet seen or filled an empty slot). A part of such a
    /// word waits as the whole does.
    fn settles(p: &PreviewHead) -> bool {
        p.replaced.is_some() || p.prepared
    }

    /// ADR-D01.9's settle interval: a preview that waits ([`Self::settles`]) commits only once the interval has passed
    /// since the layer read the first frame of its current presentation, so a key-down never commits a preview the
    /// solver has not seen. A press inside the interval is refused before its token is spent
    /// (`KN5:busy.preview_settling`; draft), and the next press after it commits. A presentation that ends and starts
    /// again waits again. [`CommandLayer::settle_remaining`] says how long the pending preview still waits.
    fn settled(&self, p: &PreviewHead) -> Result<(), Error> {
        let since = match &self.run {
            Some((run, _, since)) if *run == p.id => *since,
            _ => return Err(Error::new(code::NO_FRESH_PREVIEW, format!("preview {} is not presented", p.id))),
        };
        let shown = self.clock.now().saturating_sub(since);
        if shown < self.settle_interval {
            let (shown, interval) = (shown.as_millis(), self.settle_interval.as_millis());
            let why = if p.replaced.is_some() { "replaced a shown preview" } else { "was prepared by a run" };
            let detail = format!("preview {} {why} and has been shown {shown} of {interval} ms", p.id);
            return Err(Error::new(code::PREVIEW_SETTLING, format!("{detail} (ADR-D01.9)")));
        }
        Ok(())
    }

    /// Whether run `run` is inside a command the solver invoked: the run is a program job's run
    /// ([`ProgramJob::run`]), the host has taken that job and not yet reported it, and the job was invoked by the shell,
    /// or by a run that is itself inside a command the solver invoked. A job is invoked by a run only while that run's
    /// job runs, so its job is older; a chain that does not get older is not followed.
    fn inside_solver_command(&self, run: &str) -> bool {
        let mut run = run.to_owned();
        let mut below = u64::MAX;
        loop {
            let Some(job) = ProgramJob::job_of(&run).filter(|&job| job < below) else {
                return false;
            };
            let Some(program) = self.running.get(&job) else {
                return false;
            };
            match &program.caller {
                Caller::Shell => return true,
                Caller::Runtime { run: parent } => (run, below) = (parent.clone(), job),
            }
        }
    }

    /// The state of any preview this epoch built.
    pub fn preview_state(&self, id: u64) -> Option<PreviewState> {
        match &self.slot {
            Some(p) if p.id == id => Some(p.state),
            _ if self.jobs.iter().any(|job| job.id == id && job.previews()) => Some(PreviewState::Building),
            _ => self.history.get(&id).copied(),
        }
    }

    /// Advances whenever availability may change: a preview's creation, presentation, cancellation or replacement, a
    /// lane's admission or release, an adoption, a protection change, a restart (CT-KN5-12).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the session is in read-only recovery, and why.
    pub fn recovery(&self) -> Option<&Error> {
        self.recovery.as_ref()
    }

    /// Sets how many program jobs the program lane holds (LI.22's host setting).
    pub fn set_program_capacity(&mut self, capacity: usize) {
        self.program_capacity = capacity.max(1);
    }

    /// Sets the host's budget ceiling (BM3; draft). A program row's budget must fit the lower of this and the session
    /// profile's ceiling ([`Profile::budget_ceiling`]) in each dimension, so a host ceiling above the profile's
    /// raises nothing.
    pub fn set_budget_ceiling(&mut self, ceiling: Budget) {
        self.host_ceiling = Some(ceiling);
    }

    /// The ceiling a program row's budget must fit: the session profile's, lowered by the host's in each dimension.
    pub fn budget_ceiling(&self) -> Budget {
        let profile = self.profile.budget_ceiling();
        self.host_ceiling.map_or(profile, |host| profile.min(host))
    }

    /// The current preview dependencies for a draft digest (KN0.8).
    pub fn deps(&self, draft: &str) -> PreviewDeps {
        PreviewDeps {
            epoch: self.revision.epoch,
            identity: self.revision.identity.clone(),
            mode: self.revision.mode,
            state: self.revision.state,
            protection: self.revision.protection,
            draft: draft.to_owned(),
        }
    }

    /// The filter preview that completed `filter.preview` job `job` made, while the layer keeps it (KN0.9; draft): a
    /// `FilterPreviewRef` names it by `job` and the epoch it was made in ([`FilterPreview::reference`]). As the layer
    /// keeps a new one, it drops the stale ones, one of the same definition on the same basis, and those asked for first
    /// when over eight are left. So a missing preview and a stale one are refused alike.
    pub fn filter_preview(&self, job: u64) -> Option<&FilterPreview> {
        self.filters.get(&job).map(Arc::as_ref)
    }

    /// The current filter-preview dependencies for a resolved filter's digest (KN0.9).
    pub fn filter_deps(&self, filter: &str) -> FilterPreviewDeps {
        FilterPreviewDeps {
            epoch: self.revision.epoch,
            identity: self.revision.identity.clone(),
            mode: self.revision.mode,
            state: self.revision.state,
            filter: filter.to_owned(),
        }
    }

    /// Every `FilterRef` argument of `args` must resolve when a job is admitted. A filter row resolves its own, with the
    /// job it plans ([`Self::admit_filter_row`]).
    fn check_filter_refs(&self, row: &Row, args: &BTreeMap<String, Value>) -> Result<(), Error> {
        if filter_writes::is_filter_row(&row.id) {
            return Ok(());
        }
        for (name, value) in args {
            if row.arguments.get(name).is_some_and(|ty| ty.strip_suffix('?').unwrap_or(ty) == "FilterRef") {
                self.check_filter_source(value)?;
            }
        }
        Ok(())
    }

    /// The gate `fresh_filter_preview` (LI.41), for a row that takes it: the filter preview its `FilterPreviewRef`
    /// argument names must be one the layer keeps, made in the reference's epoch, and fresh
    /// ([`CommandLayer::filter_fresh`]), or the row is refused with `KN5:stale.filter_preview`. No other opening gives a
    /// filter's job the same ID, and no epoch comes back, so a reference from before a reopen names nothing. The gate
    /// reads neither the word-preview slot nor a presentation. The layer checks it when it admits the job; when the
    /// job's output is published, it checks the preview that the job was admitted with once more (KN0.9), which it may
    /// have stopped keeping meanwhile.
    fn fresh_filter_gate(&self, row: &Row, args: &Value) -> Result<(), Error> {
        if !row.has_gate(FRESH_FILTER_PREVIEW) {
            return Ok(());
        }
        let named = row.arguments.iter().find(|(_, ty)| ty.as_str() == "FilterPreviewRef").map(|(name, _)| name);
        let reference = named.and_then(|name| filter::filter_preview_ref(args.get(name)?));
        let kept = reference.and_then(|(job, epoch)| self.filters.get(&job).filter(|f| f.deps.epoch == epoch));
        self.check_filter_fresh(kept)
    }

    /// Refuses a filter preview that is missing or stale.
    fn check_filter_fresh(&self, preview: Option<&Arc<FilterPreview>>) -> Result<(), Error> {
        let Some(f) = preview else {
            let detail = "the filter preview the row names is not one the layer keeps";
            return Err(Error::new(code::STALE_FILTER_PREVIEW, detail));
        };
        if !self.filter_fresh(f) {
            let detail = "the filter preview's dependencies differ from the current ones";
            return Err(Error::new(code::STALE_FILTER_PREVIEW, detail));
        }
        Ok(())
    }

    /// `kernel.undo_hint`: the current order and the eligible target for `direction`, read together (LI.9).
    pub fn undo_hint(&self, direction: Direction) -> Option<ActionHint> {
        self.hint(History::Moves, direction)
    }

    /// The layout history's hint (ADR-D01.14; draft): the current order and the eligible target of `layout.undo` or
    /// `layout.redo`, read together, as [`CommandLayer::undo_hint`] reads the move history's.
    pub fn layout_hint(&self, direction: Direction) -> Option<ActionHint> {
        self.hint(History::Layout, direction)
    }

    /// The hint of the desk's history (ADR-D01.14; draft): the current order and the eligible target of `desk.undo` or
    /// `desk.redo`, read together, as [`CommandLayer::undo_hint`] reads the move history's.
    pub fn desk_hint(&self, direction: Direction) -> Option<ActionHint> {
        self.hint(History::Desk, direction)
    }

    /// The window's 100 positions around the cursor. Null entries move through
    /// the ordinary prepared overlay route. Never return another row's records.
    /// `now` is the arrangement that the solver made by hand and that stands in no step.
    pub fn hand_layouts(&self) -> Value {
        let redo = self.layout_redo.len().min(99 - self.layout_undo.len().min(50));
        let at = self.layout_undo.len().min(99 - redo);
        let undo = self.layout_undo.iter().rev().take(at).rev();
        let steps = undo.chain(self.layout_redo.iter().rev().take(redo)).map(|order| {
            if let Some(Change::Records { after, .. }) = self.changes.get(order) {
                if let [RecordWrite { name, value: Some(v) }] = after.as_slice() {
                    if name == HAND && v.provenance == HAND {
                        return v.payload.clone();
                    }
                }
            }
            Value::Null
        });
        let now = self.record(HAND).map(|value| value.payload.clone()).filter(marked).unwrap_or(Value::Null);
        json::object([("at", Value::Int(at as i64)), ("now", now), ("steps", Value::Array(steps.collect()))])
    }

    /// The multi-step rollback's hint (ADR-D01.15; draft): the current order and `target`, read together, when
    /// `session.rollback` reaches the state just after action `target` (0: the session's start) by undoing or redoing
    /// the move history; `None` when `target` is the head's own action or on neither of its stacks.
    pub fn rollback_hint(&self, target: u64) -> Option<ActionHint> {
        self.span(target).map(|_| ActionHint { order: self.order, target })
    }

    /// The outcome of the last multi-step rollback since the layer opened or restarted (ADR-D01.15; draft).
    pub fn rollback(&self) -> Option<&Rollback> {
        self.rollback.as_ref()
    }

    /// LI.30's lookup of a gesture's steps (ADR-D01.15; draft): the shell's receipts of `{gesture}#1/{k}`,
    /// `{gesture}#2/{k}` and on, in order, up to the first step with none. After a crash a retry finds the complete
    /// prefix that landed; a step whose transient receipt a restart lost answers `unknown_outcome`. Each receipt's
    /// command carries k, so after a reopen j landed steps of k tell a cut gesture from a whole one (R2-5).
    pub fn rollback_steps(&self, gesture: &str) -> Vec<Receipt> {
        let scope = Caller::Shell.scope();
        let Some(&of) = self.gestures.get(&(scope.clone(), gesture.to_owned())) else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        for step in 1..=of {
            let key = (scope.clone(), format!("{gesture}#{step}/{of}"));
            if !self.step_ids.contains(&key) {
                break;
            }
            match (self.receipts.get(&key), self.lost.get(&key)) {
                (Some(record), _) => steps.push(record.receipt.clone()),
                (None, Some(request)) => {
                    let (command, request) = (key.1, request.clone());
                    steps.push(Receipt { command, request, job: None, status: Status::UnknownOutcome });
                }
                (None, None) => break,
            }
        }
        steps
    }

    /// The direction and number of move-history steps that reach the state just after action `target` (0: the
    /// session's start): an undo of every action above `target` on the undo stack (all of them for 0), or a redo of
    /// the redo stack's actions down to and including `target`.
    fn span(&self, target: u64) -> Option<(Direction, u64)> {
        if target == 0 {
            return (!self.undo.is_empty()).then_some((Direction::Undo, self.undo.len() as u64));
        }
        if let Some(at) = self.undo.iter().position(|&order| order == target) {
            let steps = (self.undo.len() - 1 - at) as u64;
            return (steps > 0).then_some((Direction::Undo, steps));
        }
        let at = self.redo.iter().position(|&order| order == target)?;
        Some((Direction::Redo, (self.redo.len() - at) as u64))
    }

    /// Where the session stands (K2 P1, draft): the revision, the newest action's order and the histories' positions,
    /// read together, so that a host tells what a command changed by comparing two of them and never by the command's
    /// row.
    pub fn position(&self) -> Position {
        let of = |history| {
            let (undo, redo) = (self.stack(history, Direction::Undo), self.stack(history, Direction::Redo));
            HistoryPosition {
                undo: undo.len() as u64,
                redo: redo.len() as u64,
                undo_target: undo.last().copied(),
                redo_target: redo.last().copied(),
            }
        };
        Position {
            revision: self.revision.clone(),
            order: self.order,
            moves: of(History::Moves),
            layout: of(History::Layout),
            desk: of(History::Desk),
            moments: self.earned(),
        }
    }

    /// The live jobs in the order of their IDs (K2 P1, draft): those that wait, the preview and the program jobs the host
    /// took and has not reported, and the live playbacks. `job.stop` ends any of them. A view runner that a newer
    /// request fenced is settled already, so it is not live.
    pub fn live_jobs(&self) -> Vec<LiveJob> {
        let live = |id: u64, key: Key, row: &str, running: bool| {
            let request = self.receipts.get(&key).map(|record| record.request.clone()).unwrap_or_default();
            LiveJob { id, command: key.1, request, row: row.to_owned(), running, progress: None }
        };
        let waiting = self.jobs.iter().map(|job| {
            let row = match &job.kind {
                JobKind::Preview { .. } | JobKind::Word(_) | JobKind::Computing(_) => "operation.preview",
                JobKind::Program(program) => program.row.as_str(),
                JobKind::Compare { .. } => WORKSHEET_COMPARE_ROW,
                JobKind::Repair { .. } | JobKind::Listing(_) => REPAIR_LIST_ROW,
                JobKind::JumbleScramble { .. } | JobKind::Scrambling(_) => JUMBLE_SCRAMBLE_ROW,
                JobKind::Check(_) => CHECK_ROW,
                JobKind::Endgame(_) => endgame::CHECK,
                JobKind::Macros(check) => check.row(),
                JobKind::Document { row, .. } => row.as_str(),
            };
            let running = matches!(job.kind, JobKind::Computing(_) | JobKind::Listing(_) | JobKind::Scrambling(_))
                || matches!(&job.kind, JobKind::Check(check) if check.job.is_none())
                || matches!(&job.kind, JobKind::Endgame(check) if check.runs())
                || matches!(&job.kind, JobKind::Macros(check) if check.runs());
            let progress = match &job.kind {
                JobKind::Listing(list) => list.progress(),
                JobKind::Scrambling(scrambling) => scrambling.progress(),
                JobKind::Check(check) => Some((check.turned.load(Ordering::Relaxed), check.letters as u64)),
                JobKind::Computing(held) => Some((held.turned(), held.letters as u64)),
                _ => None,
            };
            LiveJob { progress, ..live(job.id, (job.scope.clone(), job.command.clone()), row, running) }
        });
        let running = self
            .running
            .iter()
            .map(|(&id, program)| live(id, (program.caller.scope(), program.command.clone()), &program.row, true));
        let plays = self.rec.plays.iter().map(|(&id, play)| live(id, play.key.clone(), RECORDING_PLAY_ROW, true));
        let mut jobs: Vec<LiveJob> = waiting.chain(running).chain(plays).collect();
        jobs.sort_by_key(|job| job.id);
        jobs
    }

    fn hint(&self, history: History, direction: Direction) -> Option<ActionHint> {
        self.stack(history, direction).last().map(|&target| ActionHint { order: self.order, target })
    }

    fn stack(&self, history: History, direction: Direction) -> &Vec<u64> {
        match (history, direction) {
            (History::Moves, Direction::Undo) => &self.undo,
            (History::Moves, Direction::Redo) => &self.redo,
            (History::Layout, Direction::Undo) => &self.layout_undo,
            (History::Layout, Direction::Redo) => &self.layout_redo,
            (History::Desk, Direction::Undo) => &self.desk_undo,
            (History::Desk, Direction::Redo) => &self.desk_redo,
        }
    }

    /// Whether ADR-D01.39's explore state is on (draft): the host signals it on every view frame.
    pub fn explore(&self) -> bool {
        self.explore.is_some()
    }

    /// The journal entry that the head is inside, with how many of its literal moves stay applied (ADR-D01.15; draft):
    /// the entry and the bound of the move that `session.undo.partial` names. `None` when the head is the start, a
    /// crossing, a pose move or an exit.
    pub fn head_entry(&self) -> Option<(u64, usize)> {
        self.inside(self.head)
    }

    /// The journal entry that node `node` leaves the head inside, with how many of its literal moves stay applied: a
    /// partial undo's own place, or a commit's whole recipe; `None` for the start, a crossing, a pose move and an exit.
    fn inside(&self, node: u64) -> Option<(u64, usize)> {
        let found = &self.nodes[&node];
        match (found.partial, &found.recipe) {
            (Some(place), _) => Some(place),
            (None, Some(recipe)) => Some((node, recipe.primitive_count())),
            (None, None) => None,
        }
    }

    /// The recipe that steps back inside `entry`, whose first `applied` literal moves are applied, to its first `keep`:
    /// the inverses of the moves from `keep` to `applied`, last first, in word steps of at most [`WORD_CHUNK`] letters.
    fn partial_recipe(&self, entry: u64, applied: usize, keep: usize) -> Result<Recipe, Error> {
        let detail = "the entry holds no retained recipe";
        let recipe = self.nodes[&entry].recipe.as_ref().ok_or_else(|| Error::new(code::UNDO_SUPERSEDED, detail))?;
        let letters = self.kernel.letters(recipe)?;
        if keep >= applied || applied > letters.len() {
            return Err(Error::new(code::UNDO_SUPERSEDED, "the move is not an applied move of the entry"));
        }
        let inverse: Vec<Value> = letters[keep..applied].iter().rev().map(|&m| Value::Int(-(m as i64))).collect();
        let word = |moves: &[Value]| {
            json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves.to_vec()))])
        };
        let steps: Vec<Value> = inverse.chunks(WORD_CHUNK).map(word).collect();
        Ok(self.kernel.recipe(&Value::Array(steps))?)
    }

    /// Whether a stored partial undo's `recipe` steps back inside the head's entry: the one word the live path builds
    /// for the moves it undoes.
    fn steps_back_inside(&self, recipe: &Recipe) -> bool {
        let Some((entry, applied)) = self.inside(self.head) else {
            return false;
        };
        let Some(keep) = applied.checked_sub(recipe.primitive_count()) else {
            return false;
        };
        self.partial_recipe(entry, applied, keep).is_ok_and(|expected| expected == *recipe)
    }

    /// Whether the explore state pauses `row`: every commit row but the undo and redo of the layout history and of the
    /// desk's, which commit no puzzle state (ADR-D01.39).
    fn paused(&self, row: &Row) -> bool {
        self.explore.is_some()
            && row.kind == Kind::Commit
            && !matches!(row.id.as_str(), LAYOUT_UNDO_ROW | LAYOUT_REDO_ROW | DESK_UNDO_ROW | DESK_REDO_ROW)
    }

    /// The shell's outcome lookup: [`CommandLayer::kernel_outcome`] for a shell command ID, or `None` when the shell's
    /// command-ID space never saw the ID in this layer's life.
    pub fn outcome(&self, command: &str, request: &str) -> Option<Receipt> {
        let scope = Caller::Shell.scope();
        let key = (scope.clone(), command.to_owned());
        let seen = self.receipts.contains_key(&key)
            || self.lost.contains_key(&key)
            || self.retained.iter().any(|((s, _), receipt)| *s == scope && receipt.command == command);
        seen.then(|| self.kernel_outcome(&Caller::Shell, command, request))
    }

    /// `kernel.outcome(command, request)` (KN5.23, LI.30): the stored answer for the caller's command ID, with no side
    /// effect and no lane. A refusal retained for this epoch answers its envelope's full digest (ruling 4); a
    /// recorded command with another request digest answers `refused(KN5:input.command_id_reused)` and leaves the
    /// record unchanged; a transient receipt a restart lost, and any command ID never recorded, answer
    /// `unknown_outcome` (CT-ONE-21, LI.30).
    pub fn kernel_outcome(&self, caller: &Caller, command: &str, request: &str) -> Receipt {
        let scope = caller.scope();
        if let Some(receipt) = self.retained.get(&(scope.clone(), request.to_owned())).filter(|r| r.command == command)
        {
            return receipt.clone();
        }
        let key = (scope, command.to_owned());
        let answer = |request: &str, status: Status| Receipt {
            command: command.to_owned(),
            request: request.to_owned(),
            job: None,
            status,
        };
        let reused = || {
            let error = Error::new(code::COMMAND_ID_REUSED, "this command ID was used for other content");
            answer(request, Status::Refused(error))
        };
        if let Some(record) = self.receipts.get(&key) {
            if record.request != request {
                return reused();
            }
            let mut receipt = record.receipt.clone();
            if let Some(status) = self.late_document(&key) {
                receipt.status = status;
            }
            return receipt;
        }
        if let Some(stored) = self.lost.get(&key) {
            return if stored == request { answer(stored, Status::UnknownOutcome) } else { reused() };
        }
        answer(request, Status::UnknownOutcome)
    }

    /// RM.26's report of a frame whose presentation the adapter confirmed: its stamp, the preview it shows and the chain
    /// that drew it (ONE.41, RPI.76). Reports are read in frame order. A report older than the newest one is refused and
    /// changes nothing, and the newest report repeated changes nothing. A newer report takes effect whatever `id` says:
    /// a frame that shows the pending preview through the built-in chain presents it, and the preview's presentation
    /// run starts at the first such frame on its device epoch, surface and surface generation; any other frame (one that
    /// shows no preview, another preview, or the preview drawn through a user stage) ends the presentation, and the
    /// pending preview is ready again. The answer is the pending preview `id` when the frame presents it, and
    /// `KN5:stale.no_fresh_preview` otherwise.
    pub fn present(&mut self, id: u64, frame: &PresentedFrame) -> Result<&PreviewHead, Error> {
        if self.frame.as_ref() != Some(frame) {
            if self.frame.as_ref().is_some_and(|newest| frame.stamp.order() <= newest.stamp.order()) {
                return Err(Error::new(
                    code::NO_FRESH_PREVIEW,
                    "the frame is not newer than the newest frame reported",
                ));
            }
            self.frame = Some(frame.clone());
            self.observe(frame);
        }
        let shown = |p: &PreviewHead| frame.presents(&ShownPreview::of(p));
        if self.slot.as_ref().is_some_and(|p| p.id == id && p.state == PreviewState::Presented && shown(p)) {
            return Ok(self.slot.as_deref().expect("the slot holds the presented preview"));
        }
        let detail = match (&frame.preview, frame.chain) {
            (_, FrameChain::UserStage) => "the frame drew a preview through a user stage (RPI.76)".to_owned(),
            (None, FrameChain::BuiltIn) => "the frame shows no preview".to_owned(),
            (Some(_), FrameChain::BuiltIn) if self.slot.as_deref().is_some_and(shown) => {
                format!("preview {id} is not the pending preview")
            }
            (Some(_), FrameChain::BuiltIn) => "the frame shows another preview than the pending one".to_owned(),
        };
        Err(Error::new(code::NO_FRESH_PREVIEW, detail))
    }

    /// RM.26's report that the adapter cannot confirm presentation (`read_presented` answers `unavailable(Error)`, for
    /// example after a device loss): the host clears the presented-preview latch and never guesses the newest preview
    /// it received. A presented pending preview is ready again, its presentation run ends and the generation advances
    /// (LI.21), so `operation.execute` answers `KN5:stale.no_fresh_preview` until a newer frame presents the preview
    /// again. The newest frame reported stays the newest, so neither a delayed older report nor the newest one repeated
    /// restores the presentation. The adapter's error is the host's to show; the layer keeps nothing of it.
    pub fn presentation_unavailable(&mut self) {
        self.run = None;
        if let Some(p) = self.slot.as_deref_mut().filter(|p| p.state == PreviewState::Presented) {
            p.state = PreviewState::Ready;
            self.generation += 1;
        }
    }

    /// Applies a newer frame report to the pending preview and its presentation run.
    fn observe(&mut self, frame: &PresentedFrame) {
        let Some(p) = self.slot.as_deref_mut() else {
            self.run = None;
            return;
        };
        if frame.presents(&ShownPreview::of(p)) {
            self.last_seen = Some(p.id);
            if p.state == PreviewState::Ready {
                p.state = PreviewState::Presented;
                self.generation += 1;
            }
            let continued =
                self.run.as_ref().is_some_and(|(run, first, _)| *run == p.id && first.same_surface(&frame.stamp));
            if !continued {
                self.run = Some((p.id, frame.stamp.clone(), self.clock.now()));
            }
        } else {
            if p.state == PreviewState::Presented {
                p.state = PreviewState::Ready;
                self.generation += 1;
            }
            self.run = None;
        }
    }

    /// The newest frame the adapter reported (RM.26).
    pub fn frame(&self) -> Option<&PresentedFrame> {
        self.frame.as_ref()
    }

    /// Whether the frame `stamp` belongs to the presentation run of the pending preview `id`: on the run's device epoch,
    /// surface and surface generation, no older than the frame that started the run and no newer than the newest frame
    /// reported (ONE.41).
    fn in_run(&self, id: u64, stamp: &FrameStamp) -> bool {
        let (Some((run, first, _)), Some(newest)) = (&self.run, &self.frame) else {
            return false;
        };
        *run == id
            && first.same_surface(stamp)
            && newest.stamp.same_surface(stamp)
            && first.sequence <= stamp.sequence
            && stamp.sequence <= newest.stamp.sequence
    }

    /// Gives the layer the clock it measures ADR-D01.9's settle interval with; until then it is the process's
    /// [`MonotonicClock`]. A presentation already running waits the whole interval again on the new clock.
    pub fn set_clock(&mut self, clock: Box<dyn Clock>) {
        self.clock = Arc::from(clock);
        if let Some((_, _, since)) = &mut self.run {
            *since = self.clock.now();
        }
        self.generation += 1;
    }

    /// Sets ADR-D01.9's settle interval, which the host reads from the tuned token data; until then it is
    /// [`SETTLE_DRAFT`]. A zero interval waits for nothing beyond the presentation.
    pub fn set_settle(&mut self, interval: Duration) {
        self.settle_interval = interval;
        self.generation += 1;
    }

    /// ADR-D01.9's settle interval in force.
    pub fn settle_interval(&self) -> Duration {
        self.settle_interval
    }

    /// How long a press of the commit key on the pending preview is still ignored (ADR-D01.9): `None` when there is no
    /// pending preview or it does not wait (it replaced nothing the solver was shown and a run did not prepare it); the
    /// whole interval while no frame shows it; zero once it has settled. Availability does not change when it reaches
    /// zero, so a host that greys the key reads this.
    pub fn settle_remaining(&self) -> Option<Duration> {
        let p = self.slot.as_ref().filter(|p| Self::settles(p))?;
        Some(match &self.run {
            Some((run, _, since)) if *run == p.id => {
                self.settle_interval.saturating_sub(self.clock.now().saturating_sub(*since))
            }
            _ => self.settle_interval,
        })
    }

    /// Gives the layer the host's provenance reader (PS1.16, KN5.26). Without one, `workspace.set` and a draft that
    /// names a record are refused.
    pub fn set_provenance(&mut self, reader: Box<dyn Provenance>) {
        self.provenance = Some(reader);
        self.generation += 1;
    }

    /// Gives the layer the host's view model (EV3.2, RPI.83; [`crate::view`]). Without one, `view.open` and
    /// `view.close` are refused with `KN5:input.row_not_built`.
    pub fn set_views(&mut self, views: Box<dyn Views>) {
        self.views = Some(views);
        self.generation += 1;
    }

    /// Pins the twist menu that `twist.apply` resolves its exact requests against and that `jumble.on` enters under
    /// (KN3.8; draft), with the exact model `context` it is read in, which must be the session's model
    /// (`KN1:input.identity_mismatch`). A pin replaces the one before; with Jumble on, only by a menu with the
    /// identity block the session entered under (`KN1:input.identity_mismatch` otherwise). Without a pin, `twist.apply`
    /// and `jumble.on` are refused with `KN5:input.row_not_built`. The pin is a host setting: the journal does not keep
    /// it, and a reopened layer needs it again ([`CommandLayer::open_with_menu`]).
    pub fn pin_menu(&mut self, context: Arc<Context>, menu: Menu) -> Result<(), Error> {
        if context.model.model_id != self.revision.identity {
            return Err(Error::new(
                c600_kernel::codes::IDENTITY_MISMATCH,
                "the twist menu's model is not the session's model",
            ));
        }
        let menu = Arc::new(menu);
        if self.jumbled.as_ref().is_some_and(|jumbled| context.identity(Some(&menu)) != *jumbled.derived.identity()) {
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "Jumble is on under another twist menu"));
        }
        self.twists = Some(Twists { context, menu });
        self.end_outdated();
        self.filter_context_changed();
        Ok(())
    }

    /// The pinned menu's engine, for a document service that checks logs with steps with Jumble on, or `None` while no menu
    /// is pinned.
    pub fn jumble_engine(&self) -> Option<crate::JumbleEngine> {
        self.twists.clone().map(crate::JumbleEngine)
    }

    /// The workspace records by name, each with its version and value (KN5's stage 3).
    pub fn records(&self) -> &BTreeMap<String, WorkspaceRecord> {
        &self.records
    }

    /// The part blocks the session keeps, each block's text by the SHA-256 hex of its bytes (BND.24, BND.85,
    /// CT-BND-27; draft): what the host's reader held for the blocks of the records written, kept with those writes.
    pub fn blocks(&self) -> &BTreeMap<String, String> {
        &self.blocks
    }

    /// The value record `name` holds, if any.
    pub fn record(&self, name: &str) -> Option<&RecordValue> {
        self.records.get(name).and_then(|record| record.value.as_deref())
    }

    /// Holds or releases the commit lane, as an unsettled commit of another invocation would. A test hook: it exists
    /// only in builds with debug assertions or the `test-hooks` feature (draft; L15).
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn hold_commit_lane(&mut self, held: bool) {
        if self.commit_held != held {
            self.commit_held = held;
            self.generation += 1;
        }
    }

    /// Replaces the head state without any revision change, as a corrupted head would (fault rehearsal for step 7). A
    /// test hook, in the same builds as [`CommandLayer::hold_commit_lane`].
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn fault_replace_head(&mut self, state: Snapshot) {
        self.current = state;
    }

    /// Ends the epoch and starts a fresh random one with a new per-launch secret (CT-ONE-21, L10). Previews, jobs,
    /// handles, the value store's values ([`CommandLayer::values`]), the copied texts ([`CommandLayer::copied_text`])
    /// and the frame reports end; durable receipts stay, and so do those of the document jobs it ends, whose files outlive
    /// an epoch, and of the one that an earlier end left at work ([`CommandLayer::end_document_jobs`]);
    /// other receipts become `unknown_outcome`, and the refusals retained for the epoch are dropped; no token of the old epoch is valid. A transaction whose fate was unknown is adopted if the
    /// store answers that it holds it durably and dropped if the store answers that it does not; either answer ends its
    /// recovery. While the store cannot tell, the transaction stays unknown and the layer stays in read-only recovery,
    /// so no later action takes its place in the order; a later restart settles it. An action whose write a panic
    /// interrupted is settled the same way.
    pub fn restart(&mut self, secret: Secret) {
        self.opening_undo = None;
        self.secret = secret;
        self.used.clear();
        self.retained.clear();
        self.end_slot(PreviewState::Discarded);
        self.ends = Ends::default();
        self.frame = None;
        self.run = None;
        self.last_seen = None;
        self.rollback = None;
        let documents = self.jobs.iter().filter(|job| matches!(job.kind, JobKind::Document { .. }));
        let documents = documents.map(|job| (job.scope.clone(), job.command.clone()));
        let documents: Vec<Key> = documents.chain(self.awaited_document().cloned()).collect();
        self.end_document_jobs();
        for (_, digest) in self.docs.macro_checks.drain(..) {
            self.docs.results.remove(&digest);
        }
        self.jobs.clear();
        self.running.clear();
        self.fenced.clear();
        self.comparison = None;
        self.endgame = None;
        self.macro_checks.clear();
        self.repairs.clear();
        self.staged_jumble = None;
        self.jumble_scramble_results.clear();
        self.retire_filter_transients();
        self.commit_held = false;
        self.explore = None;
        self.desk.restart();
        if let Some(adoption) = self.limbo.take() {
            match self.store.durable(&adoption.transaction.event) {
                Some(true) => {
                    self.recovery = None;
                    self.adopt(adoption);
                    self.write_note();
                }
                Some(false) => self.recovery = None,
                None => self.limbo = Some(adoption),
            }
        }
        for (key, record) in std::mem::take(&mut self.receipts) {
            if record.durable || documents.contains(&key) {
                self.receipts.insert(key, record);
            } else {
                self.lost.insert(key, record.request);
            }
        }
        self.next_epoch();
        self.interrupt_timer();
        self.end_plays();
        self.generation += 1;
    }

    /// Whether `row` can be invoked now, computed from the table and the layer's state with no language code running:
    /// the row's argument-independent gates (KN5.6, KN5.25). A row an entry runs answers from its stored metadata, as
    /// LI.20 orders it (KN5.7; CT-KN5-08): see [`CommandLayer::declare_overlay`]. `Ok` does not promise acceptance:
    /// arguments and the token are checked at invocation.
    pub fn availability(&self, row: &str) -> Result<(), Error> {
        self.gates(self.known(row)?)
    }

    /// Whether `row` can be invoked now with `args` (draft; LI.18's argument-aware hint without its revision, for one
    /// binding that LI.19 keys by the arguments' digest): [`CommandLayer::availability`]'s answer, then the argument
    /// checks an invocation makes before admission. The arguments are an object, a confirmable row's `confirm` is a
    /// boolean, the names fit the row's arguments, and each argument of a type whose form the layer knows has that
    /// form and, for a `RevisionRef`, names the current revision; `object.copy`'s reference has its form
    /// ([`CanonicalObjectRef::from_json`]); a menu twist's item is one that turns in the mode in force
    /// ([`CommandLayer::menu_item`]); a `FilterRef` resolves, and a row that takes the gate
    /// `fresh_filter_preview` names a fresh filter preview; a preview's draft is one of the mode in force
    /// ([`CommandLayer::draft_mode`]). Like every hint it grants nothing: an invocation checks its actual arguments and
    /// the current inputs again.
    pub fn availability_for(&self, row: &str, args: &Value) -> Result<(), Error> {
        let found = self.known(row)?;
        self.binding(found, args)?;
        if found.id == ROLLBACK_ROW && ["gesture", "step", "of"].iter().any(|name| args.get(name).is_some()) {
            return Err(Error::new(code::ARGUMENT_FORM, "only the layer names a rollback's gesture and steps"));
        }
        Ok(())
    }

    /// KN5.6's availability table for the shell's `bindings` (draft; L13 (d) of the KN5 attack leads): a static
    /// binding answers as [`CommandLayer::availability_for`] does for its arguments, a computed one as
    /// [`CommandLayer::availability`] does, and an unknown row with `KN5:input.unknown_row`. The answers, the revision,
    /// the generation (KN5.25) and the context digest are read at one moment, as LI.19 stamps them. Bindings with the
    /// same key share one entry. No language code runs, no program starts and no lane is reserved, and the table grants
    /// nothing: an invocation checks its actual arguments and the current inputs again.
    pub fn availability_table<'a>(&self, bindings: impl IntoIterator<Item = (&'a str, &'a Binding)>) -> Availability {
        let rows = bindings
            .into_iter()
            .map(|(row, binding)| {
                let answer = match binding {
                    Binding::Static(args) => self.availability_for(row, args),
                    Binding::Computed => self.availability(row),
                };
                (Availability::key(row, binding), answer.map_err(|error| error.code))
            })
            .collect();
        // The shell's grants follow from the caller and the session's profile, so their names stand for the context. A
        // new input of the grants joins this digest.
        let profile = Value::String(self.profile.name().to_owned());
        let context = json::object([("caller", Value::String("shell".to_owned())), ("profile", profile)]);
        Availability { revision: self.revision.clone(), generation: self.generation, context: digest(&context), rows }
    }

    fn known(&self, id: &str) -> Result<&Row, Error> {
        self.table.row(id).ok_or_else(|| Error::new(code::UNKNOWN_ROW, format!("no row `{id}`")))
    }

    fn binding(&self, row: &Row, args: &Value) -> Result<(), Error> {
        self.gates(row)?;
        let named = argument_names(row, args)?;
        if row.id == SET_SAVE_ROW && row.overlay.is_none() {
            return self.pressed_set(named).map(|_| ());
        }
        forms::check(row, named, &self.revision)?;
        if solving::row(&row.id) {
            self.solving_writes(&row.id, args)?;
        }
        self.check_role(&row.id, args)?;
        self.check_setup(&row.id, args)?;
        self.check_solve_record(&row.id, args)?;
        self.check_lock(&row.id, args)?;
        self.check_goal(&row.id, args)?;
        self.check_stretch(&row.id, args)?;
        self.check_plan(&row.id, args)?;
        self.check_next(&row.id, args)?;
        self.check_frame(&row.id, args)?;
        self.check_block_reference(&row.id, args)?;
        if row.id == MACRO_SELECT_ROW {
            self.macro_pin(&named["macro"])?;
        }
        if row.id == MACRO_METADATA_ROW {
            self.noted(args)?;
        }
        if sockets::row(&row.id) {
            self.socketed(args)?;
        }
        if compose::row(&row.id) {
            self.composition(args)?;
        }
        if variants::row(&row.id) {
            self.variant(args)?;
        }
        self.check_endgame(&row.id, args)?;
        self.check_compare(&row.id, args)?;
        if reference::row(&row.id) {
            self.referred(args)?;
        }
        if row.id == crate::documents::CERTIFICATE_ROW {
            self.certified(args)?;
        }
        if row.id == OBJECT_COPY_ROW {
            names::copy_arguments(named)?;
        }
        if let Some(draft) = named.get("draft").filter(|_| row.id == "operation.preview") {
            self.draft_mode(draft)?;
        }
        self.check_filter_refs(row, named)?;
        if row.id == JUMBLE_TWIST_ROW {
            self.menu_item(args)?;
        }
        self.fresh_filter_gate(row, args)?;
        self.admit_filter_row(row, named).map(|_| ())
    }

    /// The availability of a row that an entry runs: a data-only conjunction over its stored metadata (KN5.7, LI.20),
    /// whose first failure is reported in this order:
    /// 1. the static check's first failed diagnostic;
    /// 2. a required row the runtime may not invoke (a commit or app row, one that takes a token, or one that
    ///    [`CommandLayer::invoke`] grants no program, a served workspace or file row among them),
    ///    `LG3:capability.not_granted`;
    /// 3. the row's own gates: read-only recovery for a row that changes the session, then a full program lane;
    /// 4. the first failing required row in sorted row ID order, ties in stored order. A row that is not a kernel row
    ///    (absent, or language-defined) is `KN5:input.overlay_dependency_missing`; a static binding answers as
    ///    [`CommandLayer::availability_for`] does for its arguments, and a computed one as
    ///    [`CommandLayer::availability`] does; `operation.preview` then needs Jumble off, since a run previews no menu
    ///    word (LG2.8).
    ///
    /// Optional rows take no part. No language code runs, no program starts and no lane is reserved. A stored row that
    /// an entry serves has no metadata, so it answers by its own gates.
    fn entry_availability(&self, row: &Row) -> Result<(), Error> {
        let none = Metadata::default();
        let metadata = self.table.metadata(&row.id).unwrap_or(&none);
        if let Some(diagnostic) = &metadata.diagnostic {
            return Err(diagnostic.clone());
        }
        let mut required: Vec<_> = metadata.requires.iter().filter(|dependency| !dependency.optional).collect();
        required.sort_by(|a, b| a.row.cmp(&b.row));
        let kernel_row = |id: &str| self.table.row(id).filter(|_| !self.table.language_defined(id));
        let ungranted = |row: &Row| !Self::runtime_may(row) || !self.profile_grants(row) || row.takes_token();
        if let Some(denied) =
            required.iter().find_map(|dependency| kernel_row(&dependency.row).filter(|r| ungranted(r)))
        {
            return Err(Error::new(code::NOT_GRANTED, format!("the runtime may not invoke `{}`", denied.id)));
        }
        if self.recovery.is_some() && Self::mutates(row) {
            return Err(Error::new(code::READ_ONLY_RECOVERY, "the session is in read-only recovery"));
        }
        if row.lane == Lane::Program {
            self.program_free()?;
        }
        for dependency in required {
            let Some(kernel) = kernel_row(&dependency.row) else {
                let detail = format!("`{}` requires `{}`, which is not a kernel row", row.id, dependency.row);
                return Err(Error::new(code::OVERLAY_DEPENDENCY_MISSING, detail));
            };
            match &dependency.binding {
                Binding::Static(args) => self.binding(kernel, args)?,
                Binding::Computed => self.gates(kernel)?,
            }
            if kernel.lane == Lane::Exclusive {
                self.exclusive_free_for_runs()?;
            }
            // A run previews a retained word only.
            if kernel.id == "operation.preview" {
                self.retained_mode()?;
            }
        }
        Ok(())
    }

    /// `row`'s argument-independent gates.
    fn gates(&self, row: &Row) -> Result<(), Error> {
        if row.overlay.is_some() {
            return self.entry_availability(row);
        }
        if self.recovery.is_some() && Self::mutates(row) {
            return Err(Error::new(code::READ_ONLY_RECOVERY, "the session is in read-only recovery"));
        }
        if self.paused(row) {
            return Err(Error::new(code::COMMITS_PAUSED, "the explore state pauses commits (ADR-D01.39)"));
        }
        self.native_gates(row)?.ok_or_else(|| not_built(&row.id))
    }

    /// None means no native handler. A handler awaiting a host service
    /// still owns its row, even when its gate returns ROW_NOT_BUILT.
    fn native_gates(&self, row: &Row) -> Result<Option<()>, Error> {
        match row.id.as_str() {
            "session.new" | "session.reset" | "session.practice" | "session.resume" => self.lifecycle_gate(row),
            "app.exit" if self.journal_only_exit(row) => self.lifecycle_gate(row),
            // Each mode has its drafts, so the mode is the draft's to meet ([`CommandLayer::draft_mode`]).
            "operation.preview" => self.exclusive_free(),
            CHECK_ROW => self.check_gate(),
            "operation.execute" => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                self.retained_mode()?;
                self.none_computing()?;
                let Some(p) = self.preview().filter(|p| p.state == PreviewState::Presented) else {
                    return Err(Error::new(code::NO_FRESH_PREVIEW, "no presented preview"));
                };
                if p.deps != self.deps(&self.draft_now(p)) {
                    return Err(Error::new(code::REVISION_CHANGED, "the preview is stale"));
                }
                // The build asked the locks and the policy in force: a change of either advances the protection
                // revision, and the preview's dependencies are current.
                p.judged.free()
            }
            // A preview that is still building waits as a job on the exclusive lane, and `cancel` takes it from there.
            "operation.preview.cancel" => {
                if self.slot.is_some() || self.jobs.iter().any(Job::previews) {
                    Ok(())
                } else {
                    Err(Error::new(code::NO_FRESH_PREVIEW, "no pending preview"))
                }
            }
            "session.undo" | "session.redo" => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                let direction = if row.id == "session.undo" { Direction::Undo } else { Direction::Redo };
                match self.undo_hint(direction) {
                    Some(_) => Ok(()),
                    None if direction == Direction::Undo => Err(self.nothing_to_undo()),
                    None => Err(Error::new(code::UNDO_SUPERSEDED, "no eligible target")),
                }
            }
            LAYOUT_UNDO_ROW | LAYOUT_REDO_ROW => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                let direction = if row.id == LAYOUT_UNDO_ROW { Direction::Undo } else { Direction::Redo };
                match self.layout_hint(direction) {
                    Some(_) => self.overlay_steps(direction),
                    None => Err(Error::new(code::UNDO_SUPERSEDED, "no eligible target")),
                }
            }
            DESK_UNDO_ROW | DESK_REDO_ROW => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                let direction = if row.id == DESK_UNDO_ROW { Direction::Undo } else { Direction::Redo };
                match self.desk_hint(direction) {
                    Some(_) => Ok(()),
                    None if direction == Direction::Undo => Err(self.nothing_to_undo()),
                    None => Err(Error::new(code::UNDO_SUPERSEDED, "no eligible target")),
                }
            }
            EXPLORE_ROW | FIND_ROW | history::ROW => Ok(()),
            // The shell carries them out ([`crate::shell::Shell::send`]), and here they are refused as rows that are not built.
            crate::shell::DESTINATION_ROW | crate::shell::PHASE_ROW => Ok(()),
            OBJECT_COPY_ROW => self.object_copy_gates(),
            ONE_KEY_ROW => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                self.retained_mode()
            }
            PARTIAL_UNDO_ROW => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                self.retained_mode()?;
                match self.head_entry() {
                    Some((entry, applied)) if applied > 0 => self.may_undo_part(entry),
                    _ => Err(self.nothing_to_undo()),
                }
            }
            ROLLBACK_ROW => {
                if self.commit_held {
                    return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
                }
                match self.undo.is_empty() && self.redo.is_empty() {
                    true => Err(self.nothing_to_undo()),
                    false => Ok(()),
                }
            }
            TWIST_ROW => match (&self.twists, self.commit_held) {
                (None, _) => {
                    Err(Error::new(code::ROW_NOT_BUILT, format!("`{TWIST_ROW}` needs the host's pinned twist menu")))
                }
                (Some(_), true) => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
                (Some(_), false) => self.retained_mode(),
            },
            JUMBLE_ON_ROW => match (&self.twists, self.commit_held, &self.jumbled) {
                (None, _, _) => Err(Error::new(
                    code::ROW_NOT_BUILT,
                    format!("`{JUMBLE_ON_ROW}` needs the host's pinned twist menu"),
                )),
                (Some(_), true, _) => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
                (Some(_), false, Some(_)) => {
                    Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "Jumble is on already"))
                }
                (Some(_), false, None) => Ok(()),
            },
            JUMBLE_OFF_ROW => match (&self.twists, self.commit_held, &self.jumbled) {
                (None, _, _) => Err(Error::new(
                    code::ROW_NOT_BUILT,
                    format!("`{JUMBLE_OFF_ROW}` needs the host's pinned twist menu"),
                )),
                (Some(_), true, _) => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
                (Some(_), false, None) => Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "Jumble is off already")),
                (Some(_), false, Some(_)) => Ok(()),
            },
            JUMBLE_TWIST_ROW => match (&self.twists, self.commit_held) {
                (None, _) => Err(Error::new(
                    code::ROW_NOT_BUILT,
                    format!("`{JUMBLE_TWIST_ROW}` needs the host's pinned twist menu"),
                )),
                (Some(_), true) => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
                (Some(_), false) => Ok(()),
            },
            // A word commits with Jumble on only (ADR-D01.12, revision 6).
            JUMBLE_WORD_ROW => match (&self.twists, self.commit_held, &self.jumbled) {
                (None, _, _) => Err(Error::new(
                    code::ROW_NOT_BUILT,
                    format!("`{JUMBLE_WORD_ROW}` needs the host's pinned twist menu"),
                )),
                (Some(_), true, _) => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
                (Some(_), false, None) => {
                    Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "a menu word commits with Jumble on"))
                }
                (Some(_), false, Some(_)) => self.word_gate(),
            },
            REPAIR_LIST_ROW => {
                self.jumble_mode(REPAIR_LIST_ROW)?;
                self.exclusive_free()
            }
            JUMBLE_SCRAMBLE_ROW => self.jumble_scramble_gate(),
            SAVE_ROW | RESTORE_ROW if self.commit_held => {
                Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"))
            }
            SAVE_ROW | RESTORE_ROW | "protection.orbit.set" | POLICY_ROW | GRIP_REBIND_ROW => Ok(()),
            MACRO_SAVE_ROW | MACRO_SELECT_ROW | MACRO_METADATA_ROW | COMPLETION_ROW | SOLVE_NOTE_ROW => Ok(()),
            id if goals::row(id) => self.goal_gate(id),
            id if branches::row(id) => self.branch_gate(id),
            id if locks::row(id) => self.lock_gate(id),
            SET_SAVE_ROW if row.overlay.is_none() => Ok(()),
            id if plan::row(id) => self.plan_gate(id),
            id if sockets::row(id) => self.socket_gate(id),
            id if compose::row(id) => self.compose_gate(),
            id if variants::row(id) => self.variant_gate(),
            id if endgame::row(id) => self.endgame_gate(),
            id if compare::row(id) => self.compare_gate(),
            id if reference::row(id) => self.reference_gate(),
            START | STOP | REPORT => Ok(()),
            id if solving::row(id) => self.solving_gate(id),
            id if roles::row(id) => self.roles_gate(id),
            id if next::row(id) => self.next_gate(),
            id if frame::row(id) => self.frame_gate(),
            id if block_reference::row(id) => self.block_reference_gate(),
            id if setups::row(id) => self.setups_gate(id),
            JOB_STOP_ROW => self.job_stop_gate(),
            RECORDING_START_ROW | RECORDING_STOP_ROW | STRETCH_ROW => Ok(()),
            RECORDING_PLAY_ROW | RECORDING_CONVERT_ROW => self.recording_gates(row),
            RECORD_ROW => match self.provenance {
                Some(_) => Ok(()),
                None => {
                    Err(Error::new(code::ROW_NOT_BUILT, format!("`{RECORD_ROW}` needs the host's provenance reader")))
                }
            },
            WORKSHEET_SAVE_ROW | WORKSHEET_LOAD_ROW | WORKSHEET_COMPARE_ROW => match self.provenance {
                Some(_) => self.retained_mode(),
                None => {
                    Err(Error::new(code::ROW_NOT_BUILT, format!("`{}` needs the host's provenance reader", row.id)))
                }
            },
            VIEW_OPEN_ROW | VIEW_CLOSE_ROW => match self.views {
                Some(_) => Ok(()),
                None => Err(Error::new(code::ROW_NOT_BUILT, format!("`{}` needs the host's view model", row.id))),
            },
            _ if crate::documents::document_row(&row.id) => self.document_gates(row),
            _ if customisation::native(row) => match self.desk.is_staged(&row.id) {
                true => Ok(()),
                false => Err(customisation::not_staged(&row.id)),
            },
            _ => return Ok(None),
        }
        .map(Some)
    }

    /// Whether read-only recovery refuses `row`. The rows of the open documents change nothing of the session, and what
    /// only a document holds must still be saved or discarded there (K2 P3); an import, an exit and a change of the box write
    /// the session, and a backup vouches for it. A stop ends a job and writes nothing, but for a playback's, which
    /// [`CommandLayer::job_stop`] refuses itself.
    fn mutates(row: &Row) -> bool {
        use crate::documents::{document_row, BACKUP_ROW, EXIT_ROW, LOG_IMPORT_ROW, MACRO_IMPORT_ROW};
        if document_row(&row.id) {
            return matches!(row.id.as_str(), LOG_IMPORT_ROW | MACRO_IMPORT_ROW | EXIT_ROW | BACKUP_ROW | BOX_ROW);
        }
        row.id == "operation.preview" || !(matches!(row.kind, Kind::Query | Kind::View) || row.id == JOB_STOP_ROW)
    }

    /// Whether the exclusive lane takes a job of the solver's. A preview or a repair list that a worker computes holds it
    /// against runs alone: the solver's next one takes its place, and their other jobs run beside it ([`computing`],
    /// [`listing`]). So does a [`check`].
    fn exclusive_free(&self) -> Result<(), Error> {
        let elsewhere = |job: &Job| {
            let kind = &job.kind;
            matches!(kind, JobKind::Computing(_) | JobKind::Listing(_) | JobKind::Check(_))
                || matches!(kind, JobKind::Endgame(_) | JobKind::Macros(_))
        };
        let holds = |job: &Job| job.lane == Lane::Exclusive && !elsewhere(job);
        match self.jobs.iter().any(holds) {
            true => Err(Error::new(code::LANE_FULL, "the exclusive lane holds a job")),
            false => Ok(()),
        }
    }

    fn exclusive_free_for_runs(&self) -> Result<(), Error> {
        self.exclusive_free()?;
        let computed = self.jobs.iter().find_map(|job| match job.kind {
            JobKind::Computing(_) => Some("the exclusive lane holds a preview that is still computed"),
            JobKind::Listing(_) => Some("the exclusive lane holds a repair list that is still computed"),
            JobKind::Check(_) | JobKind::Endgame(_) | JobKind::Macros(_) => {
                Some("the exclusive lane holds a check that is still computed")
            }
            _ => None,
        });
        match computed {
            Some(detail) => Err(Error::new(code::LANE_FULL, detail)),
            None => Ok(()),
        }
    }

    fn exclusive_free_for(&self, caller: &Caller) -> Result<(), Error> {
        match caller {
            Caller::Shell => self.exclusive_free(),
            Caller::Runtime { .. } => self.exclusive_free_for_runs(),
        }
    }

    fn program_free(&self) -> Result<(), Error> {
        let queued = self.jobs.iter().filter(|job| job.lane == Lane::Program).count();
        // A running view overlay holds the view lane, not the program lane (KN7.2, LI.22).
        let running = self
            .running
            .values()
            .filter(|program| self.table.row(&program.row).is_some_and(|row| row.lane == Lane::Program))
            .count();
        // A live playback holds the program lane too (H-08: `recording.play` is a program-lane job row).
        if queued + running + self.rec.plays.len() >= self.program_capacity {
            let standing = self
                .stood
                .iter()
                .filter_map(|id| self.running.get(id))
                .find(|program| self.table.row(&program.row).is_some_and(|row| row.lane == Lane::Program));
            let detail = match standing {
                Some(program) => format!(
                    "the program lane is full: `{}` is standing at its limit; give it another share or stop it first",
                    program.row
                ),
                None => "the program lane is full".to_owned(),
            };
            return Err(Error::new(code::LANE_FULL, detail));
        }
        Ok(())
    }

    /// The request digest: the envelope without the token's authenticator (LI.5) and the caller the host stamped
    /// (ruling 4).
    fn request(&self, caller: &Caller, invocation: &Invocation, inputs: &[Vec<u8>]) -> String {
        let mut request = json::object([
            ("session", Value::String(self.revision.session.clone())),
            ("epoch", Value::Int(invocation.epoch as i64)),
            ("caller", caller.to_json()),
            ("command", Value::String(invocation.command.clone())),
            ("row", Value::String(invocation.row.clone())),
            ("args", invocation.args.clone()),
            ("token", invocation.token.as_ref().map_or(Value::Null, |t| t.binding.to_json())),
        ]);
        // The digest of each argument block, only when there are any: an invocation without blocks keeps the request
        // digest it had before blocks existed, in stored receipts and journals too.
        if let (false, Value::Object(fields)) = (inputs.is_empty(), &mut request) {
            let blocks = inputs.iter().map(|block| Value::String(c600_digest::sha256_hex(block))).collect();
            fields.insert("inputs".to_owned(), Value::Array(blocks));
        }
        // The declared budget, only when there is one: an invocation without one keeps the digest it had before
        // budgets were declared.
        if let (Some(budget), Value::Object(fields)) = (&invocation.budget, &mut request) {
            fields.insert("budget".to_owned(), budget.to_json());
        }
        digest(&request)
    }

    /// The envelope's full digest: the request digest and the token's authenticator (ruling 4).
    fn envelope(invocation: &Invocation, request: &str) -> String {
        let authenticator = invocation.token.as_ref().map_or(Value::Null, |t| Value::String(t.authenticator()));
        digest(&json::object([("request", Value::String(request.to_owned())), ("authenticator", authenticator)]))
    }

    /// Whether the runtime may invoke a row: never a commit or app row (KN5.15), not `protection.orbit.set`, whose
    /// release confirmation is the solver's, not `protection.policy.set`, since the protection a commit is judged under
    /// is the solver's too, not `workspace.set`, which M6 does not grant a program (draft), and not `worksheet.save` or
    /// `worksheet.load`, since a work sheet changes only in a command the solver invokes (LB7.2), and not
    /// `worksheet.compare`, the solver's comparison before a reuse (U6-040; draft), whose job would hold the exclusive
    /// lane the solver's previews take, and not a `recording.*` row: capture and playback are the solver's (EV4.22: RPI.14
    /// stays true, playback is solver-invoked), and not a row that changes the customisations, which the solver confirms
    /// ([`crate::customisation`]). Of the rows an entry
    /// runs, an overlay row or a served row, only a query or view row: a run alone causes no durable action, so it
    /// reaches no workspace row, whose completion is a durable write outside the undo order, and no file row (findings
    /// B3 and B4 of the KN5 boundary attack). A run that a solver command started reaches none either: a program
    /// prepares previews and views, and the solver saves (ONE.52; the owner's reading of 18 November 2026). The records
    /// a workspace row's job returns are written in that row's completion, which only the solver invokes.
    fn runtime_may(row: &Row) -> bool {
        !matches!(row.kind, Kind::Commit | Kind::App)
            && row.id != "protection.orbit.set"
            && row.id != POLICY_ROW
            && row.id != RECORD_ROW
            && row.id != SET_SAVE_ROW
            && !solving::row(&row.id)
            && !roles::row(&row.id)
            && !setups::row(&row.id)
            && row.id != GRIP_REBIND_ROW
            && row.id != MACRO_SAVE_ROW
            && row.id != MACRO_SELECT_ROW
            && row.id != MACRO_METADATA_ROW
            && row.id != CHECK_ROW
            && !solve_record::row(&row.id)
            && !seated(&row.id)
            && !matches!(&*row.id, START | STOP | REPORT)
            && row.id != WORKSHEET_SAVE_ROW
            && row.id != WORKSHEET_LOAD_ROW
            && row.id != WORKSHEET_COMPARE_ROW
            && !crate::recording::recording_row(&row.id)
            && !crate::documents::document_row(&row.id)
            && !customisation::native(row)
            && (row.overlay.is_none() || matches!(row.kind, Kind::Query | Kind::View) || claims(&row.id))
    }

    /// Whether the envelope authenticates: its row exists, its caller may invoke the row and hold what it holds, and
    /// its token, where the row takes one, verifies under this launch's secret (ruling 4).
    fn authentic(&self, caller: &Caller, invocation: &Invocation) -> bool {
        let Some(row) = self.table.row(&invocation.row) else {
            return false;
        };
        match (caller, &invocation.token) {
            (Caller::Runtime { .. }, Some(_)) => false,
            (Caller::Runtime { .. }, None) => Self::runtime_may(row) && self.profile_grants(row) && !row.takes_token(),
            (Caller::Shell, None) => !row.takes_token(),
            (Caller::Shell, Some(token)) => row.takes_token() && token.verify(&self.secret),
        }
    }

    /// Whether this session's profile lets a run invoke `row`, which [`CommandLayer::runtime_may`] allows: BND.16's
    /// table of rows by profile, from chapter 07 section 8 (draft). The kernel knows no profile, so the table sits here
    /// (KN2.6, BND.17).
    /// - `solving`: every row `runtime_may` allows but those of a claim. At `operation.preview` the host's reader admits
    ///   a record's word (KN5.26), and a run's preview is admitted as the run's command allows.
    /// - `research` alone: the two rows of a claim, which its researcher writes by hand or by a script, and the check that
    ///   a script starts from one (ADR-D02.1). Their completions are the only durable actions that a run makes.
    /// - `tool_authoring` and `research`: the same rows except `operation.preview`, refused with
    ///   `LG3:capability.not_granted`. A run's `propose` there goes to a capture in the runtime, and no engine preview
    ///   exists, so no token and no commit can follow (BND.60). An entry that requires the row is unavailable.
    ///
    /// The cells of section 8 that grant a run more outside a solving session are not built: a run writes no record
    /// of the authoring workspace or the research records in any profile, since the label such a record carries
    /// (BND.61) is the host's to set. The shell's rows are the same in every profile: a profile belongs to a run
    /// (BND.17), and the solver's own commands are no run's.
    fn profile_grants(&self, row: &Row) -> bool {
        match self.profile {
            _ if claims(&row.id) => self.profile == Profile::Research,
            Profile::Solving => true,
            _ => row.id != "operation.preview",
        }
    }

    /// `invoke(command, row, args) -> Receipt` (KN5.1) for an envelope that came on `caller`'s channel. The host stamps
    /// the caller from the channel and never takes it from the envelope, which names none (ruling 4, PHS.52, owner
    /// decision of 16 November 2026): the shell's channel is [`Caller::Shell`], and a run's channel is that run's
    /// [`Caller::Runtime`]. The retry lookup comes first, before lane admission or a token is consumed (chapter 08
    /// section 7, KN5.21): an envelope refused earlier in the epoch without authenticating gets its refusal again, and
    /// a command ID recorded for the caller is answered by [`CommandLayer::kernel_outcome`], so the same content
    /// returns the stored receipt and a retried delivery commits at most once, also across a restart or a reopen, while
    /// other content is refused (CT-KN5-04, LI.30). A refusal of an envelope that does not authenticate is retained for
    /// the epoch under its full digest and never attaches to the command ID, so a later authentic envelope with the ID
    /// is treated as the first (ruling 4); every other answer attaches to the ID (KN5.21).
    pub fn invoke(&mut self, caller: &Caller, invocation: Invocation) -> Receipt {
        self.invoke_with_inputs(caller, invocation, Vec::new())
    }

    /// [`CommandLayer::invoke`] with the provenance blocks of the invocation's arguments (BND.22; LP2 draft). A program
    /// sets no field of a block: the host builds them, for a running program's invocation from the run's context, and
    /// passes them here beside the envelope, never inside it. Blocks change none of the checks before the row is
    /// dispatched (epoch, row, caller, token, recovery, argument names), whose refusals come first. Only a row an entry
    /// serves takes blocks; another row that passed those checks refuses them with `KN5:input.argument_form`. For a
    /// served row, the layer checks each block with the host's reader after the arguments' forms, the `FilterRef`s and
    /// the gate, as for a record's block (PS1.16): a block the reader refuses is refused with its error, and with no
    /// reader the invocation is refused with `KN5:input.row_not_built`. It holds the blocks as given, on the job
    /// ([`ProgramJob::inputs`]), with no limit of its own on their number or size: the host's channel carries them. The
    /// request digest covers each block's SHA-256 when there are any, so a retry with other blocks is other content
    /// (KN5.21), and an invocation without blocks keeps its digest.
    pub fn invoke_with_inputs(&mut self, caller: &Caller, invocation: Invocation, inputs: Vec<Vec<u8>>) -> Receipt {
        // The solver's approval of a customisation is for this press alone, whatever its answer is.
        let customises = self.table.row(&invocation.row).is_some_and(customisation::native);
        let approved = customises.then(|| self.desk.approved.take()).flatten();
        let scope = caller.scope();
        let request = self.request(caller, &invocation, &inputs);
        let full = Self::envelope(&invocation, &request);
        let retained = self.retained.get(&(scope.clone(), full.clone())).filter(|r| r.command == invocation.command);
        if let Some(receipt) = retained {
            return receipt.clone();
        }
        let key = (scope.clone(), invocation.command.clone());
        if self.receipts.contains_key(&key) || self.lost.contains_key(&key) {
            return self.kernel_outcome(caller, &invocation.command, &request);
        }
        // A manual step's pending entry is dispatched now (EV4.20).
        self.rec.awaiting.remove(&key);
        self.tell_effort(&invocation);
        let (job, status) = match self.dispatch(caller, &invocation, &request, &inputs, approved) {
            Ok(answer) => answer,
            Err(error) => (None, Status::Refused(error)),
        };
        if invocation.row == filter::FILTER_SAVE_ROW {
            // One approval is for one press, whatever came of it (P5-01).
            self.filter_state.approval = None;
        }
        if matches!(status, Status::Refused(_)) && !self.authentic(caller, &invocation) {
            let receipt = Receipt { command: invocation.command.clone(), request: full.clone(), job, status };
            self.retained.insert((scope, full), receipt.clone());
            return receipt;
        }
        let receipt = Receipt { command: invocation.command.clone(), request: request.clone(), job, status };
        let record = self.receipts.entry(key).or_insert(Record { request, receipt, durable: false });
        let receipt = record.receipt.clone();
        self.reconcile_children();
        receipt
    }

    fn dispatch(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        inputs: &[Vec<u8>],
        approved: Option<customisation::Reference>,
    ) -> Result<(Option<u64>, Status), Error> {
        if invocation.epoch != self.revision.epoch {
            return refused(code::EPOCH_CHANGED, "the envelope belongs to another engine epoch");
        }
        let Some(row) = self.table.row(&invocation.row).cloned() else {
            return refused(code::UNKNOWN_ROW, format!("no row `{}`", invocation.row));
        };
        // An unattended playback step plays only the eligible row it was checked for, with no token (EV4.12, EV4.17,
        // EV4.22): whatever reached this point, nothing else is dispatched while it plays.
        self.playing_admits(&row, invocation)?;
        if let Caller::Runtime { .. } = caller {
            if matches!(row.kind, Kind::Commit | Kind::App) {
                return refused(code::COMMIT_ROW_REFUSED, format!("the runtime may not invoke `{}` (KN5.15)", row.id));
            }
            if !Self::runtime_may(&row) {
                return refused(code::NOT_GRANTED, format!("the runtime may not invoke `{}`", row.id));
            }
            if !self.profile_grants(&row) {
                let name = self.profile.name();
                let detail = match claims(&row.id) {
                    true => format!("a claim belongs to research: a run in a {name} session writes none (ADR-D02.1)"),
                    false => format!("a run in a {name} session prepares no engine preview (BND.60)"),
                };
                return refused(code::NOT_GRANTED, detail);
            }
            if row.id == CLAIM_CHECK_ROW && !from_claim(&invocation.args) {
                let detail =
                    "a script starts a check from a claim of its researcher, and `group` names none (ADR-D02.1)";
                return refused(code::NOT_GRANTED, detail);
            }
            if invocation.token.is_some() {
                return refused(code::TOKEN_INVALID, "the runtime never holds a token (KN5.15)");
            }
            if row.takes_token() {
                return refused(code::TOKEN_INVALID, format!("`{}` needs a user-action token", row.id));
            }
        }
        if self.recovery.is_some() && Self::mutates(&row) {
            return refused(code::READ_ONLY_RECOVERY, "the session is in read-only recovery");
        }
        let args = argument_names(&row, &invocation.args)?;
        if row.takes_token() != invocation.token.is_some() {
            return match invocation.token {
                None => refused(code::TOKEN_INVALID, format!("`{}` needs a user-action token", row.id)),
                Some(_) => refused(code::ARGUMENT_FORM, format!("`{}` takes no token", row.id)),
            };
        }
        if !inputs.is_empty() && row.overlay.is_none() {
            return refused(code::ARGUMENT_FORM, format!("`{}` runs no entry, so it takes no argument blocks", row.id));
        }
        // Before the token is spent: a paused commit leaves the press's token unused (ADR-D01.39).
        if self.paused(&row) {
            return refused(code::COMMITS_PAUSED, "the explore state pauses commits (ADR-D01.39)");
        }
        match row.id.as_str() {
            "session.new" | "session.reset" | "session.practice" | "session.resume" => {
                self.lifecycle_row(caller, invocation, request, &row)
            }
            "app.exit" if self.journal_only_exit(&row) => {
                self.lifecycle_gate(&row)?;
                self.pause_before_exit();
                self.timer.exited = true;
                Ok((
                    None,
                    Status::Completed(Completion {
                        kind: CompletionKind::App,
                        revision: self.revision.clone(),
                        result: None,
                    }),
                ))
            }
            "operation.preview" => self.admit_preview(caller, invocation),
            "operation.execute" => self.execute(caller, invocation, request),
            "operation.preview.cancel" => self.cancel(caller, invocation),
            "session.undo" => self.undo(caller, invocation, request, History::Moves, Direction::Undo),
            "session.redo" => self.undo(caller, invocation, request, History::Moves, Direction::Redo),
            LAYOUT_UNDO_ROW => self.undo(caller, invocation, request, History::Layout, Direction::Undo),
            LAYOUT_REDO_ROW => self.undo(caller, invocation, request, History::Layout, Direction::Redo),
            DESK_UNDO_ROW => self.undo(caller, invocation, request, History::Desk, Direction::Undo),
            DESK_REDO_ROW => self.undo(caller, invocation, request, History::Desk, Direction::Redo),
            EXPLORE_ROW => self.set_explore(caller, &row, args),
            PARTIAL_UNDO_ROW => self.partial_undo(caller, invocation, request),
            ONE_KEY_ROW => self.one_key(caller, invocation, request),
            ROLLBACK_ROW => self.rollback_press(caller, invocation),
            "protection.orbit.set" => self.set_orbits(caller, invocation, request),
            POLICY_ROW => self.set_policy(caller, invocation, request),
            RECORD_ROW => self.write_record(caller, invocation, request),
            id if solving::row(id) => self.write_solving(caller, invocation, request),
            id if roles::row(id) => self.write_role(caller, invocation, request),
            id if next::row(id) => self.write_next(caller, invocation, request),
            id if frame::row(id) => self.write_frame(caller, invocation, request),
            id if block_reference::row(id) => self.write_block_reference(caller, invocation, request),
            id if setups::row(id) => self.write_setup(caller, invocation, request),
            GRIP_REBIND_ROW => self.rebind_grip(caller, invocation, request),
            MACRO_SAVE_ROW => self.save_macro(caller, invocation, request),
            MACRO_SELECT_ROW => self.select_macro(&args["macro"]),
            MACRO_METADATA_ROW => self.write_macro_note(caller, invocation, request),
            WORKSHEET_SAVE_ROW => self.save_worksheet(caller, invocation, request),
            WORKSHEET_LOAD_ROW => self.load_worksheet(caller, invocation, request),
            WORKSHEET_COMPARE_ROW => self.admit_compare(caller, invocation),
            TWIST_ROW => self.twist(caller, invocation, request),
            JUMBLE_ON_ROW => self.jumble_on(caller, invocation, request, &row),
            JUMBLE_OFF_ROW => self.jumble_off(caller, invocation, request, &row),
            JUMBLE_TWIST_ROW => self.twist_menu(caller, invocation, request, &row),
            JUMBLE_WORD_ROW => self.word_commit(caller, invocation, request, &row),
            REPAIR_LIST_ROW => self.admit_repair(caller, invocation),
            JUMBLE_SCRAMBLE_ROW => self.admit_jumble_scramble(caller, invocation),
            CHECK_ROW => self.admit_check(invocation),
            VIEW_OPEN_ROW | VIEW_CLOSE_ROW => self.view_row(caller, invocation, &row, args),
            FIND_ROW => self.find_row(caller, &row, args),
            history::ROW => Ok((None, Status::Accepted)),
            // The window reads the record itself ([`CommandLayer::solve_record`]): an answer never has the words.
            COMPLETION_ROW => {
                self.check_solve_record(COMPLETION_ROW, &invocation.args).map(|()| (None, Status::Accepted))
            }
            SOLVE_NOTE_ROW => self.write_solve_note(caller, invocation, request),
            id if goals::row(id) => self.write_goal(caller, invocation, request),
            id if branches::row(id) => self.write_branch(caller, invocation, request),
            id if locks::row(id) => self.write_lock(caller, invocation, request),
            SET_SAVE_ROW if row.overlay.is_none() => self.save_set(caller, invocation, request, args),
            id if plan::row(id) => self.write_plan(caller, invocation, request),
            id if sockets::row(id) => self.write_sockets(caller, invocation, request),
            id if compose::row(id) => self.write_composition(caller, invocation, request),
            id if variants::row(id) => self.write_variant(caller, invocation, request),
            id if endgame::row(id) => {
                self.endgame_gate()?;
                forms::check_forms(&row, args)?;
                self.endgame_row(caller, invocation, request)
            }
            id if compare::row(id) => self.compare_row(caller, invocation),
            id if reference::row(id) => self.write_reference(caller, invocation, request),
            START | STOP | REPORT => self.timer_action(Meta::of(caller, invocation, request)),
            SAVE_ROW => self.save_mark(caller, invocation, request, &row),
            RESTORE_ROW => self.return_to_mark(caller, invocation, request),
            OBJECT_COPY_ROW => self.copy_object(&row, args),
            RECORDING_START_ROW => self.recording_start(&row, args),
            RECORDING_STOP_ROW => self.recording_stop(Meta::of(caller, invocation, request), &row, args),
            STRETCH_ROW => self.write_stretch(Meta::of(caller, invocation, request), &row, &invocation.args),
            RECORDING_PLAY_ROW => self.recording_play(caller, invocation, &row, args),
            RECORDING_CONVERT_ROW => self.recording_convert(caller, invocation, request, &row, args),
            JOB_STOP_ROW => {
                let result = self.job_stop(&row, args);
                if result.is_ok() {
                    if let Some(job) = nat(args.get("job")) {
                        self.drop_pending_filter_job(job);
                    }
                }
                result
            }
            _ if crate::documents::document_row(&row.id) => self.document_row(caller, invocation, request, &row, args),
            _ if customisation::native(&row) => self.customise(caller, invocation, request, &row, args, approved),
            _ if row.overlay.is_some() => {
                // A language-defined row whose module failed its static check runs nothing: the palette lists it as
                // unavailable with this diagnostic, and a press by key or palette is refused with it (KN5.4, EV4.2).
                if let Some(diagnostic) = self.table.metadata(&row.id).and_then(|stored| stored.diagnostic.clone()) {
                    return Err(diagnostic);
                }
                forms::check(&row, args, &self.revision)?;
                self.check_filter_refs(&row, args)?;
                self.fresh_filter_gate(&row, &invocation.args)?;
                let plan = self.admit_filter_row(&row, args)?;
                self.check_inputs(&row, inputs)?;
                if row.id == SET_SAVE_ROW {
                    let name = args.get("name").and_then(Value::as_str).unwrap_or_default();
                    self.check_set_name(name, args.get(REPLACE) == Some(&Value::Bool(true)))?;
                    self.free(&BTreeSet::from([saved_set_record(name)]))?;
                }
                self.admit_program(caller, invocation, &row, inputs, plan)
            }
            _ => Err(not_built(&row.id)),
        }
    }

    fn next_job(&mut self) -> u64 {
        self.jobs_issued += 1;
        self.jobs_issued
    }

    // ----- view.open, view.close -----

    /// `view.open {view, source}` and `view.close {view}` (EV3.2, RPI.83; [`crate::view`]). Refused, calling no host,
    /// in this order: no view model (`KN5:input.row_not_built`); the argument forms, and an overlay source that does
    /// not name an overlay row of kind `view` or whose arguments do not fit it (`KN5:input.argument_form`), name a
    /// revision that is not current or a `FilterRef` that does not resolve (that row's own refusals); a run not inside
    /// a command the solver invoked (`LG3:capability.not_granted`). Then the host's view model answers; an admitted
    /// open or close is `accepted` with no job, the layer's final answer for either row.
    fn view_row(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        if self.views.is_none() {
            return refused(code::ROW_NOT_BUILT, format!("`{}` needs the host's view model", row.id));
        }
        forms::check_forms(row, args)?;
        let view = args.get("view").and_then(Value::as_str).unwrap_or_default();
        let source = match args.get("source").and_then(ViewSourceRef::from_json) {
            Some(source) if row.id == VIEW_OPEN_ROW => Some(source),
            _ => None,
        };
        if let Some(ViewSourceRef::Overlay { row: name, arguments, .. }) = &source {
            let Some(overlay) = self.table.row(name).filter(|r| r.overlay.is_some() && r.kind == Kind::View) else {
                return refused(code::ARGUMENT_FORM, format!("`{name}` is not an overlay row of kind `view`"));
            };
            if !forms::names_fit(overlay, arguments.keys().map(String::as_str)) {
                return refused(code::ARGUMENT_FORM, format!("`{name}` takes {:?}", overlay.arguments));
            }
            forms::check(overlay, arguments, &self.revision)?;
            self.check_filter_refs(overlay, arguments)?;
        }
        if let Caller::Runtime { run } = caller {
            if !self.inside_solver_command(run) {
                let detail = format!("run `{run}` is not inside a command the solver invoked (RPI.83)");
                return refused(code::NOT_GRANTED, detail);
            }
        }
        let views = self.views.as_mut().expect("checked above");
        let command = invocation.command.as_str();
        match &source {
            Some(source) => views.open(command, view, source)?,
            None => views.close(command, view)?,
        }
        Ok((None, Status::Accepted))
    }

    // ----- command.find -----

    /// `command.find {query, object?}` (EV4.2; DT-M1 C1): opens the palette over `query`. The palette's data is the
    /// shell's read of the table and KN5.6's availability table ([`crate::palette`]), searched with no engine call per
    /// keystroke, so the layer only admits the row. Refused, in this order: a malformed `query`
    /// (`KN5:input.argument_form`); a run not inside a command the solver invoked (`LG3:capability.not_granted`, as for
    /// `view.open`, RPI.83). An admitted find is `accepted` with no job and changes nothing, the layer's final answer.
    /// The selection `object` passes unchecked, as its type's form is not written down, and filters nothing yet.
    fn find_row(
        &self,
        caller: &Caller,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check_forms(row, args)?;
        if let Caller::Runtime { run } = caller {
            if !self.inside_solver_command(run) {
                let detail = format!("run `{run}` is not inside a command the solver invoked (RPI.83)");
                return refused(code::NOT_GRANTED, detail);
            }
        }
        Ok((None, Status::Accepted))
    }

    // ----- operation.preview -----

    /// Admits a draft: `{"recipe": [...]}`, an inline recipe whose draft digest is the draft's digest, or
    /// `{"record": name}`, a `ResolvedDraftRef` to a workspace record that holds a word's letters, resolved now
    /// ([`CommandLayer::resolve_record`]), or the three phases of [`solving::DRAFT`], or `{"macro": MacroRevisionRef}`, one
    /// saved macro at the version it names ([`CommandLayer::resolve_macro`]); with Jumble on a menu word, and
    /// in either mode the first letters of the pending preview ([`preview`]). A refused draft takes no job and leaves
    /// the slot as it was (KN5.11).
    fn admit_preview(&mut self, caller: &Caller, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        if let Caller::Runtime { run } = caller {
            self.run_may_preview(run)?;
        }
        let draft = invocation.args.get("draft").expect("the form check saw the draft");
        if let Some(kind) = self.menu_draft(caller, draft)? {
            return self.preview_job(caller, invocation, kind);
        }
        self.retained_mode()?;
        let prepared = matches!(caller, Caller::Runtime { .. });
        let only = |key: &str| draft.get(key).filter(|_| draft.as_object().is_some_and(|o| o.len() == 1));
        let (recipe, drafted) = if let Some(recipe) = only("recipe") {
            // Letters that the solver enters need no admission, whoever made the word first (BND.13, BND.84): when the preview
            // lands, the block says whose it is, in its label, the journal and the assistance.
            let (recipe, origin) = (self.kernel.recipe(recipe)?, self.entered(caller));
            let digest = digest(draft);
            (recipe, Drafted { digest, resolved: None, origin, import: None, whole: None, prepared, block: None })
        } else if let Some(name) = only("record").and_then(Value::as_str) {
            self.record_draft(caller, draft, name)?
        } else if let Some(reference) = only("macro") {
            let (recipe, resolved) = self.resolve_macro(caller, draft, reference)?;
            let origin = notes::Entered::Known(self.around_ways(&resolved, |word| self.record_origin(caller, word)));
            let import = self.word_import(&resolved, None);
            let (digest, resolved) = (resolved.digest(), Some(resolved));
            (recipe, Drafted { digest, resolved, origin, import, whole: None, prepared, block: None })
        } else {
            let detail = "a draft is `{\"recipe\": [...]}`, `{\"record\": name}` or `{\"macro\": reference}`";
            return refused(code::ARGUMENT_FORM, detail);
        };
        self.preview_job(caller, invocation, JobKind::Preview { recipe, drafted, caller: caller.clone() })
    }

    /// The word of `draft`, `{"record": name}`, and what its preview or its check is made from.
    fn record_draft(&self, caller: &Caller, draft: &Value, name: &str) -> Result<(Recipe, Drafted), Error> {
        let (recipe, resolved) = if name == solving::DRAFT {
            self.resolve_solving_draft(draft)?
        } else {
            let resolved = self.resolve_record(draft, name)?;
            (self.kernel.word(&resolved.letters)?, resolved)
        };
        // The records say nothing of a word that the solver typed into a phase after a run handed it out.
        let again = self.typed_again().filter(|_| name == solving::DRAFT);
        let origin = self.around_ways(&resolved, |word| match &again {
            Some((origin, _)) => origin.clone(),
            None => self.record_origin(caller, word),
        });
        let block = again.map(|(_, block)| block);
        let import = self.word_import(&resolved, block.as_deref());
        let (digest, resolved, origin) = (resolved.digest(), Some(resolved), notes::Entered::Known(origin));
        let prepared = matches!(caller, Caller::Runtime { .. });
        Ok((recipe, Drafted { digest, resolved, origin, import, whole: None, prepared, block }))
    }

    /// Queues a preview's job on the exclusive lane. The solver's preview takes the place of one that a worker still
    /// computes ([`computing`]).
    fn preview_job(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        kind: JobKind,
    ) -> Result<(Option<u64>, Status), Error> {
        self.exclusive_free_for(caller)?;
        let id = self.next_job();
        let (command, scope) = (invocation.command.clone(), caller.scope());
        self.end_computing(CancelReason::Superseded(command.clone()));
        self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// Whether record `name` holds a value the solver kept with `workspace.set` (ADR-D01.12; the layer's `kept`).
    fn kept_now(&self, name: &str) -> bool {
        let value = self.records.get(name).and_then(|record| record.value.as_ref());
        value.is_some_and(|value| self.kept.contains(&(name.to_owned(), digest(&value.to_json()))))
    }

    /// Whether a stored one-key commit's `recipe` is the word of a record that holds a value the solver kept, and its
    /// `block`, when it has one, that record's: the only commit the live press makes (ADR-D01.12).
    pub(crate) fn kept_word(&self, recipe: &Recipe, block: Option<&str>) -> bool {
        self.records.iter().any(|(name, record)| {
            let value = record.value.as_deref();
            let word = value.and_then(RecordValue::operation).and_then(|letters| self.kernel.word(&letters).ok());
            let origin = block.is_none() || block == value.map(|value| value.provenance.as_str());
            self.kept_now(name) && origin && word.is_some_and(|word| word == *recipe)
        })
    }

    /// Resolves a draft `{"record": name}` (KN0.8, KN5.26): the record must hold a list of letters, as in M6, or a work
    /// sheet, whose complete operation it previews ([`RecordValue::operation`]; `KN2:input.named_object_invalid`
    /// otherwise). In a solving session the host's provenance reader must admit the record's block, or the draft is
    /// refused with the reader's error (`LG3:capability.not_granted` without a reader). The record is checked before
    /// the reader, so a session without a reader answers `named_object_invalid` for a record that holds no letters. In
    /// a `tool_authoring` or `research` session KN5.26 does not apply and no reader is asked, so the solver's own
    /// preview there, and a commit of it, needs no admission; a record previewed later in a solving session meets its
    /// check there (BND.61; draft). The read set holds the record's content digest and version.
    fn resolve_record(&self, draft: &Value, name: &str) -> Result<ResolvedDraft, Error> {
        let record = self.records.get(name);
        let Some(value) = record.and_then(|record| record.value.as_ref()) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "no such record"));
        };
        let Some(letters) = value.operation() else {
            let detail = "the record holds neither a list of letters nor a work sheet";
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        };
        if self.profile == Profile::Solving {
            let unread =
                || Error::new(code::NOT_GRANTED, "a record's word needs the host's provenance reader (KN5.26)");
            self.provenance.as_ref().ok_or_else(unread)?.admit_kept(value.provenance.as_bytes(), &self.blocks)?;
        }
        Ok(ResolvedDraft { source: draft.clone(), letters, reads: vec![RecordRead::of(name, record)] })
    }

    /// OV-5's label of the preview of `resolved` (ADR-D01.8; LP6-11): the label [`crate::assistance::label`] gives the
    /// block of the record the draft read, when a program produced its word, or the block of the list's producer for a
    /// picked word, as the host's reader resolves it ([`Provenance::pick_origin`]). A record that changed since the draft
    /// read it gives the label of an unreadable block, every field `unknown` (BND.21); the preview is stale then
    /// anyway (KN0.8). A word that took in programs' words is labelled as what it is, with every program that had a part
    /// in it in `tools` ([`CommandLayer::tools_of`]; K2 P3), and `classes` are those of the word's whole composition too:
    /// a picked word's are its own block's with all its parts, as the `AssistanceSummary` counts them, and the producer's.
    /// A draft of several records with different labels lists them all in `sources` (K2 P4).
    /// `None` for an inline recipe and for a word no program had a part in.
    fn source_of(&self, resolved: Option<&ResolvedDraft>) -> Option<Value> {
        let mut sources: Vec<Value> = Vec::new();
        let mut tools = BTreeMap::new();
        for read in resolved?.reads.iter().filter(|read| !solving::reserved(&read.record)) {
            if let Some((label, made)) = self.record_source(read) {
                tools.extend(made.into_iter().map(|tool| (tool.canonical(), tool)));
                if !sources.contains(&label) {
                    sources.push(label);
                }
            }
        }
        // One label stays as it is. Several are all listed, and the first program's stands for the word. It says that a
        // program read the state when one of them did.
        let program = |source: &&Value| source.get("producer").and_then(Value::as_str) == Some("program");
        let mut source = sources.iter().find(program).or_else(|| sources.first())?.clone();
        if sources.len() > 1 {
            let classes = sources.iter().filter_map(|source| source.get("classes")?.as_array()).flatten();
            let classes: BTreeSet<&str> = classes.filter_map(Value::as_str).collect();
            let classes = classes.into_iter().map(|class| Value::String(class.to_owned())).collect();
            let read = sources.iter().find_map(|source| source.get("read_state")).cloned();
            if let Value::Object(fields) = &mut source {
                fields.extend(read.map(|read| ("read_state".to_owned(), read)));
                fields.insert("classes".to_owned(), Value::Array(classes));
                fields.insert("tools".to_owned(), Value::Array(tools.into_values().collect()));
                fields.insert("sources".to_owned(), Value::Array(sources));
            }
        }
        Some(source)
    }

    /// The label of the word that `read` gave, and every program that had a part in it ([`CommandLayer::tools_of`]).
    fn record_source(&self, read: &RecordRead) -> Option<(Value, Vec<Value>)> {
        let record = self.records.get(&read.record);
        if RecordRead::of(&read.record, record) != *read {
            let unknown = crate::assistance::label(&[], &BTreeMap::new());
            return Some((json::parse(unknown.as_bytes()).ok()?, Vec::new()));
        }
        self.block_source(&record.and_then(|r| r.value.as_ref())?.provenance)
    }

    /// The same of a word with `block`: a record's, a run's own ([`CommandLayer::finish_run`]) or the one that a word handed
    /// out again was made with. `None` for a word that no program had a part in.
    fn block_source(&self, block: &str) -> Option<(Value, Vec<Value>)> {
        let label = |block: &str, parts| json::parse(crate::assistance::label(block.as_bytes(), parts).as_bytes()).ok();
        let parsed = json::parse(block.as_bytes()).ok()?;
        let picked = parsed.get("pick").is_some_and(|pick| *pick != Value::Null);
        // A picked word takes its list producer's class (BND.85; OV-5 decision 9), so its preview names that producer,
        // found through its block as admission finds it. A pick from a fixed object set, which no program built, or one
        // the host does not resolve, names none.
        let origin =
            self.provenance.as_ref().filter(|_| picked).and_then(|r| r.pick_origin(block.as_bytes(), &self.blocks));
        let maker = match &origin {
            Some(PickOrigin::Producer(text)) => text,
            _ => block,
        };
        let mut parts = self.parts_of(&[block, maker]);
        // The producer's block is known here even where the reader gives no parts.
        parts.insert(sha256_hex(maker.as_bytes()), maker.to_owned());
        let mut source = label(maker, &parts)?;
        let labels = [label(block, &parts)?, source.clone()];
        let classes = labels.iter().filter_map(|label| label.get("classes")?.as_array()).flatten();
        let classes: BTreeSet<&str> = classes.filter_map(Value::as_str).collect();
        if let Value::Object(fields) = &mut source {
            let classes = classes.into_iter().map(|class| Value::String(class.to_owned())).collect();
            fields.insert("classes".to_owned(), Value::Array(classes));
        }
        let blocks = || [block, maker].into_iter().chain(parts.values().map(String::as_str));
        let tools = Self::tools_of(blocks());
        // The solver's own words around it do not hide that a program read the state.
        let alone = BTreeMap::new();
        let read = |block| label(block, &alone).is_some_and(|label| label.get("read_state").is_some());
        if let (Value::Object(fields), true) = (&mut source, blocks().any(read)) {
            fields.insert("read_state".to_owned(), Value::Bool(true));
        }
        let made = source.get("program").is_some_and(|program| *program != Value::Null);
        if tools.is_empty() {
            return None;
        }
        if let (Value::Object(fields), false) = (&mut source, tools.len() == 1 && made) {
            fields.insert("tools".to_owned(), Value::Array(tools.clone()));
        }
        Some((source, tools))
    }

    fn block_import(&self, block: &str) -> Option<Import> {
        Import::of(&[block], true, &self.parts_of(&[block]))
    }

    fn word_import(&self, word: &ResolvedDraft, extra: Option<&str>) -> Option<Import> {
        let reads = word.reads.iter().filter(|r| !solving::reserved(&r.record));
        let records: Vec<_> = reads.map(|r| (&r.record, self.record(&r.record))).collect();
        let unchanged = match records.as_slice() {
            [(_, Some(value))] => {
                let letters = value.operation().or_else(|| Macro::from_payload(&value.payload).map(|m| m.letters));
                letters.as_ref() == Some(&word.letters)
            }
            _ => false,
        };
        let blocks = records.iter().filter_map(|(name, value)| {
            let block = value.map_or("", |v| v.provenance.as_str());
            // Pre-library inline macros have a marker in place of a block.
            (!(name.starts_with(MACRO_PREFIX) && block == MACRO_PROVENANCE)).then_some(block)
        });
        let blocks: Vec<_> = blocks.chain(extra).collect();
        Import::of(&blocks, unchanged, &self.parts_of(&blocks))
    }

    /// The programs that made `blocks`, each once as `{author, program}` in the form of [`crate::assistance::label`], in the
    /// order of its bytes.
    fn tools_of<'a>(blocks: impl Iterator<Item = &'a str>) -> Vec<Value> {
        let mut tools = BTreeMap::new();
        for block in blocks {
            let label = crate::assistance::label(block.as_bytes(), &BTreeMap::new());
            let label = json::parse(label.as_bytes()).unwrap_or(Value::Null);
            if let (Some(author), Some(program @ Value::Object(_))) = (label.get("author"), label.get("program")) {
                let tool = json::object([("author", author.clone()), ("program", program.clone())]);
                tools.insert(tool.canonical(), tool);
            }
        }
        tools.into_values().collect()
    }

    /// The blocks of the parts of `roots`, however deep, by digest: the graph that admission reads, of the blocks that the
    /// host's reader and the session keep together (K2 P3). The reader follows the blocks that it has itself, so it is asked
    /// again only behind one that the session gave.
    fn parts_of(&self, roots: &[&str]) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut pending: Vec<(String, bool)> = roots.iter().map(|root| ((*root).to_owned(), true)).collect();
        while let Some((block, ask)) = pending.pop() {
            let reader = self.provenance.iter().filter(|_| ask);
            let held = reader.flat_map(|reader| reader.parts(block.as_bytes())).map(|part| (part, false));
            let listed = crate::assistance::listed(&block).into_iter();
            let kept = listed.filter_map(|digest| Some((self.blocks.get(&digest)?.clone(), true)));
            for (part, ask) in held.chain(kept) {
                let digest = sha256_hex(part.as_bytes());
                if !found.contains_key(&digest) {
                    found.insert(digest, part.clone());
                    pending.push((part, ask));
                }
            }
        }
        found
    }

    /// The draft digest of `p`'s draft as its records stand now (KN0.8). A record draft reads its records again, so a
    /// write of one, its undo included, makes the preview stale; an inline recipe's digest never changes.
    fn draft_now(&self, p: &Preview) -> String {
        match &p.resolved {
            None => p.deps.draft.clone(),
            Some(resolved) => {
                let reads =
                    resolved.reads.iter().map(|read| RecordRead::of(&read.record, self.records.get(&read.record)));
                ResolvedDraft { reads: reads.collect(), ..resolved.clone() }.digest()
            }
        }
    }

    /// Runs every queued preview job at the current revision, in order. Program jobs wait for their host, and a preview or
    /// a repair list that the host took ([`CommandLayer::take_preview_job`], [`CommandLayer::take_repair_job`]) for its
    /// worker.
    pub fn run_jobs(&mut self) -> usize {
        self.reconcile_documents();
        let mut ran = 0;
        if let Some(job) = self.take_check_job() {
            self.finish_check_job(job.run(&mut |_| {}));
            ran += 1;
        }
        if let Some(job) = self.take_endgame_job() {
            self.finish_endgame_job(job.run());
            ran += 1;
        }
        while let Some(job) = self.take_macro_check() {
            self.finish_macro_check(job.run());
            ran += 1;
        }
        let mut keep = VecDeque::new();
        while let Some(job) = self.jobs.pop_front() {
            match job.kind {
                JobKind::Program(_)
                | JobKind::Computing(_)
                | JobKind::Listing(_)
                | JobKind::Scrambling(_)
                | JobKind::Check(_)
                | JobKind::Endgame(_)
                | JobKind::Macros(_) => keep.push_back(job),
                JobKind::Preview { .. } | JobKind::Word(_) => {
                    self.build_preview(job);
                    ran += 1;
                }
                JobKind::Compare { sheet, draft } => {
                    self.build_comparison(job.id, &(job.scope, job.command), &sheet, &draft);
                    ran += 1;
                }
                JobKind::Repair { cap, chunk } => {
                    self.build_list(&job, cap, chunk);
                    ran += 1;
                }
                JobKind::JumbleScramble { .. } => {
                    self.build_jumble_scramble(job);
                    ran += 1;
                }
                JobKind::Document { row, args, reserved } => {
                    self.run_document_job(job.id, &(job.scope, job.command), &row, &args, &reserved);
                    ran += 1;
                }
            }
        }
        self.jobs = keep;
        // A playback's user step may be a preview job that just settled (EV4.20).
        self.reconcile_children();
        ran + self.run_plays()
    }

    /// Settles a transient receipt. A durable record is never overwritten.
    fn settle(&mut self, key: &Key, status: Status) {
        if let Some(record) = self.receipts.get_mut(key).filter(|record| !record.durable) {
            record.receipt.status = status;
        }
    }

    /// Settles the receipts of every command that `job` answers: the one that started it, and those that asked for the same
    /// repair list while it was computed.
    fn settle_job(&mut self, job: &Job, status: Status) {
        if let JobKind::Listing(list) = &job.kind {
            list.joined.iter().for_each(|key| self.settle(key, status.clone()));
        }
        self.settle(&(job.scope.clone(), job.command.clone()), status);
    }

    // ----- operation.preview.cancel -----

    fn cancel(&mut self, caller: &Caller, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        let Some(id) = nat(invocation.args.get("preview")) else {
            return refused(code::ARGUMENT_FORM, "`preview` is a preview ID");
        };
        if matches!(caller, Caller::Runtime { .. }) && self.shown().is_some_and(|p| p.id == id) {
            return refused(
                code::PREVIEW_SHOWN,
                format!("preview {id} is shown to the solver; only the solver ends it"),
            );
        }
        // A recording never replaces a preview (ADR-D01.9), so it does not end one first either: a run inside a
        // `recording.play` job cancels only a preview its own run asked for.
        if let Caller::Runtime { run } = caller {
            let pending = self.slot.as_ref().filter(|p| p.id == id).map(|p| p.caller.scope());
            let building = || self.jobs.iter().find(|job| job.id == id && job.previews()).map(|job| job.scope.clone());
            let owner = pending.or_else(building);
            if self.in_recording(run) && owner.is_some_and(|scope| scope != caller.scope()) {
                let detail = format!("a recording never replaces a preview (ADR-D01.9): preview {id} is not its own");
                return refused(code::NOT_GRANTED, detail);
            }
        }
        let done = Completion { kind: CompletionKind::Workspace, revision: self.revision.clone(), result: None };
        // The solver's cancel ends the line of previews the mark follows; a run's cancel of its own preview does not,
        // so the next preview still carries the mark of the one the solver saw (ADR-D01.9).
        let solver = matches!(caller, Caller::Shell);
        if self.slot.as_ref().is_some_and(|p| p.id == id) {
            self.end_slot(PreviewState::Cancelled);
            if solver {
                self.last_seen = None;
            }
            self.generation += 1;
            return Ok((None, Status::Completed(done)));
        }
        if let Some(position) = self.jobs.iter().position(|job| job.id == id && job.previews()) {
            let job = self.jobs.remove(position).expect("the position is in range");
            self.note_end(&job, PreviewState::Cancelled);
            self.settle(&(job.scope, job.command), Status::Cancelled(CancelReason::ByUser));
            if solver {
                self.last_seen = None;
            }
            self.generation += 1;
            return Ok((None, Status::Completed(done)));
        }
        Err(self.missing_preview(id))
    }

    fn missing_preview(&self, id: u64) -> Error {
        match self.history.get(&id) {
            Some(PreviewState::Replaced) => Error::new(code::PREVIEW_REPLACED, format!("preview {id} was replaced")),
            Some(PreviewState::Discarded) => {
                Error::new(code::REVISION_CHANGED, format!("preview {id} was discarded when the state moved"))
            }
            _ => Error::new(code::NO_FRESH_PREVIEW, format!("preview {id} is not pending")),
        }
    }

    // ----- tokens -----

    /// Step 3: the authenticator (`KN5:auth.token_invalid`), then the session and epoch (`KN5:stale.token_mismatch`,
    /// draft ruling 5), then the nonce. The nonce is spent once the token passes all three, so a press refused at a
    /// later step stays spent.
    fn authenticate(&mut self, invocation: &Invocation) -> Result<TokenBinding, Error> {
        let Some(token) = &invocation.token else {
            return Err(Error::new(code::TOKEN_INVALID, "no token"));
        };
        if !token.verify(&self.secret) {
            return Err(Error::new(code::TOKEN_INVALID, "the token's authenticator does not verify"));
        }
        let b = &token.binding;
        if b.session != self.revision.session || b.epoch != self.revision.epoch {
            return Err(Error::new(code::TOKEN_MISMATCH, "the token belongs to another session or epoch"));
        }
        if !self.used.insert(b.nonce) {
            return Err(Error::new(code::TOKEN_USED, "the token was used"));
        }
        Ok(b.clone())
    }

    /// Step 5's binding: a genuine token's command, row, absolute arguments and identity block are this invocation's.
    fn bound(&self, binding: &TokenBinding, invocation: &Invocation) -> Result<(), Error> {
        if binding.command != invocation.command
            || binding.row != invocation.row
            || binding.args != args_digest(&invocation.args)
            || binding.identity != self.identity
        {
            return Err(Error::new(code::TOKEN_MISMATCH, "the token is bound to another invocation"));
        }
        Ok(())
    }

    fn commit_lane(&self) -> Result<(), Error> {
        match self.commit_held {
            true => Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight")),
            false => Ok(()),
        }
    }

    // ----- operation.execute -----

    fn execute(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(id) = nat(invocation.args.get("preview")) else {
            return refused(code::ARGUMENT_FORM, "`preview` is a preview ID");
        };
        // ADR-D01.9's settle interval ignores the press before its token is spent. It is not a gate: it ends with the
        // clock, not with an action that advances the generation (LI.21), so availability keeps the key on and a press
        // inside the interval is ignored.
        self.none_computing()?;
        if let Some(p) = self.slot.as_ref().filter(|p| p.id == id && Self::settles(p)) {
            self.settled(p)?;
        }
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        self.retained_mode()?;
        let Some(bound) = binding.preview.as_ref() else {
            return refused(code::TOKEN_MISMATCH, "a word commit's token binds the presented preview");
        };
        let Slot::Retained(p) = self.shown_slot(id, bound)? else {
            return refused(code::TOKEN_MISMATCH, format!("preview {id} is a menu word's"));
        };
        let end = self.recheck(p, Some(&bound.deps))?;
        let (recipe, literal, block) = (p.recipe.clone(), p.literal.clone(), self.commit_block(p)?);
        if self.timer_open() && self.staged_literal(&literal).is_some() {
            self.pause_timer()?;
        }
        let mut adoption = self.commit_adoption(Meta::of(caller, invocation, request), recipe, end, literal, Some(id));
        adoption.transaction.block = block;
        self.transact(adoption)
    }

    /// Steps 6 to 8 of a preview's commit, which `operation.execute` and the one-key commit share: the preview's
    /// dependencies as they stand now, and as the token bound them where it binds them (`KN5:stale.revision_changed`),
    /// the head hash, which must be the head's recorded state and the preview's start (`KN5:stale.state_hash_mismatch`),
    /// and the operation judged again under the policy in force, Net its effect and Strict every executed prefix of its
    /// recipe's literal expansion (`KN2:protection.orbit_would_move`). The answer is the state the commit adopts.
    fn recheck(&self, p: &Preview, bound: Option<&PreviewDeps>) -> Result<Snapshot, Error> {
        let now = self.deps(&self.draft_now(p));
        if p.deps != now || bound.is_some_and(|deps| *deps != now) {
            return Err(Error::new(code::REVISION_CHANGED, "the preview's dependencies changed"));
        }
        if self.current.digest() != self.nodes[&self.head].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"));
        }
        if self.current.digest() != p.base.digest() {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the preview's start"));
        }
        // Step 8 judges the operation again under the policy in force: Net its effect, Strict every executed prefix of
        // its recipe's literal expansion.
        let (kernel, base, recipe, effect) = (&*self.kernel, &p.base, &p.recipe, &p.effect);
        self.locks().judge(Motion::Word { kernel, base, recipe, effect })?.free()?;
        p.end.clone().ok_or_else(locks::orbits_held)
    }

    // ----- operation.preview.commit -----

    /// `operation.preview.commit {draft, token}` (ADR-D01.12; draft): one press prepares, rechecks and commits the
    /// solver's own macro. The draft is `{"record": name}` only (`KN5:input.argument_form` otherwise, before the token
    /// is spent), a record resolved now as `operation.preview` resolves one, so in a solving session the host's
    /// provenance reader admits it (KN5.26): no inline recipe, so no keymap a script supplies commits a word the solver
    /// never kept. After the token, the commit lane, the binding, Jumble off and the token's state and protection
    /// revisions (LI.6), so that a stale press leaves the pending preview in place, the record must hold a value the
    /// solver kept with `workspace.set` (`KN2:input.named_object_invalid` otherwise; a value a job's completion, a
    /// recording or a work sheet load wrote is not their own macro until they keep it), and the record is resolved and its
    /// preview built at the head, replacing the pending preview (ADR-D01.9); a draft that does not resolve, or a word
    /// the kernel refuses, builds none. Then the preview is checked as `operation.execute` checks a presented one
    /// ([`Self::recheck`]) and committed with its preview's ID. A failed recheck leaves the preview pending and
    /// uncommitted, for the solver to see. No run reaches it, since
    /// it is a commit row, and the explore state pauses it. A twist's one-key commit is `twist.apply`.
    fn one_key(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let draft = invocation.args.get("draft").cloned().unwrap_or(Value::Null);
        let only = draft.as_object().filter(|fields| fields.len() == 1);
        let Some(name) = only.and_then(|fields| fields.get("record")).and_then(Value::as_str).map(str::to_owned) else {
            return refused(code::ARGUMENT_FORM, "a one-key draft is `{\"record\": name}`, the solver's own macro");
        };
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        self.retained_mode()?;
        // Before the build, so a stale press leaves the solver's pending preview in place.
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if !self.kept_now(&name) {
            let detail =
                format!("record `{name}` does not hold a value the solver kept with `{RECORD_ROW}` (ADR-D01.12)");
            return refused(code::NAMED_OBJECT_INVALID, detail);
        }
        let resolved = self.resolve_record(&draft, &name)?;
        let recipe = self.kernel.word(&resolved.letters)?;
        let base = self.current.clone();
        let locks = self.locks();
        let turned = self.turned(&base, &recipe, &locks)?;
        let protection = locks.row(&self.kernel, &recipe, &turned)?;
        let (end, effect, judged) = turned.shown();
        let id = self.next_job();
        // The press's preview takes the place of one that a worker still computes, as it does of the pending one.
        self.end_computing(CancelReason::Superseded(invocation.command.clone()));
        let preview = Preview {
            head: PreviewHead {
                id,
                command: invocation.command.clone(),
                caller: caller.clone(),
                prepared: matches!(caller, Caller::Runtime { .. }),
                deps: self.deps(&resolved.digest()),
                literal: effect.expansion_sha256.clone(),
                state: PreviewState::Ready,
                replaced: self.replacing(),
                source: self.source_of(Some(&resolved)),
                import: self.word_import(&resolved, None),
                origin: self.around_ways(&resolved, |word| self.record_origin(caller, word)),
            },
            resolved: Some(resolved),
            base,
            end,
            recipe,
            effect,
            protection,
            protected: self.locked_orbits().to_vec(),
            judged,
            block: None,
        };
        self.hold(Slot::Retained(Box::new(preview)));
        self.generation += 1;
        let p = self.preview().expect("the slot holds the preview just built");
        let end = self.recheck(p, None)?;
        let (recipe, literal, block) = (p.recipe.clone(), p.literal.clone(), self.commit_block(p)?);
        let mut adoption = self.commit_adoption(Meta::of(caller, invocation, request), recipe, end, literal, Some(id));
        adoption.transaction.block = block;
        self.transact(adoption)
    }

    /// A commit of `recipe`, which takes the head from the current state to `end`: a new node under the head.
    fn commit_adoption(
        &self,
        meta: Meta,
        recipe: Recipe,
        end: Snapshot,
        literal: String,
        preview: Option<u64>,
    ) -> Adoption {
        let order = self.order + 1;
        let event = format!("e{order}");
        let post = end.digest().to_owned();
        let revision = Revision {
            head: event.clone(),
            state: self.revision.state + 1,
            digest: post.clone(),
            ..self.revision.clone()
        };
        let depth = self.nodes[&self.head].depth + 1;
        // A partial undo stays inside the head's entry, with fewer of its moves applied (ADR-D01.15).
        let partial = match meta.row.as_str() {
            PARTIAL_UNDO_ROW => {
                self.inside(self.head).map(|(entry, applied)| (entry, applied.saturating_sub(recipe.primitive_count())))
            }
            _ => None,
        };
        let kept = Some(recipe.clone());
        let node = Node {
            parent: self.head,
            recipe: kept,
            twists: Vec::new(),
            exit: None,
            partial,
            full_witnessed: self.full_head_witnessed(),
            digest: post.clone(),
            depth,
        };
        let transaction = Transaction {
            kind: TransactionKind::Commit,
            event,
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal,
            pre: self.current.digest().to_owned(),
            post,
            revision,
            recipe: Value::Array(steps_json(&recipe, false)),
            orbits: self.locked_orbits().to_vec(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let change = Change::Head { before: self.head, after: order };
        Adoption {
            transaction,
            state: Some(end),
            protected: None,
            head: order,
            tree: Tree::Push { node: Some((order, node)), change },
            preview,
            side: Side::Stay,
        }
    }

    /// Steps 9 and 10: writes the action and adopts it only when the store answers that it is durable. From the write
    /// until the adoption ends, the layer holds the action as one whose fate is unknown, in read-only recovery
    /// (CT-KN5-05, L12 of the KN5 attack leads): a panic that unwinds out of the store's write leaves the action
    /// pending for [`CommandLayer::restart`], which settles it from the store's answer as after an unknown fate, and
    /// a panic in the adoption leaves the layer read-only until the session is reopened from its store. Every live
    /// write goes through here, so [`CommandLayer::may_write`] stands before it.
    fn transact(&mut self, mut adoption: Adoption) -> Result<(Option<u64>, Status), Error> {
        self.may_write(&adoption)?;
        adoption.transaction.blocks = self.parts_to_keep(&adoption.transaction);
        let unfinished = Error::new(code::COMMIT_FATE, "an action's write or adoption did not finish");
        let before = self.recovery.replace(unfinished);
        self.begin_note(&adoption);
        let pending = self.limbo.insert(adoption);
        match self.store.transact(&pending.transaction) {
            Fate::Durable => {
                let adoption = self.limbo.take().expect("the action being written");
                let (receipt, step) = self.adopt(adoption);
                self.recovery = before;
                self.write_note();
                if step.is_some() {
                    self.desk.live = step;
                }
                Ok((receipt.job, receipt.status))
            }
            Fate::RolledBack(error) => {
                self.limbo = None;
                self.recovery = before;
                Ok((None, Status::Failed(error)))
            }
            Fate::Unknown => {
                self.recovery = Some(Error::new(code::COMMIT_FATE, "the store cannot say whether the action landed"));
                self.generation += 1;
                Ok((None, Status::UnknownOutcome))
            }
        }
    }

    /// The guards of every live write, whatever row or route it comes from, before anything is written (K2's package
    /// C2; draft). A record under a reserved prefix is written by the row that owns the prefix alone
    /// ([`reserved_name`]); an undo or a redo writes what its action wrote before. And while a change of the
    /// customisations is not in force, no other action drops the entry of the layout history that is its way back.
    fn may_write(&self, adoption: &Adoption) -> Result<(), Error> {
        let transaction = &adoption.transaction;
        let writes = || transaction.record.iter().chain(&transaction.records).map(|write| &write.name);
        if matches!(transaction.kind, TransactionKind::Record | TransactionKind::Workspace | TransactionKind::Branch) {
            for name in writes().filter(|name| !owns_name(transaction, name)) {
                reserved_name(name)?;
            }
        }
        let Some(action) = self.desk.way_back() else { return Ok(()) };
        let dropped = match adoption.tree {
            Tree::LayoutPush(_) => self.layout_redo.contains(&action),
            _ if transaction.ends(&self.table).contains(&History::Layout) => {
                let cut = transaction.writes();
                let stacks = [&self.layout_undo, &self.layout_redo];
                stacks.into_iter().any(|stack| cut_stack(&self.changes, stack, &cut).contains(&action))
            }
            _ => false,
        };
        if dropped {
            self.desk.ready(None)?;
            // A confirmed replacement starts a new history branch. A served
            // completion cannot supersede a protected settings step.
            if !matches!(customisation::change_in(transaction), Ok(Some(c)) if c.base != c.next) {
                return Err(Error::new(code::REVISION_CHANGED, customisation::BEHIND));
            }
        }
        Ok(())
    }

    /// The part blocks a record write, a workspace row's completion or a word's commit keeps (CT-BND-27; draft): those
    /// the host's reader holds for the blocks the action writes ([`Provenance::parts`]), behind the blocks that the
    /// session keeps too, that the session does not keep yet, in the order of their digests. An undo or redo writes
    /// values whose parts were kept when they were first written.
    fn parts_to_keep(&self, transaction: &Transaction) -> Vec<String> {
        if matches!(transaction.kind, TransactionKind::Undo | TransactionKind::Redo) {
            return Vec::new();
        }
        let written = transaction.record.iter().chain(&transaction.records).filter_map(|write| write.value.as_ref());
        let written = written.map(|value| &value.provenance).chain(&transaction.block);
        let mut new = self.parts_of(&written.map(String::as_str).collect::<Vec<_>>());
        for block in &transaction.blocks {
            new.entry(sha256_hex(block.as_bytes())).or_insert_with(|| block.clone());
        }
        new.retain(|digest, _| !self.blocks.contains_key(digest));
        new.into_values().collect()
    }

    /// Takes what a durable action writes, also as the undo or redo of a write: each record's version advances and never
    /// goes back (KN0.8). A thing of another solve keeps the version that it has there.
    pub(crate) fn adopt_records(&mut self, transaction: &Transaction) {
        let brought = things::Index::of(transaction);
        for RecordWrite { name, value } in transaction.record.iter().chain(&transaction.records) {
            let record = self.records.entry(name.clone()).or_default();
            record.version = brought.as_ref().and_then(|index| index.version(name)).unwrap_or(record.version + 1);
            let before = std::mem::replace(&mut record.value, value.clone().map(Arc::new));
            if let Some(value) = record.value.as_ref().filter(|_| name.starts_with(MACRO_PREFIX)) {
                self.macro_versions.insert((name.clone(), record.version), value.clone());
            }
            let words = before.and_then(|before| solve_record::read(name, &before));
            self.completion.earlier.extend(words.map(|words| (name.clone(), words)));
        }
        self.adopt_origins(transaction, brought.as_ref());
    }

    /// Step 10: applies a durable action, stores its durable receipt and returns it. Only an action that moves the
    /// puzzle ends the pending preview (committed when it is the one committed, discarded otherwise) and cancels the
    /// jobs on the replaced revision, except file jobs (KN5.18).
    fn adopt(&mut self, adoption: Adoption) -> (Receipt, Option<OverlayStep>) {
        let Adoption { transaction, state, protected, head, tree, preview, side } = adoption;
        let moved = state.is_some() || !matches!(side, Side::Stay);
        let jumble = self.jumbled.is_some();
        match side {
            Side::Stay => {}
            Side::On(jumbled) => self.jumbled = Some(jumbled),
            Side::Off => self.jumbled = None,
        }
        let crossed = jumble != self.jumbled.is_some();
        if let Some(state) = state {
            self.current = state;
        }
        if let Some(protected) = protected {
            self.protected = protected;
        }
        self.revision = transaction.revision.clone();
        self.order = transaction.order;
        self.head = head;
        // The action each durable invocation took, for a recording's `action` and a playback's map (LI.9, EV4.18).
        self.rec.took.insert((transaction.caller.scope(), transaction.command.clone()), transaction.order);
        self.adopt_records(&transaction);
        self.follow_locks(&transaction);
        // The solver's own `workspace.set` keeps its value for the one-key commit (ADR-D01.12): a value a job's
        // completion, a recording or a work sheet load wrote is not the solver's own macro until they keep it.
        if let (TransactionKind::Record, Caller::Shell, Some(RecordWrite { name, value: Some(value) })) =
            (transaction.kind, &transaction.caller, &transaction.record)
        {
            if transaction.row == RECORD_ROW {
                self.kept.insert((name.clone(), digest(&value.to_json())));
            }
        }
        // The part blocks it keeps stay for the session, an undo's included (CT-BND-27).
        if !transaction.blocks.is_empty() {
            let kept = Arc::make_mut(&mut self.blocks);
            for block in &transaction.blocks {
                kept.entry(sha256_hex(block.as_bytes())).or_insert_with(|| block.clone());
            }
        }
        // No undo reaches a workspace completion of a row whose undo class is `none`, so an undo or redo of an earlier
        // write of one of its records would write over it. The actions that wrote one leave the stacks (draft), and the
        // cut runs on beneath them ([`cut_stack`]). An undoable completion, and an undo or redo of one, keep them: the
        // stack inverts them in order.
        //
        // No history holds another's steps (ADR-D01.14), so a new step of one history cuts the others' actions that
        // wrote one of its records the same way: an undo there would write over the new step's write. Only a step of the
        // desk takes the older ones of the move history over instead ([`Transaction::ends`]).
        let mut cut = if self.unseen { BTreeSet::new() } else { transaction.writes() };
        if matches!(tree, Tree::DeskPush(_)) {
            self.take_over(&mut cut);
        }
        if !cut.is_empty() {
            for &history in transaction.ends(&self.table) {
                self.cut_history(history, &cut);
            }
        }
        self.adopt_filter_draft(&transaction);
        // A policy change, or its undo or redo.
        if let Some(policy) = transaction.policy {
            self.policy = policy;
        }
        // A change of the customisations, or its undo or redo ([`crate::customisation`]).
        let step = self.desk.follow(&transaction);
        self.follow_history(&transaction, &tree);
        let solve = self.completion.solve;
        self.follow_completion(&transaction, &tree);
        self.follow_lines(&transaction, &tree);
        let another = self.completion.solve != solve;
        self.beginnings += u64::from(another || crossed);
        // A picked piece is a choice of the solve in which it was picked.
        if another && self.selected_piece().is_some() {
            self.set_selected_piece(None).expect("clearing the selection is always valid");
        }
        self.follow_timer(&transaction);
        self.follow_hours(&transaction);
        self.follow_marks(&transaction);
        match tree {
            Tree::Push { node, change } => {
                for order in std::mem::take(&mut self.redo) {
                    let cut = self.changes.remove(&order);
                    self.lines.keep(order, cut);
                    self.writers.remove(&order);
                }
                if written(&change).next().is_some() {
                    self.writers.insert(transaction.order);
                }
                if let Some((key, node)) = node {
                    self.nodes.insert(key, node);
                }
                self.changes.insert(transaction.order, change);
                self.undo.push(transaction.order);
            }
            Tree::Undo => {
                if let Some(order) = self.undo.pop() {
                    self.redo.push(order);
                }
            }
            Tree::Redo => {
                if let Some(order) = self.redo.pop() {
                    self.undo.push(order);
                }
            }
            Tree::LayoutPush(change) => {
                for order in std::mem::take(&mut self.layout_redo) {
                    self.changes.remove(&order);
                }
                self.changes.insert(transaction.order, change);
                self.layout_undo.push(transaction.order);
            }
            Tree::LayoutUndo => {
                if let Some(order) = self.layout_undo.pop() {
                    self.layout_redo.push(order);
                }
            }
            Tree::LayoutRedo => {
                if let Some(order) = self.layout_redo.pop() {
                    self.layout_undo.push(order);
                }
            }
            Tree::DeskPush(change) => {
                for order in std::mem::take(&mut self.desk_redo) {
                    self.changes.remove(&order);
                }
                self.changes.insert(transaction.order, change);
                self.desk_undo.push(transaction.order);
            }
            Tree::DeskUndo => {
                if let Some(order) = self.desk_undo.pop() {
                    self.desk_redo.push(order);
                }
            }
            Tree::DeskRedo => {
                if let Some(order) = self.desk_redo.pop() {
                    self.desk_undo.push(order);
                }
            }
            Tree::None => {}
        }
        self.follow_draft(&transaction);
        // A rollback's step, for the replay's check of the next one and LI.30's lookup (ADR-D01.15; R2-5).
        self.last_step = None;
        if transaction.row == ROLLBACK_ROW {
            let scope = transaction.caller.scope();
            if let Some((gesture, step, of)) = rollback_step(&transaction.command) {
                self.gestures.entry((scope.clone(), gesture.to_owned())).or_insert(of);
                let (gesture, kind, epoch) = (gesture.to_owned(), transaction.kind, transaction.revision.epoch);
                self.last_step = Some(StepAt { gesture, step, of, kind, epoch });
            }
            self.step_ids.insert((scope, transaction.command.clone()));
        }
        let receipt = transaction.receipt();
        let key = (transaction.caller.scope(), transaction.command.clone());
        self.lost.remove(&key);
        let record = Record { request: transaction.request.clone(), receipt: receipt.clone(), durable: true };
        self.receipts.insert(key, record);
        if self.completion.solve != solve {
            // Another solve, also when it begins at the same state: no run stands on into it.
            for job in std::mem::take(&mut self.stood) {
                self.end_running(job);
            }
        }
        match moved {
            true => self.end_revision(preview),
            false => self.end_outdated(),
        }
        self.generation += 1;
        (receipt, step)
    }

    /// Gives the desk's history the actions on the move history's undo stack that wrote what a new step of the desk
    /// writes. Only an older journal has such actions there. Left where they are, an undo of one would write over the new
    /// step, and cut off, the solver could take them back no more: so they go beneath the new step, which is on top of
    /// them already. An action that wrote several records takes the other writers of these with it, above it and beneath
    /// it, since each of them finds what the one before it wrote. `names` then has the names of all that went over, so
    /// that what the move history could still repeat of them is cut off, as every new step cuts off a redo. What made a
    /// practice copy stays where it is: no step reaches it ([`CommandLayer::settle_practice_start`]).
    fn take_over(&mut self, names: &mut BTreeSet<String>) {
        let [mut older, _] = self.written_moves();
        if !older.iter().any(|order| written(&self.changes[order]).any(|name| names.contains(name))) {
            return;
        }
        let start = self.practice_start();
        older.retain(|order| !start.contains(order));
        let mut taken = BTreeSet::new();
        loop {
            let before = taken.len();
            for order in &older {
                let Some(change) = self.changes.get(order).filter(|_| !taken.contains(order)) else { continue };
                if written(change).any(|name| names.contains(name)) {
                    names.extend(written(change).map(str::to_owned));
                    taken.insert(*order);
                }
            }
            if taken.len() == before {
                break;
            }
        }
        if taken.is_empty() {
            return;
        }
        for order in &taken {
            self.completion.leave_line(*order);
            self.ledger.take_over(*order);
            self.writers.remove(order);
        }
        self.undo.retain(|order| !taken.contains(order));
        self.desk_undo.extend(taken);
        self.desk_undo.sort_unstable();
    }

    /// The [`writers`](Self::writers) on the undo stack of the move history and those on its redo stack, each in the order
    /// of the stack. What can be repeated was made after all that can be undone.
    fn written_moves(&self) -> [Vec<u64>; 2] {
        let head = self.undo.last().copied().unwrap_or(0);
        [self.writers.range(..=head).copied().collect(), self.writers.range(head + 1..).rev().copied().collect()]
    }

    /// Drops the actions of `history`'s stacks that a write of `cut` reaches ([`cut_stack`]), with their changes.
    fn cut_history(&mut self, history: History, cut: &BTreeSet<String>) {
        let moves = self.written_moves();
        let (undo, redo) = match history {
            History::Moves => (&mut self.undo, &mut self.redo),
            History::Layout => (&mut self.layout_undo, &mut self.layout_redo),
            History::Desk => (&mut self.desk_undo, &mut self.desk_redo),
        };
        let [writing_undo, writing_redo] = match history {
            History::Moves => [&moves[0], &moves[1]],
            _ => [&*undo, &*redo],
        };
        let mut dropped = cut_stack(&self.changes, writing_undo, cut);
        dropped.extend(cut_stack(&self.changes, writing_redo, cut));
        if dropped.is_empty() {
            return;
        }
        undo.retain(|order| !dropped.contains(order));
        redo.retain(|order| !dropped.contains(order));
        for order in dropped {
            self.ledger.end(history, order, "overwritten", self.order);
            self.changes.remove(&order);
            self.writers.remove(&order);
        }
    }

    /// Ends what read the state an action replaced: the pending preview, and every job but file jobs (KN5.18) and the ones
    /// that stood at a limit of theirs in this solve and mode ([`CommandLayer::let_stand`]).
    fn end_revision(&mut self, committed: Option<u64>) {
        self.last_seen = None;
        let state = match &self.slot {
            Some(p) if committed == Some(p.id) => PreviewState::Committed,
            _ => PreviewState::Discarded,
        };
        self.end_slot(state);
        let mut keep = VecDeque::new();
        for job in std::mem::take(&mut self.jobs) {
            // A document job reads documents and files, not the replaced state, so it finishes too (LP4-14). A check of
            // macros reads them and the model alone ([`compare`]).
            if matches!(&job.kind, JobKind::Program(program) if program.kind == Kind::File)
                || matches!(&job.kind, JobKind::Document { .. } | JobKind::Macros(_))
            {
                keep.push_back(job);
                continue;
            }
            if job.previews() {
                self.note_end(&job, PreviewState::Discarded);
            }
            self.drop_pending_filter_job(job.id);
            self.settle_job(&job, Status::Cancelled(CancelReason::ReplacedRevision));
        }
        self.jobs = keep;
        // A comparison analysed the state this action replaced (LB7.2: a stored result never stands in for a fresh
        // one), and a repair list speaks only of the input it read (JI.12).
        self.comparison = None;
        self.repairs.clear();
        let now = &self.revision;
        let over = self.running.iter().filter(|(id, program)| {
            let then = &program.revision;
            let stands = self.stood.contains(id) && (&then.identity, then.mode) == (&now.identity, now.mode);
            program.kind != Kind::File && !stands
        });
        for job in over.map(|(&id, _)| id).collect::<Vec<_>>() {
            self.end_running(job);
        }
    }

    /// Ends running program job `job`, which read a revision that an action replaced.
    fn end_running(&mut self, job: u64) {
        let Some(program) = self.running.remove(&job) else { return };
        self.drop_pending_filter_job(job);
        let key = (program.caller.scope(), program.command);
        self.settle(&key, Status::Cancelled(CancelReason::ReplacedRevision));
    }

    // ----- twist.apply -----

    /// `twist.apply` (A6; ONE.46, ONE.78): a live twist, committed at once with no preview, under the protection in
    /// force at the current revision. Before the token is spent, the arguments must form KN3.7's binding
    /// (`KN2:input.rotation_request_malformed`), which must resolve against the pinned menu (`KN2:input.*`, KN3.8: a free
    /// binding is `menu_binding_mismatch`, as is a menu pin other than the pinned menu's; a direct rotation off the menu
    /// is `twist_off_menu`), and the item must be a retained one (`KN5:input.menu_word_needs_jumble_on` for a jumble
    /// item, JI.35) that moves a piece (`KN2:input.recipe_shape` for the identity). Then the commit steps run: the token
    /// (step 3), the commit lane (step 4), its binding to this invocation and to the state and protection revisions
    /// (step 5 and LI.6: `KN5:stale.revision_changed`), the head hash (step 7), the kernel's derivation under the
    /// policy in force (step 8: `KN2:protection.orbit_would_move`), the durable transaction with its rotation record
    /// (step 9) and the adoption (step 10, LI.32). A refusal changes nothing.
    fn twist(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(twists) = &self.twists else {
            return refused(code::ROW_NOT_BUILT, format!("`{TWIST_ROW}` needs the host's pinned twist menu"));
        };
        let binding = twist::binding(&invocation.args)?;
        let resolution = rotation::resolve(&twists.context, Some(&*twists.menu), &binding)?;
        // With Jumble on, the mode check after the token refuses the row (LG2.8), so the item's level is judged only
        // with Jumble off.
        let word = match self.jumbled {
            Some(_) => None,
            None => Some(rotation::retained_word(&twists.context, &resolution)?),
        };
        if word.as_ref().is_some_and(Vec::is_empty) {
            return refused(c600_kernel::codes::RECIPE_SHAPE, "the menu's identity item moves no piece");
        }
        let recipe = word.map(|word| self.kernel.word(&word)).transpose()?;
        let token = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&token, invocation)?;
        self.retained_mode()?;
        let recipe = recipe.expect("with Jumble off, the item's retained word is a recipe");
        if token.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if self.current.digest() != self.nodes[&self.head].digest {
            return refused(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        let derived = self.turned(&self.current, &recipe, &self.locks())?.free()?;
        let meta = Meta::of(caller, invocation, request);
        let mut adoption = self.commit_adoption(meta, recipe, derived.state, derived.word, None);
        adoption.transaction.rotation = Some(resolution.to_json());
        self.transact(adoption)
    }

    // ----- session.undo.partial -----

    /// `session.undo.partial {entry, move, token}` (ADR-D01.15; draft): steps back inside the head's journal entry
    /// `entry`, a commit or a partial undo of one, so that its first `move` literal moves stay applied. The move must be
    /// one of the entry's applied moves (`KN5:stale.undo_superseded` otherwise, as for an undo with no eligible target).
    /// It is a commit with no preview whose token binds the state and protection revisions (LI.6), and its recipe is
    /// one word, the inverses of the undone moves, last first. The commit steps run as `twist.apply`'s do: the token,
    /// the commit lane, the binding, Jumble off, the revisions, the head hash, the kernel's derivation under the
    /// protected set and the policy in force (`KN2:protection.orbit_would_move`), the durable transaction and the
    /// adoption. It journals as a retained move (FP.31) whose row and request name the entry and the move, and
    /// `session.undo` undoes it as any commit; nothing earlier is rewritten. A partial undo of every move reaches the
    /// entry's recorded start. A scramble is undone only as a whole ([`scramble`]), so no move of it is a target.
    fn partial_undo(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (Some(entry), Some(keep)) = (nat(invocation.args.get("entry")), nat(invocation.args.get("move"))) else {
            return refused(code::ARGUMENT_FORM, "`entry` is an action number and `move` a natural number");
        };
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        self.retained_mode()?;
        // The target before the bound revisions, so a raced press is `undo_superseded`, as an undo's hint is.
        let Some((_, applied)) = self.head_entry().filter(|&(inside, _)| inside == entry) else {
            return refused(code::UNDO_SUPERSEDED, format!("the head is not inside entry {entry}"));
        };
        self.may_undo_part(entry)?;
        let keep = usize::try_from(keep).unwrap_or(usize::MAX);
        if keep >= applied {
            return refused(code::UNDO_SUPERSEDED, "the move is not an applied move of the entry");
        }
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if self.current.digest() != self.nodes[&self.head].digest {
            return refused(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        let recipe = self.partial_recipe(entry, applied, keep)?;
        let derived = self.turned(&self.current, &recipe, &self.locks())?.free()?;
        if keep == 0 && derived.state.digest() != self.nodes[&self.nodes[&entry].parent].digest {
            return refused(code::STATE_HASH_MISMATCH, "the partial undo does not reach the entry's recorded start");
        }
        if self.timer_open() && self.solve_inside(entry, keep) != self.completion.solve {
            self.pause_timer()?;
        }
        let meta = Meta::of(caller, invocation, request);
        let adoption = self.commit_adoption(meta, recipe, derived.state, derived.word, None);
        self.transact(adoption)
    }

    // ----- session.undo and session.redo -----

    /// The recipe from the head to node `to`: the inverses of the nodes up to their common ancestor, then the nodes
    /// down to `to` (M6's move tree).
    fn path(&self, to: u64) -> Result<Recipe, Error> {
        let (mut a, mut b) = (self.head, to);
        let (mut up, mut down) = (Vec::new(), Vec::new());
        while self.nodes[&a].depth > self.nodes[&b].depth {
            up.push(a);
            a = self.nodes[&a].parent;
        }
        while self.nodes[&b].depth > self.nodes[&a].depth {
            down.push(b);
            b = self.nodes[&b].parent;
        }
        while a != b {
            up.push(a);
            a = self.nodes[&a].parent;
            down.push(b);
            b = self.nodes[&b].parent;
        }
        // Every node but the start is a commit, a crossing or a pose move, and only a commit holds a retained recipe.
        let recipe = |node: &u64| {
            let detail = "the path crosses a node that holds no retained recipe";
            self.nodes[node].recipe.as_ref().ok_or_else(|| Error::new(code::STATE_HASH_MISMATCH, detail))
        };
        let mut steps = Vec::new();
        for node in &up {
            steps.extend(steps_json(recipe(node)?, true));
        }
        for node in down.iter().rev() {
            steps.extend(steps_json(recipe(node)?, false));
        }
        Ok(self.kernel.recipe(&Value::Array(steps))?)
    }

    /// The state at node `to`, derived from the current state along the path under `locks` (LI.26's normal permission
    /// path); it must reach the node's recorded digest. Returns the state and the path's literal digest.
    fn walk(&self, to: u64, locks: &Locks) -> Result<(Snapshot, String), Error> {
        if self.state_digest() != self.nodes[&self.head].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"));
        }
        if to == self.head {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head is the action's target already"));
        }
        let recipe = self.path(to)?;
        let derived = self.turned(&self.current, &recipe, locks)?.free()?;
        if derived.state.digest() != self.nodes[&to].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the path does not reach the action's recorded state"));
        }
        Ok((derived.state, derived.word))
    }

    /// Whether going from the protected set in force to `to` releases an orbit.
    fn releases(&self, to: &[usize]) -> bool {
        self.locked_orbits().iter().any(|orbit| !to.contains(orbit))
    }

    /// An undo or redo of the action on top of its stack, through the original permission path: a head change derives
    /// its path under `locks`, and a protection change that releases an orbit needs `confirm` (LI.26). A pose
    /// move's undo applies the exact inverse of its twist and its redo the twist again; an exit's undo returns to the
    /// poses before it and its redo checks A5's label checkpoint again (JI.27; draft).
    ///
    /// A step of the layout history ([`History::Layout`]) inverts or repeats a workspace completion's records, as a
    /// workspace inverse; it is journaled as an undo or redo whose row is `layout.undo` or `layout.redo` (ADR-D01.14). A
    /// step of the desk's history does so too, under `desk.undo` or `desk.redo`.
    fn plan_step(&self, meta: Meta, history: History, direction: Direction, locks: &Locks) -> Result<Adoption, Error> {
        let (kind, tree) = match (history, direction) {
            (History::Moves, Direction::Undo) => (TransactionKind::Undo, Tree::Undo),
            (History::Moves, Direction::Redo) => (TransactionKind::Redo, Tree::Redo),
            (History::Layout, Direction::Undo) => (TransactionKind::Undo, Tree::LayoutUndo),
            (History::Layout, Direction::Redo) => (TransactionKind::Redo, Tree::LayoutRedo),
            (History::Desk, Direction::Undo) => (TransactionKind::Undo, Tree::DeskUndo),
            (History::Desk, Direction::Redo) => (TransactionKind::Redo, Tree::DeskRedo),
        };
        let Some(&target) = self.stack(history, direction).last() else {
            return Err(Error::new(code::UNDO_SUPERSEDED, "no eligible target"));
        };
        let change = self.changes.get(&target).expect("a stacked action keeps its change").clone();
        let order = self.order + 1;
        let digest = self.state_digest().to_owned();
        let mut transaction = Transaction {
            kind,
            event: format!("e{order}"),
            order,
            target: Some(target),
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision: self.revision.clone(),
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let side = Side::Stay;
        match change {
            Change::Head { before, after } => {
                let to = if direction == Direction::Undo { before } else { after };
                let (state, literal) = self.walk(to, locks)?;
                transaction.literal = literal;
                transaction.post = state.digest().to_owned();
                transaction.revision.head = format!("e{to}");
                transaction.revision.state += 1;
                transaction.revision.digest = state.digest().to_owned();
                Ok(Adoption { transaction, state: Some(state), protected: None, head: to, tree, preview: None, side })
            }
            Change::Protection { before, after } => {
                let to = if direction == Direction::Undo { before } else { after };
                if !meta.confirm && self.releases(&to) {
                    return Err(Error::new(
                        code::CONFIRMATION_REQUIRED,
                        "releasing a protected orbit needs confirmation",
                    ));
                }
                let orbits: Vec<i64> = to.iter().map(|&orbit| orbit as i64).collect();
                let set = self.kernel.protected_set(&orbits)?;
                transaction.orbits = to;
                transaction.revision.workspace += 1;
                transaction.revision.protection += 1;
                let protected = Some(set);
                Ok(Adoption { transaction, state: None, protected, head: self.head, tree, preview: None, side })
            }
            // The way back to the step before a move to another one, or the way there again, under the locks that are
            // closed now, also at a replay: no older build wrote such an action.
            Change::Branch { before, after } => {
                self.step_branch(transaction, if direction == Direction::Undo { before } else { after }, tree)
            }
            // A workspace inverse: the record takes its value before or after the write again, and its version and the
            // workspace revision advance (KN5.20, LI.26).
            Change::Record { name, before, after, .. } => {
                let to = if direction == Direction::Undo { before } else { after };
                transaction.record = Some(RecordWrite { name, value: to });
                transaction.revision.workspace += 1;
                Ok(Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side })
            }
            // A workspace completion's inverse: each of its records takes its value before or after the completion
            // again, as one action, and their versions and the workspace revision advance (KN5.20, LI.26; draft).
            Change::Records { before, after, .. } => {
                transaction.records = if direction == Direction::Undo { before } else { after };
                self.free(&transaction.writes())?;
                transaction.revision.workspace += 1;
                Ok(Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side })
            }
            // A workspace inverse: the policy before or after the change is in force again, and the workspace and
            // protection revisions advance, as for a protection change. Finding LD1's reading asks the change itself
            // for a confirmation, not its undo or redo.
            Change::Policy { before, after } => {
                let to = if direction == Direction::Undo { before } else { after };
                transaction.policy = Some(to);
                transaction.revision.workspace += 1;
                transaction.revision.protection += 1;
                Ok(Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side })
            }
            Change::Unseen => {
                transaction.policy = Some(self.policy);
                transaction.revision.workspace += 1;
                transaction.revision.protection += 1;
                Ok(Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side })
            }
            // An undo of a crossing returns to the exact Jumble off state before the entry (JI.29); a redo makes the
            // entry again from the same witness, under a pinned menu with the identity block the entry was made under,
            // and must reach the crossing's recorded poses and record (ONE.81, JI.27, FP.31).
            Change::Crossing { before, after, identity, record } => {
                let (from, to) = if direction == Direction::Undo { (after, before) } else { (before, after) };
                if self.head != from || self.state_digest() != self.nodes[&from].digest {
                    let detail = "the head hash differs from the head's recorded state";
                    return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                }
                let (mode, digest, side) = match direction {
                    Direction::Undo => {
                        // The retained state does not move while Jumble is on.
                        if self.current.digest() != self.nodes[&to].digest {
                            let detail = "the retained state is not the one the crossing entered from";
                            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                        }
                        (MODE, self.current.digest().to_owned(), Side::Off)
                    }
                    Direction::Redo => {
                        let Some(twists) = &self.twists else {
                            let detail = format!("`{JUMBLE_ON_ROW}` needs the host's pinned twist menu");
                            return Err(Error::new(code::ROW_NOT_BUILT, detail));
                        };
                        if twists.context.identity(Some(&*twists.menu)) != identity {
                            let detail = "the pinned twist menu is not the one the crossing was made under";
                            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
                        }
                        let entry = self.entry_at(twists, self.head, self.current.digest())?;
                        if entry.digest != self.nodes[&to].digest || entry.record != record {
                            let detail = "the witness does not reach the crossing's recorded poses and record";
                            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                        }
                        let digest = entry.digest.clone();
                        let jumbled = Jumbled { derived: entry.derived, digest: entry.digest };
                        (JUMBLE_ON_MODE, digest, Side::On(jumbled))
                    }
                };
                transaction.post = digest.clone();
                transaction.revision.mode = mode;
                transaction.revision.head = format!("e{to}");
                transaction.revision.state += 1;
                transaction.revision.digest = digest;
                Ok(Adoption { transaction, state: None, protected: None, head: to, tree, preview: None, side })
            }
            // A pose move or a word commit (JI.27; draft): an undo applies the exact inverses of the action's twists
            // in reverse order, a redo the twists again in order, derived from the head's value in one derivation
            // ([`CommandLayer::pose_word`]) when the menu holds every step; each must reach its target's recorded
            // poses. So one undo takes a whole word back and one redo applies it again. The literal is the steps'.
            Change::Pose { before, after } => {
                let (from, to) = if direction == Direction::Undo { (after, before) } else { (before, after) };
                if self.jumbled.is_none() || self.head != from || self.state_digest() != self.nodes[&from].digest {
                    let detail = "the head hash differs from the head's recorded state";
                    return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                }
                let Some(twists) = &self.twists else {
                    let detail = format!("`{JUMBLE_TWIST_ROW}` needs the host's pinned twist menu");
                    return Err(Error::new(code::ROW_NOT_BUILT, detail));
                };
                let word = &self.nodes[&after].twists;
                assert!(!word.is_empty(), "a pose action's node holds its twists");
                let steps = match direction {
                    Direction::Undo => word
                        .iter()
                        .rev()
                        .map(|twist| {
                            Twist::new(&twists.context, twist.grip, transpose(&twist.matrix)).map_err(|error| {
                                Error::new(code::STATE_HASH_MISMATCH, format!("the move's exact inverse: {error}"))
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    Direction::Redo => word.clone(),
                };
                let jumbled = if steps.iter().all(|step| twists.menu.contains(&twists.context, step)) {
                    self.pose_word(&steps)?
                } else {
                    // The menu holds no inverse to turn, so the judge turns the way back from the head without it.
                    let (poses, head) = (self.replayed_poses(to)?, self.jumbled.as_ref().expect("Jumble is on"));
                    let (context, base) = (&*twists.context, &head.derived.state().without_menu());
                    let end = End::At(poses.derived.state());
                    locks.judge(Motion::Turns { context, base, word: &steps, end })?.unless_free(locks::pieces_held)?;
                    poses
                };
                if jumbled.digest != self.nodes[&to].digest {
                    let detail = "the step does not reach the move's recorded poses";
                    return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                }
                transaction.literal = levels::word_digest(&steps);
                transaction.post = jumbled.digest.clone();
                transaction.revision.head = format!("e{to}");
                transaction.revision.state += 1;
                transaction.revision.digest = jumbled.digest.clone();
                let side = Side::On(jumbled);
                Ok(Adoption { transaction, state: None, protected: None, head: to, tree, preview: None, side })
            }
            // An undo of an exit returns to the exact poses before it, Jumble on, with the retained state the entry
            // left. A redo checks A5's label checkpoint again from the head's value, which must reach the exit's
            // recorded labels and record (JI.27; draft).
            Change::Exit { before, after, point } => {
                let (from, to) = if direction == Direction::Undo { (after, before) } else { (before, after) };
                if self.head != from || self.state_digest() != self.nodes[&from].digest {
                    let detail = "the head hash differs from the head's recorded state";
                    return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                }
                let ExitPoint { poses, retained, record, .. } = *point;
                let (mode, state, side) = match direction {
                    Direction::Undo => {
                        if poses.digest != self.nodes[&to].digest {
                            let detail = "the exit's poses are not the recorded poses before it";
                            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                        }
                        (JUMBLE_ON_MODE, retained, Side::On(poses))
                    }
                    Direction::Redo => {
                        let exit = self.exit_at_head()?;
                        if exit.state.digest() != self.nodes[&to].digest || !jumble::same_exit(&exit.record, &record) {
                            let detail = "the checkpoint does not reach the exit's recorded labels and record";
                            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
                        }
                        (MODE, exit.state, Side::Off)
                    }
                };
                let digest = self.nodes[&to].digest.clone();
                transaction.post = digest.clone();
                transaction.revision.mode = mode;
                transaction.revision.head = format!("e{to}");
                transaction.revision.state += 1;
                transaction.revision.digest = digest;
                let state = Some(state);
                Ok(Adoption { transaction, state, protected: None, head: to, tree, preview: None, side })
            }
        }
    }

    fn undo(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        history: History,
        direction: Direction,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(hint) = invocation.args.get("hint").and_then(ActionHint::from_json) else {
            return refused(code::ARGUMENT_FORM, "`hint` is an ActionHint");
        };
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        if binding.hint != Some(hint) {
            return refused(code::TOKEN_MISMATCH, "an undo or redo token binds its hint");
        }
        // The hint before the bound revisions, so a raced undo is `undo_superseded` (draft ruling 2).
        let stands = self.hint(history, direction);
        if stands != Some(hint) {
            if stands.is_none() && direction == Direction::Undo && self.is_practice() {
                return Err(self.nothing_to_undo());
            }
            return refused(code::UNDO_SUPERSEDED, "the hint's order or target changed");
        }
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if history == History::Moves {
            self.pause_before_steps(direction, 1, confirms(invocation))?;
        }
        if matches!((history, direction), (History::Moves, Direction::Undo))
            && self.opening_undo.as_ref().is_some_and(|gate| gate.target == hint.target)
        {
            return self.undo_opening(caller, invocation);
        }
        if history == History::Layout {
            self.overlay_steps(direction)?;
        }
        let adoption = self.plan_step(Meta::of(caller, invocation, request), history, direction, &self.locks())?;
        self.transact(adoption)
    }

    // ----- session.rollback -----

    /// `session.rollback {hint, token}` (ADR-D01.15; draft; the integrator's ruling of 22 November 2026): one solver
    /// action that rolls the move history back or forward to the state just after action `hint.target` (0: the
    /// session's start; [`CommandLayer::rollback_hint`]). It is k ordinary undo or redo steps of the move history, each
    /// its own transaction with its own admission and receipt under command `{gesture}#{i}/{k}`, where the gesture is
    /// the press's command ID, and with the gesture and step i of k in its arguments; so no journal kind or format
    /// changes, and every span has one encoding with no branch transition. The layer holds the writer for the whole
    /// gesture and stops at the first step that does not commit, reporting j of k ([`CommandLayer::rollback`]). A crash
    /// leaves a complete prefix of steps, which a retry finds by LI.30's lookup of the step command IDs
    /// ([`CommandLayer::rollback_steps`]); there is no all-or-nothing across a crash. Since each step ID carries k,
    /// "j of k" is durable: a reopen tells a cut gesture from a whole one by the step IDs alone (R2-5, owner, 23
    /// November 2026, decision 4.2). A gesture ID names one gesture: a press under an ID whose gesture has steps is
    /// refused with `command_id_reused`, whatever its k.
    ///
    /// The token binds the hint and the state and protection revisions as `session.undo`'s does; a raced hint is
    /// `undo_superseded` before the revisions are checked. Each step takes `session.undo`'s permission path under the
    /// protected set in force when it runs, and the press's `confirm` confirms every release in the span (LI.26). The
    /// press answers with the last landed step's receipt, a refusal when no step landed, or `unknown_outcome` when a
    /// step's fate is unknown.
    fn rollback_press(&mut self, caller: &Caller, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        // A press ends the report of the gesture before it, refused or not.
        if self.rollback.take().is_some() {
            self.generation += 1;
        }
        let Some(hint) = invocation.args.get("hint").and_then(ActionHint::from_json) else {
            return refused(code::ARGUMENT_FORM, "`hint` is an ActionHint");
        };
        if ["gesture", "step", "of"].iter().any(|name| invocation.args.get(name).is_some()) {
            return refused(code::ARGUMENT_FORM, "only the layer names a rollback's gesture and steps");
        }
        let gesture = invocation.command.as_str();
        if rollback_step(&format!("{gesture}#1/1")) != Some((gesture, 1, 1)) {
            return refused(code::ARGUMENT_FORM, "a rollback's command ID must name its gesture's steps");
        }
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        if binding.hint != Some(hint) {
            return refused(code::TOKEN_MISMATCH, "a rollback token binds its hint");
        }
        let Some((direction, of)) = self.span(hint.target).filter(|_| hint.order == self.order) else {
            return refused(code::UNDO_SUPERSEDED, "the hint's order or target changed");
        };
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        self.pause_before_steps(direction, of, confirms(invocation))?;
        if direction == Direction::Undo && self.opening_undo.is_some() {
            return self.undo_opening(caller, invocation);
        }
        let scope = caller.scope();
        let steps: Vec<Invocation> = (1..=of).map(|step| Self::rollback_invocation(invocation, step, of)).collect();
        let taken = |key: &Key| self.receipts.contains_key(key) || self.lost.contains_key(key);
        if steps.iter().any(|step| taken(&(scope.clone(), step.command.clone()))) {
            return refused(code::COMMAND_ID_REUSED, "a step of the gesture would reuse a command ID");
        }
        if self.gestures.contains_key(&(scope.clone(), invocation.command.clone())) {
            return refused(code::COMMAND_ID_REUSED, "the gesture ID names an earlier gesture's steps");
        }
        self.gestures.insert((scope.clone(), invocation.command.clone()), of);
        let span: Vec<_> = self.stack(History::Moves, direction).iter().rev().copied().collect();
        let (mut landed, mut last, mut stop) = (0, None, None);
        for (step, order) in steps.iter().zip(span) {
            let turned = self.told.done() + self.step_effort(order).turns;
            let request = self.request(caller, step, &[]);
            let meta = Meta::of(caller, step, &request);
            let planned = self.plan_step(meta, History::Moves, direction, &self.locks());
            let outcome = planned.and_then(|adoption| self.transact(adoption));
            let (job, status) = outcome.unwrap_or_else(|error| (None, Status::Refused(error)));
            let receipt =
                Receipt { command: step.command.clone(), request: request.clone(), job, status: status.clone() };
            let record = Record { request, receipt, durable: false };
            self.step_ids.insert((scope.clone(), step.command.clone()));
            self.receipts.entry((scope.clone(), step.command.clone())).or_insert(record);
            if !matches!(status, Status::Committed(_)) {
                stop = Some(status);
                break;
            }
            landed += 1;
            last = Some((job, status));
            self.told.reach(turned);
        }
        let gesture = invocation.command.clone();
        self.rollback = Some(Rollback { gesture, target: hint.target, direction, of, landed, stop: stop.clone() });
        self.generation += 1;
        match (stop, last) {
            (Some(Status::UnknownOutcome), _) => Ok((None, Status::UnknownOutcome)),
            (_, Some(answer)) => Ok(answer),
            (Some(Status::Refused(error)), None) => Err(error),
            (Some(status), None) => Ok((None, status)),
            (None, None) => refused(code::UNDO_SUPERSEDED, "no eligible target"),
        }
    }

    /// Step `step` of `of` of the rollback `invocation` presses: command `{gesture}#{step}/{of}` on the same row, with
    /// the press's arguments, the gesture, the step and the count in its arguments, and the press's token and epoch.
    fn rollback_invocation(invocation: &Invocation, step: u64, of: u64) -> Invocation {
        let mut args = invocation.args.as_object().cloned().unwrap_or_default();
        args.insert("gesture".to_owned(), Value::String(invocation.command.clone()));
        args.insert("step".to_owned(), Value::Int(step as i64));
        args.insert("of".to_owned(), Value::Int(of as i64));
        Invocation {
            command: format!("{}#{step}/{of}", invocation.command),
            row: ROLLBACK_ROW.to_owned(),
            args: Value::Object(args),
            token: invocation.token.clone(),
            epoch: invocation.epoch,
            budget: None,
        }
    }

    // ----- explore.set -----

    /// `explore.set {on}` (ADR-D01.39; draft): turns the explore state on or off and answers `accepted` with no job.
    /// It writes no journal action and takes no undo (ADR-D01.14). A run turns it only inside a command the solver
    /// invoked (ADR-D01.2's first route; `LG3:capability.not_granted` otherwise). While it is on, the commit rows are
    /// refused with [`code::COMMITS_PAUSED`] ([`CommandLayer::paused`]); the solver's own `explore.set` turns it off.
    /// The state may only pause commits, never enable them, so a run that turns it off while the solver's pause holds
    /// is refused with `LG3:capability.not_granted`; a run ends only a pause a run provided, and the solver's
    /// `explore.set {on: true}` makes a run's pause the solver's.
    fn set_explore(
        &mut self,
        caller: &Caller,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check_forms(row, args)?;
        let Some(&Value::Bool(on)) = args.get("on") else {
            return refused(code::ARGUMENT_FORM, "`on` is a Bool");
        };
        let by = match caller {
            Caller::Shell => Explorer::Solver,
            Caller::Runtime { run } => {
                if !self.inside_solver_command(run) {
                    let detail = format!("run `{run}` is not inside a command the solver invoked (ADR-D01.2)");
                    return refused(code::NOT_GRANTED, detail);
                }
                Explorer::Run
            }
        };
        let next = match (on, by, self.explore) {
            (true, Explorer::Solver, _) => Some(Explorer::Solver),
            (true, Explorer::Run, held) => held.or(Some(Explorer::Run)),
            (false, Explorer::Run, Some(Explorer::Solver)) => {
                let detail = "a run may not end the pause the solver set: the explore state never enables commits";
                return refused(code::NOT_GRANTED, format!("{detail} (ADR-D01.39)"));
            }
            (false, _, _) => None,
        };
        if self.explore != next {
            self.explore = next;
            self.generation += 1;
        }
        Ok((None, Status::Accepted))
    }

    // ----- protection.orbit.set -----

    /// A change of the protected set: the workspace and protection revisions advance, the state and the preview slot
    /// stay. A release needs `confirm` (LI.26).
    fn plan_orbits(&self, meta: Meta, set: ProtectedSet) -> Result<Adoption, Error> {
        let to = set.orbits().to_vec();
        if !meta.confirm && self.releases(&to) {
            return Err(Error::new(code::CONFIRMATION_REQUIRED, "releasing a protected orbit needs confirmation"));
        }
        let history = self.says(&meta);
        let order = self.order + 1;
        let digest = self.state_digest().to_owned();
        let mut revision = self.revision.clone();
        revision.workspace += 1;
        revision.protection += 1;
        let transaction = Transaction {
            kind: TransactionKind::Protection,
            event: format!("e{order}"),
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision,
            recipe: Value::Null,
            orbits: to.clone(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history,
        };
        let tree = Self::push(transaction.stands_in(&self.table), || Change::Protection {
            before: self.locked_orbits().to_vec(),
            after: to,
        });
        let (protected, side) = (Some(set), Side::Stay);
        Ok(Adoption { transaction, state: None, protected, head: self.head, tree, preview: None, side })
    }

    fn set_orbits(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let orbits = invocation.args.get("orbits").and_then(Value::as_array);
        let Some(orbits) = orbits.and_then(|orbits| orbits.iter().map(Value::as_i64).collect::<Option<Vec<_>>>())
        else {
            return refused(code::ARGUMENT_FORM, "`orbits` is a list of orbit numbers");
        };
        let set = self.kernel.protected_set(&orbits)?;
        let adoption = self.plan_orbits(Meta::of(caller, invocation, request), set)?;
        self.transact(adoption)
    }

    // ----- protection.policy.set -----

    /// A change of the protection policy (draft): as for a protection change, the workspace and protection revisions
    /// advance, so a pending preview built under the old policy is stale (H-08: "invalidates any open preview"), and
    /// the state and the preview slot stay. It stands in no history. A change in either direction needs
    /// the solver's confirmed press (finding LD1, the owner's reading of 18 November 2026; [`Self::set_policy`] checks
    /// it, as H-08 gives the row no `confirm` gate), and the transaction stores the confirmation. A reopen replays a
    /// stored change without checking it: a journal from before the reading stores none.
    fn plan_policy(&self, meta: Meta, policy: ProtectionMode) -> Adoption {
        let history = self.says(&meta);
        let order = self.order + 1;
        let digest = self.state_digest().to_owned();
        let mut revision = self.revision.clone();
        revision.workspace += 1;
        revision.protection += 1;
        let transaction = Transaction {
            kind: TransactionKind::Policy,
            event: format!("e{order}"),
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: None,
            policy: Some(policy),
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history,
        };
        let tree = Self::push(transaction.stands_in(&self.table), || match self.unseen {
            true => Change::Unseen,
            false => Change::Policy { before: self.policy, after: policy },
        });
        Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side: Side::Stay }
    }

    fn set_policy(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let policy = invocation.args.get("policy").and_then(Value::as_str).and_then(policy_from_name);
        let Some(policy) = policy else {
            return refused(code::ARGUMENT_FORM, "`policy` is `net` or `strict`");
        };
        let meta = Meta::of(caller, invocation, request);
        if !meta.confirm {
            return refused(
                code::CONFIRMATION_REQUIRED,
                "a change of the protection policy needs the solver's confirmation",
            );
        }
        let adoption = self.plan_policy(meta, policy);
        self.transact(adoption)
    }

    /// A workspace row's job completion: one durable action that advances the workspace revision, writes the job's
    /// records and keeps the state, the preview slot and the jobs (KN5.23). A row whose undo class is `workspace`, a
    /// language-defined row or a stored one ([`Self::says`]), makes an undoable action, which `desk.undo` and
    /// `desk.redo` invert and repeat as a workspace inverse ([`Change::Records`]), when it writes a record: one that
    /// writes none changes nothing an undo could restore, so it takes no undo entry. No undo reaches the completion of
    /// a stored row whose undo class is `none` (draft).
    fn workspace_adoption(
        &self,
        meta: Meta,
        job: u64,
        writes: filter_writes::CheckedWrites,
        budget: Option<Budget>,
    ) -> Adoption {
        let (result, records) = writes.into_parts();
        let history = self.says(&meta).filter(|_| !records.is_empty());
        let order = self.order + 1;
        let digest = self.state_digest().to_owned();
        let mut revision = self.revision.clone();
        revision.workspace += 1;
        // A preview is judged by the locks that stood when it was built.
        let locks = locks::WRITERS.contains(&&*meta.row) && records.iter().any(|w| w.name.starts_with(locks::PREFIX));
        revision.protection += u64::from(locks);
        let transaction = Transaction {
            kind: TransactionKind::Workspace,
            event: format!("e{order}"),
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: false,
            job: Some(job),
            result: Some(result),
            record: None,
            policy: None,
            records,
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget,
            history,
        };
        let tree = Self::push(transaction.stands_in(&self.table), || {
            let value = |name: &str| self.record(name).cloned();
            let before = |write: &RecordWrite| RecordWrite { name: write.name.clone(), value: value(&write.name) };
            let (before, after) = (transaction.records.iter().map(before).collect(), transaction.records.clone());
            Change::Records { before, after, origins: self.origins_around(&transaction) }
        });
        Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side: Side::Stay }
    }

    /// What the transaction of an action that moves no piece says of where it stands ([`Transaction::stands_in`]).
    ///
    /// A stored one says what it said. A new one stands in the desk's history when its row's undo class is `workspace`,
    /// which is also that of every language-defined workspace row ([`Table::register_overlay`]; LG3.5, LB7.2, LP2's
    /// reading 18), and in none when it is `none`. It says so, unless it stands where the older builds put it: a change of
    /// the settings in the layout history (ADR-D01.14), what a commit row writes besides in the move history, and a
    /// completion that no build has undone in none.
    fn says(&self, meta: &Meta) -> Option<Stands> {
        if meta.row == things::ROW {
            return Some(Stands::Nowhere);
        }
        meta.stored.unwrap_or_else(|| match self.table.row(&meta.row) {
            Some(row) if row.kind != Kind::Workspace => None,
            Some(row) if row.undo == UndoClass::Layout => None,
            Some(row) if row.undo == UndoClass::None => {
                (class_before(&row.id) != Some(UndoClass::None)).then_some(Stands::Nowhere)
            }
            _ => Some(Stands::Desk),
        })
    }

    /// A new step of `history` that moves no piece, or an action that stands in none.
    fn push(history: Option<History>, change: impl FnOnce() -> Change) -> Tree {
        match history {
            Some(History::Moves) => Tree::Push { node: None, change: change() },
            Some(History::Layout) => Tree::LayoutPush(change()),
            Some(History::Desk) => Tree::DeskPush(change()),
            None => Tree::None,
        }
    }

    // ----- the customisations ([`crate::customisation`]) -----

    /// What tells this layer from every other one, for a host that keeps something that belongs to one opening of a
    /// session, whatever the session's name is. Compare it with [`std::sync::Arc::ptr_eq`].
    pub fn instance(&self) -> &std::sync::Arc<()> {
        &self.desk.instance
    }

    /// Says which overlay is in force, by the digest of its content: none while the customisations are not in use, as in
    /// safe mode. An unavailable file cannot release a protected history entry.
    pub fn set_overlay(&mut self, digest: Option<String>, behind: bool) {
        self.stands_in_force(digest.map(|digest| customisation::InForce::new(digest, behind, None)));
    }

    /// [`Self::set_overlay`] with the settings themselves, so that a step of them is found also where the solve arranged
    /// the window since ([`customisation::arranged`]).
    pub fn set_settings(&mut self, settings: Value, behind: bool) {
        self.stands_in_force(Some(customisation::InForce::new(digest(&settings), behind, Some(settings))));
    }

    fn stands_in_force(&mut self, now: Option<customisation::InForce>) {
        let same = match (&self.desk.overlay, &now) {
            (Some(before), Some(now)) => before.same(now),
            (before, now) => before.is_none() && now.is_none(),
        };
        if !same {
            self.desk.overlay = now;
            self.generation += 1;
        }
    }

    /// The stored arrangements that this solve's changes of the customisations led from and to.
    pub fn arrangements(&self) -> Vec<Value> {
        self.desk.arrangements()
    }

    /// Says which keys are in force, for the rows that write a set of keys to a file and check one: none while the
    /// customisations are not in use, as in safe mode.
    pub fn set_keys(&mut self, keys: Option<Arc<dyn customisation::KeysInForce>>) {
        let same = match (&self.keys, &keys) {
            (Some(held), Some(keys)) => Arc::ptr_eq(held, keys),
            (held, keys) => held.is_none() && keys.is_none(),
        };
        if !same {
            self.keys = keys;
            self.generation += 1;
        }
    }

    /// The `KeymapRevisionRef` of the solver's own keys as they are now, which `file.keymap.export` takes: `{"digest",
    /// "revision"}`. None while the customisations are not in use.
    pub fn keymap_reference(&self) -> Option<Value> {
        let keys = self.keys.as_ref()?;
        let revision = Value::Int(self.overlay_revision() as i64);
        Some(json::object([("digest", Value::String(digest(&keys.own()))), ("revision", revision)]))
    }

    /// How often the customisations' two records were written: a prepared change holds only until the next write.
    fn overlay_revision(&self) -> u64 {
        [OVERLAY_RECORD, LAYOUT_RECORD].iter().filter_map(|name| self.records.get(*name)).map(|r| r.version).sum()
    }

    /// Stages `change`, which the host planned from a script's `operations`, in the place of an earlier one. It writes
    /// nothing and grants nothing.
    pub fn stage_customisation(
        &mut self,
        operations: &[customisation::Operation],
        change: customisation::Change,
    ) -> Result<customisation::Staged, Error> {
        self.stage(customisation::Asked::Operations(operations), change)
    }

    /// Stages `change`, which the host planned from the set of keys in the file that `checked` names, in the place of an
    /// earlier one. The solver's press then carries it out as `file.keymap.apply`.
    pub fn stage_key_set(
        &mut self,
        checked: &crate::documents::CheckedFile,
        change: customisation::Change,
    ) -> Result<customisation::Staged, Error> {
        self.stage(customisation::Asked::Keys(checked), change)
    }

    fn stage(
        &mut self,
        asked: customisation::Asked<'_>,
        change: customisation::Change,
    ) -> Result<customisation::Staged, Error> {
        let place = customisation::Place {
            session: &self.revision.session,
            epoch: self.revision.epoch,
            revision: self.overlay_revision(),
        };
        let staged = self.desk.stage(asked, change, &place)?;
        self.generation += 1;
        if !self.table.row(staged.row).is_some_and(customisation::native) {
            self.desk.drop_staged();
            let detail = format!("an entry serves `{}`, so no prepared change uses it", staged.row);
            return Err(Error::new(code::OVERLAY_ROW_CONFLICT, detail));
        }
        Ok(staged)
    }

    /// Drops the staged change.
    pub fn drop_customisation(&mut self) {
        self.desk.drop_staged();
        self.generation += 1;
    }

    /// Takes the solver's approval of the staged change that `reference` names, for one invocation. The host calls it
    /// for the solver's own press alone; no row, run or recording reaches it.
    pub fn approve_customisation(&mut self, reference: &customisation::Reference) -> Result<(), Error> {
        self.desk.approve(reference)
    }

    /// Last event changing settings, independently of layout-only actions.
    pub fn settings_step(&self) -> Option<&OverlayStep> {
        self.desk.settings.as_ref()
    }

    /// Last event selecting a layout, including undo and redo.
    pub fn selection_step(&self) -> Option<&OverlayStep> {
        self.desk.selection.as_ref()
    }

    /// The latest selection, when it is one of a layout alone or its settings are known to have stood in the file: they
    /// do now, by the content digest that `now` finds for the step, or a later change was made from them. An unpublished
    /// selection is not owed.
    pub fn owed_selection(&self, now: impl Fn(&OverlayStep) -> String) -> Option<&OverlayStep> {
        self.selection_step().filter(|s| s.change.layout_only() || self.desk.continued(s) || s.to() == now(s))
    }

    /// Whether a step of this run waits for the host to take it.
    pub fn overlay_waits(&self) -> bool {
        self.desk.live.is_some()
    }

    /// Takes the last such step of this run, once it is durable, for the host to publish. A replayed step is none.
    pub fn take_overlay_step(&mut self) -> Option<OverlayStep> {
        self.desk.live.take()
    }

    /// One of the ten rows: the staged change that the solver approved, as one step of the layout history. A choice or a
    /// change of the arrangement stands in no history (ADR-D01.14; owner, 31 December 2026), whether the solver's hand
    /// made it or a prepared change did. A prepared change that sets the keys or the look as well is a change of the
    /// settings: it stays one step of the layout history, so that the solver can take it back.
    fn customise(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
        args: &BTreeMap<String, Value>,
        approved: Option<customisation::Reference>,
    ) -> Result<(Option<u64>, Status), Error> {
        if let Some(data) =
            args.get("layout").filter(|_| row.id == customisation::LAYOUT_SET_ROW).and_then(|v| v.get("hand1"))
        {
            self.commit_lane()?;
            let layout = &args["layout"];
            if args.len() != 1
                || layout.as_object().is_none_or(|o| o.len() != 1)
                || !hand_data(data)
                || *caller != Caller::Shell
            {
                return refused(code::ARGUMENT_FORM, "invalid hand layout");
            }
            let value = RecordValue { payload: data.clone(), provenance: HAND.into() };
            let record = RecordWrite { name: HAND.into(), value: Some(value) };
            let writes = self.checked_writes(&row.id, &digest(data), Cow::Owned(vec![record]))?;
            let job = self.next_job();
            let mut meta = Meta::of(caller, invocation, request);
            if !marked(data) {
                // A run that the window keeps stands where every arrangement stood before: its undo takes back what the
                // run wrote beside the solve too.
                meta.stored = Some(None);
            }
            let adoption = self.workspace_adoption(meta, job, writes, None);
            return self.transact(adoption);
        }
        forms::check(row, args, &self.revision)?;
        let place = customisation::Place {
            session: &self.revision.session,
            epoch: self.revision.epoch,
            revision: self.overlay_revision(),
        };
        let change = self.desk.admit(approved, row, args, &place)?;
        let record = customisation::record(&change);
        let result = digest(&change.to_payload());
        let writes = self.checked_writes(&row.id, &result, Cow::Owned(vec![record]))?;
        let job = self.next_job();
        let mut meta = Meta::of(caller, invocation, request);
        if change.sets() {
            // It stands where every change of the customisations stood before.
            meta.stored = Some(None);
        }
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.confirm = true;
        let answer = self.transact(adoption)?;
        if matches!(answer.1, Status::Completed(_)) {
            self.desk.drop_staged();
        }
        Ok(answer)
    }

    /// Whether the next step of the layout history may be taken: always when it does not change the customisations, and
    /// otherwise as the desk decides for every step of them.
    fn overlay_steps(&self, direction: Direction) -> Result<(), Error> {
        self.stack(History::Layout, direction).last().map_or(Ok(()), |action| self.desk.may_step(*action))
    }

    // ----- workspace.set -----

    /// `workspace.set` (M6's record write): writes `payload` with its provenance block under `record` as one durable
    /// action whose receipt is `completed(workspace)`. The host's provenance reader checks the block first (PS1.16); a
    /// block it refuses, a missing reader or a bad argument writes nothing. A name under `set/`, `grip/`, `macro/` or
    /// `overlay/` is a saved set's, the applied grip map's, the macro base's or the customisations' ([`crate::sets`],
    /// [`crate::grip`], [`crate::macros`], [`crate::customisation`]) and is refused with `KN5:input.argument_form`.
    fn write_record(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let args = &invocation.args;
        let text = |key: &str| args.get(key).and_then(Value::as_str);
        let (Some(name), Some(payload), Some(provenance)) = (text("record"), args.get("payload"), text("provenance"))
        else {
            return refused(code::ARGUMENT_FORM, "`record` and `provenance` are text");
        };
        reserved_name(name)?;
        let Some(reader) = &self.provenance else {
            return refused(code::ROW_NOT_BUILT, format!("`{RECORD_ROW}` needs the host's provenance reader"));
        };
        reader.check(provenance.as_bytes())?;
        let value = RecordValue { payload: payload.clone(), provenance: provenance.to_owned() };
        let adoption = self.plan_record(Meta::of(caller, invocation, request), name.to_owned(), value);
        self.transact(adoption)
    }

    /// A record write: the record's version and the workspace revision advance, and the state, the head, the preview
    /// slot and the jobs stay (KN5.18). It is undoable as a workspace inverse.
    fn plan_record(&self, meta: Meta, name: String, value: RecordValue) -> Adoption {
        let history = self.says(&meta);
        let order = self.order + 1;
        let digest = self.state_digest().to_owned();
        let mut revision = self.revision.clone();
        revision.workspace += 1;
        let before = self.record(&name).cloned();
        let transaction = Transaction {
            kind: TransactionKind::Record,
            event: format!("e{order}"),
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: Some(RecordWrite { name: name.clone(), value: Some(value.clone()) }),
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history,
        };
        let origins = self.origins_around(&transaction);
        let tree = Self::push(transaction.stands_in(&self.table), || Change::Record {
            name,
            before,
            after: Some(value),
            origins,
        });
        Adoption { transaction, state: None, protected: None, head: self.head, tree, preview: None, side: Side::Stay }
    }

    // ----- grip.rebind -----

    /// `grip.rebind` (EV4.8; [`crate::grip`]): replaces the applied grip-slot map with the transported map `map` from
    /// `anchor`, as one record write of `grip/map` whose receipt is `completed(workspace)`, undoable as a workspace
    /// inverse. Refused, writing nothing: a map or anchor of another form (`KN5:input.argument_form`), and an
    /// `expected_map` that is not the digest of the applied map ([`CommandLayer::slot_map_digest`];
    /// `KN5:stale.revision_changed`).
    fn rebind_grip(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let args = &invocation.args;
        let model = self.kernel.identity().model_id;
        let map = SlotMap::from_args(args.get("anchor"), args.get("map"), &model)?;
        if args.get("expected_map").and_then(Value::as_str) != Some(self.slot_map_digest().as_str()) {
            return refused(code::REVISION_CHANGED, "`expected_map` is not the digest of the applied grip map");
        }
        let value = RecordValue { payload: map.to_payload(), provenance: SLOT_MAP_PROVENANCE.to_owned() };
        let meta = Meta::of(caller, invocation, request);
        let adoption = self.plan_record(meta, SLOT_MAP_RECORD.to_owned(), value);
        self.transact(adoption)
    }

    /// The applied grip-slot map the solver's last rebind wrote, or `None` while the host's default map applies
    /// (EV4.8).
    pub fn slot_map(&self) -> Option<SlotMap> {
        self.record(SLOT_MAP_RECORD).and_then(|value| SlotMap::from_payload(&value.payload))
    }

    /// The digest `grip.rebind`'s `expected_map` must name: the applied map's ([`crate::grip::slot_map_digest`]).
    pub fn slot_map_digest(&self) -> String {
        slot_map_digest(self.record(SLOT_MAP_RECORD).map(|value| &value.payload))
    }

    // ----- macro.save -----

    /// `macro.save` (EV4.9; [`crate::macros`]): saves `word` under `name` in the macro base as one record write of
    /// `macro/<name>` whose receipt is `completed(workspace)`, undoable as a workspace inverse. A save under a name
    /// that holds a macro writes its next version. It neither selects, inserts nor executes the word, and it is
    /// allowed in either Jumble mode, since one base serves both puzzles. Refused, writing nothing, in this order:
    /// without `confirm: true` (H-08's `confirm` gate; `KN5:input.confirmation_required`), a name that is not text or
    /// is empty and a word of another form (`KN5:input.argument_form`), a recipe the kernel refuses (its error), and a
    /// menu word without a pinned twist menu (`KN5:input.row_not_built`).
    ///
    /// A stored word, `word: {"record": r}` (BND.32; draft): the record's letters, or a work sheet's complete
    /// operation ([`RecordValue::operation`]), saved as a Full word whose record keeps the stored word's provenance
    /// block, which the host's reader checks as `worksheet.save` checks a sheet's (PS1.16), and whose source pins the
    /// record's content digest ([`crate::macros::stored_source`]). Refused, writing nothing, also for: no reader
    /// (`KN5:input.row_not_built`), a record that is missing or holds no word (`KN2:input.named_object_invalid`), a
    /// block the reader refuses (its error) and letters the kernel refuses (its error).
    ///
    /// A phase of the draft, `word: {"record": "solving/draft/<phase>"}` (P4-04; draft), is saved as the turns it holds
    /// now, refused as a preview of it is ([`library`]). Entries of the history, `word: {"history": {"first", "last"}}`
    /// (draft), are saved as their turns with what their blocks and notes say of them ([`CommandLayer::entries_word`]).
    /// Turns of a scramble are saved in no form. An inline word's block is the host's own block of a word the
    /// solver wrote, or the one of the word that a run handed out ([`CommandLayer::run_handed_out`]).
    fn save_macro(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let meta = Meta::of(caller, invocation, request);
        if !meta.confirm {
            return refused(code::CONFIRMATION_REQUIRED, "`macro.save` saves only with `confirm: true`");
        }
        let args = &invocation.args;
        let Some(name) = args.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()) else {
            return refused(code::ARGUMENT_FORM, "a macro's name is a nonempty text");
        };
        let word = args.get("word").expect("the names check saw the word");
        let only = |key: &str| word.get(key).filter(|_| word.as_object().is_some_and(|o| o.len() == 1));
        let mut provenance = None;
        let mut source = word.clone();
        let (alphabet, identity, letters) = if let Some(recipe) = only("recipe") {
            let recipe = self.kernel.recipe(recipe)?;
            let letters = self.kernel.letters(&recipe)?.into_iter().map(i64::from).collect();
            (Alphabet::Full, self.kernel.identity(), letters)
        } else if let Some(letters) = only("menu") {
            let Some(twists) = &self.twists else {
                return refused(code::ROW_NOT_BUILT, "a menu word needs the host's pinned twist menu");
            };
            let codes = menu_codes(letters, twists.menu.items.len())?;
            (Alphabet::Menu, twists.context.identity(Some(&*twists.menu)), codes)
        } else if let Some(bounds) = only("history") {
            let saved = self.entries_macro(bounds)?;
            (provenance, source) = (Some(saved.provenance), saved.source);
            (Alphabet::Full, self.kernel.identity(), saved.letters)
        } else if let Some(phase) = only("record").and_then(Value::as_str).filter(|name| solving::phase(name)) {
            let saved = self.phase_macro(phase)?;
            (provenance, source) = (Some(saved.provenance), saved.source);
            (Alphabet::Full, self.kernel.identity(), saved.letters)
        } else if let Some(stored) = only("record").and_then(Value::as_str) {
            // BND.32: a macro of a stored word keeps the word's block.
            let Some(reader) = &self.provenance else {
                return refused(code::ROW_NOT_BUILT, "a macro of a stored word needs the host's provenance reader");
            };
            let Some(value) = self.records.get(stored).and_then(|record| record.value.as_ref()) else {
                return refused(code::NAMED_OBJECT_INVALID, "no such record");
            };
            let Some(letters) = value.operation() else {
                let detail = "the record holds neither a list of letters nor a work sheet";
                return refused(code::NAMED_OBJECT_INVALID, detail);
            };
            reader.check(value.provenance.as_bytes())?;
            self.kernel.word(&letters)?;
            provenance = Some(value.provenance.clone());
            source = crate::macros::stored_source(stored, &value.digest());
            (Alphabet::Full, self.kernel.identity(), letters)
        } else {
            let detail = "a macro's word is `{\"recipe\": [...]}`, `{\"menu\": [...]}`, `{\"record\": name}` or \
                          `{\"history\": {\"first\": entry, \"last\": entry}}`";
            return refused(code::ARGUMENT_FORM, detail);
        };
        if alphabet == Alphabet::Full {
            self.no_scramble(&letters)?;
        }
        let saved = Macro {
            name: name.to_owned(),
            alphabet,
            identity,
            length: letters.len() as u64,
            literal: crate::macros::literal_digest(alphabet, &letters),
            letters,
            start: self.state_digest().to_owned(),
            source,
            keys: alphabet.contracts(),
        };
        let made = || match alphabet {
            // A run's word that comes back as letters keeps its block (BND.32).
            Alphabet::Full => self.made_again(&saved.letters),
            Alphabet::Menu => None,
        };
        let provenance = provenance.or_else(made).unwrap_or_else(|| self.inline_macro_block());
        let value = RecordValue { payload: saved.to_payload(), provenance };
        let adoption = self.plan_record(meta, macro_record(name), value);
        self.transact(adoption)
    }

    /// The macro base (EV4.9): every macro the records hold, in name order, for both puzzles.
    pub fn macro_base(&self) -> Vec<Macro> {
        let records = self.records.iter().filter(|(name, _)| name.starts_with(MACRO_PREFIX));
        records.filter_map(|(_, record)| record.value.as_ref().and_then(|v| Macro::from_payload(&v.payload))).collect()
    }

    // ----- worksheet.save and worksheet.load -----

    /// `worksheet.save` (LB7.2; draft): saves the operation that the draft record `{"record": r}` holds as a work sheet
    /// under `name`. A record of letters becomes the Macro phase alone; a work sheet keeps its phases, roles and
    /// reference. The sheet keeps the draft record's provenance block, which the host's reader checks again (PS1.16).
    /// Its piece roles are placed at the head ([`CommandLayer::place`]), and it is written as one record write,
    /// undoable as a workspace inverse (LB7.2). Refused, writing nothing, in this order: no reader
    /// (`KN5:input.row_not_built`), Jumble on (`KN5:input.retained_tool_needs_jumble_off`), a draft of another form or
    /// a name that is not text, is empty or is under `set/` (`KN5:input.argument_form`; [`crate::sets`]), a draft
    /// record that is missing or holds neither letters nor a work sheet (`KN2:input.named_object_invalid`), and a block
    /// the reader refuses (its error).
    fn save_worksheet(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(reader) = &self.provenance else {
            return refused(code::ROW_NOT_BUILT, format!("`{WORKSHEET_SAVE_ROW}` needs the host's provenance reader"));
        };
        self.retained_mode()?;
        let args = &invocation.args;
        let draft = args.get("draft").and_then(Value::as_object).filter(|draft| draft.len() == 1);
        let source = draft.and_then(|draft| draft.get("record")).and_then(Value::as_str);
        let name = args.get("name").and_then(Value::as_str).filter(|name| !name.is_empty());
        let (Some(source), Some(name)) = (source, name) else {
            return refused(code::ARGUMENT_FORM, "a work sheet is saved from `{\"record\": name}` under a name");
        };
        reserved_name(name)?;
        let (sheet, value) = self.drafted(source)?;
        reader.check(value.provenance.as_bytes())?;
        let provenance = value.provenance.clone();
        let sheet = self.place(sheet, None)?;
        let value = RecordValue { payload: sheet.to_payload(), provenance };
        let adoption = self.plan_record(Meta::of(caller, invocation, request), name.to_owned(), value);
        self.transact(adoption)
    }

    /// `worksheet.load` (LB7.2, solving workflow section 4; draft): reuses the saved work sheet that `worksheet` names,
    /// `{"record": name, "version": n}` ([`WorksheetRef`], H-08's `WorksheetRevisionRef` in its draft form). Its piece
    /// roles are placed again and its position roles' occupants read again at the head, each keeping what it was at
    /// the save, so a piece that moved ([`Placement::moved`]) and a position whose occupant changed
    /// ([`Occupancy::changed`]) are shown, and the phases and roles are never retargeted (section 4.1; U1-057,
    /// U4-037). The sheet is written again as one
    /// record write, undoable as a workspace inverse. The write advances the record's version, so a preview that read
    /// the sheet goes stale (KN0.8; CT-LB2-03) and the reuse needs a fresh engine preview, with its fresh exact
    /// analysis (LB7.2). Refused, writing nothing, in this order: no reader (`KN5:input.row_not_built`), Jumble on
    /// (`KN5:input.retained_tool_needs_jumble_off`), a reference of another form (`KN5:input.argument_form`), a record
    /// that is missing or holds no value (`KN2:input.named_object_invalid`), a record at another version
    /// (`KN5:stale.revision_changed`), a record that holds no saved work sheet (`KN2:input.named_object_invalid`), a
    /// block the reader refuses (its error), and a name that is reserved, which a session from before that may hold
    /// (`KN5:input.argument_form`; [`reserved_name`]).
    fn load_worksheet(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(reader) = &self.provenance else {
            return refused(code::ROW_NOT_BUILT, format!("`{WORKSHEET_LOAD_ROW}` needs the host's provenance reader"));
        };
        self.retained_mode()?;
        let Some(named) = invocation.args.get("worksheet").and_then(WorksheetRef::from_json) else {
            return refused(code::ARGUMENT_FORM, "a work sheet is named `{\"record\": name, \"version\": n}`");
        };
        let (sheet, saved, value) = self.saved_sheet(&named)?;
        reader.check(value.provenance.as_bytes())?;
        let provenance = value.provenance.clone();
        let sheet = self.place(sheet, Some(&saved))?;
        let value = RecordValue { payload: sheet.to_payload(), provenance };
        let adoption = self.plan_record(Meta::of(caller, invocation, request), named.record, value);
        self.transact(adoption)
    }

    /// `sheet` with its piece roles placed at the head, where KN2.4's `positions` row finds each piece now, and its
    /// position roles' occupants read there ([`CommandLayer::occupants`]). A save (`saved` is `None`) places and reads
    /// them for the first time; a reuse keeps where each piece was, what each position held and the digest of the
    /// state they were saved at. Position roles stay on their positions.
    fn place(&self, sheet: Worksheet, saved: Option<&Resolution>) -> Result<Worksheet, Error> {
        let roles = sheet.pieces();
        let pieces: Vec<i64> = roles.iter().map(|(_, piece)| *piece).collect();
        let found = self.positions(&pieces)?;
        let digest = self.state_digest().to_owned();
        let placements = roles.into_iter().zip(found).enumerate().map(|(i, ((name, piece), found))| {
            let now = found.position.map(|position| position as i64);
            let saved = saved.map_or(now, |resolution| resolution.pieces[i].saved);
            Placement { name, piece, saved, now }
        });
        let held = sheet.positions();
        let at: Vec<i64> = held.iter().map(|(_, position)| *position).collect();
        let occupants = self.occupants(&at)?;
        let occupancies = held.into_iter().zip(occupants).enumerate().map(|(i, ((name, position), now))| {
            let saved = saved.map_or(now, |resolution| resolution.positions[i].saved);
            Occupancy { name, position, saved, now }
        });
        let resolution = Resolution {
            saved: saved.map_or_else(|| digest.clone(), |resolution| resolution.saved.clone()),
            now: digest,
            pieces: placements.collect(),
            positions: occupancies.collect(),
        };
        Ok(Worksheet { resolution: Some(resolution), ..sheet })
    }

    /// The sheet draft record `name` saves or compares as ([`Worksheet::from_draft`]), and the record's value. A record
    /// of letters names itself, at its version and content digest, as the sheet's macro version (solving workflow
    /// section 4.1; draft). Refused with `KN2:input.named_object_invalid` when the record is missing or holds neither
    /// letters nor a work sheet.
    fn drafted(&self, name: &str) -> Result<(Worksheet, &RecordValue), Error> {
        let record = self.records.get(name);
        let Some((version, value)) = record.and_then(|record| Some((record.version, record.value.as_ref()?))) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "no such record"));
        };
        let Some(mut sheet) = Worksheet::from_draft(&value.payload) else {
            let detail = "the record holds neither a list of letters nor a work sheet";
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        };
        if value.letters().is_some() {
            sheet.macro_version = Some(MacroVersion { record: name.to_owned(), version, digest: value.digest() });
        }
        Ok((sheet, value))
    }

    /// The saved work sheet that `named` names, its placements and its record's value. Refused in this order: a record
    /// that is missing or holds no value (`KN2:input.named_object_invalid`), a record at another version
    /// (`KN5:stale.revision_changed`) and a record that holds no saved work sheet (`KN2:input.named_object_invalid`).
    fn saved_sheet(&self, named: &WorksheetRef) -> Result<(Worksheet, Resolution, &RecordValue), Error> {
        let record = self.records.get(&named.record);
        let Some((version, value)) = record.and_then(|record| Some((record.version, record.value.as_ref()?))) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "no such record"));
        };
        if version != named.version {
            return Err(Error::new(code::REVISION_CHANGED, "the work sheet changed since it was named"));
        }
        let saved = Worksheet::from_payload(&value.payload).and_then(|sheet| Some((sheet.resolution.clone()?, sheet)));
        let Some((saved, sheet)) = saved else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "the record holds no saved work sheet"));
        };
        Ok((sheet, saved, value))
    }

    // ----- worksheet.compare -----

    /// The comparison that completed `worksheet.compare` job `job` made, while it is the newest one and no action has
    /// moved the state since (draft): the value its completion's result reference digests. A reopen keeps none.
    pub fn comparison(&self, job: u64) -> Option<&Value> {
        self.comparison.as_ref().filter(|(id, _)| *id == job).map(|(_, value)| value)
    }

    /// `worksheet.compare {worksheet, draft}` (LB7.2, LB2's work sheets; U2-065, U5-055, U6-040; draft): compares the
    /// saved work sheet that `worksheet` names, `{"record": name, "version": n}`, with the current work, a draft
    /// `{"record": name}` that holds letters or a sheet, and analyses the sheet's complete operation afresh. Admission
    /// queues a job on the exclusive lane; [`CommandLayer::run_jobs`] runs it at the head
    /// ([`CommandLayer::compare_now`]). Refused, queuing nothing, in this order: no reader (`KN5:input.row_not_built`),
    /// Jumble on (`KN5:input.retained_tool_needs_jumble_off`), arguments of another form (`KN5:input.argument_form`),
    /// the sheet's refusals ([`CommandLayer::saved_sheet`]), the draft's (`KN2:input.named_object_invalid`), the
    /// reader's refusal of the sheet's block in this session (KN5.26, in a solving session only, as at
    /// `operation.preview`: the analysis shows what a preview of its word would) and a held exclusive lane
    /// (`KN7:busy.lane_full`). The runtime may not invoke it.
    fn admit_compare(&mut self, caller: &Caller, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        let Some(reader) = &self.provenance else {
            return refused(
                code::ROW_NOT_BUILT,
                format!("`{WORKSHEET_COMPARE_ROW}` needs the host's provenance reader"),
            );
        };
        self.retained_mode()?;
        let args = &invocation.args;
        let named = args.get("worksheet").and_then(WorksheetRef::from_json);
        let draft = args.get("draft").and_then(Value::as_object).filter(|draft| draft.len() == 1);
        let draft = draft.and_then(|draft| draft.get("record")).and_then(Value::as_str);
        let (Some(named), Some(draft)) = (named, draft) else {
            let detail =
                "a work sheet `{\"record\": name, \"version\": n}` is compared with a draft `{\"record\": name}`";
            return refused(code::ARGUMENT_FORM, detail);
        };
        let (_, _, value) = self.saved_sheet(&named)?;
        self.drafted(draft)?;
        if self.profile == Profile::Solving {
            reader.admit_kept(value.provenance.as_bytes(), &self.blocks)?;
        }
        self.exclusive_free()?;
        let id = self.next_job();
        let kind = JobKind::Compare { sheet: named, draft: draft.to_owned() };
        let (command, scope) = (invocation.command.clone(), caller.scope());
        self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// Runs `worksheet.compare` job `id` and settles its receipt: `completed(query)` with the comparison's digest, kept
    /// as the newest comparison ([`CommandLayer::comparison`]), or failed with [`CommandLayer::compare_now`]'s error.
    fn build_comparison(&mut self, id: u64, key: &Key, sheet: &WorksheetRef, draft: &str) {
        let status = match self.compare_now(sheet, draft) {
            Ok(value) => {
                let result = ResultRef { job: Some(id), digest: digest(&value) };
                self.comparison = Some((id, value));
                let revision = self.revision.clone();
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result: Some(result) })
            }
            Err(error) => Status::Failed(error),
        };
        self.settle(key, status);
        self.generation += 1;
    }

    /// The comparison at the head (draft). The sheet and the draft are read again, so a write of the sheet since
    /// admission fails the job with `KN5:stale.revision_changed`, and Jumble on with its refusal. The value is
    /// `{"worksheet", "draft", "inputs", "resolution", "moved", "occupant_changed", "macro_version", "analysis"}`:
    /// - `worksheet` names the sheet as the job read it, `draft` the draft record with its version and content digest;
    /// - `inputs` compares the sheet's phases, roles, reference and macro version with the draft's ([`compare_inputs`]);
    /// - `resolution` places the sheet's piece roles and reads its position roles' occupants again at the head, as
    ///   `worksheet.load` would; `moved` names the piece roles whose piece is not where it was saved, and
    ///   `occupant_changed` the position roles whose position holds another occupant than at the save: shown, never
    ///   retargeted (section 4.1);
    /// - `macro_version` is the sheet's macro version (`saved`, `null` when it names none) and its `status`: `none`,
    ///   `current` (the record is at that version and holds that content), `changed` (otherwise) or `missing` (it
    ///   holds no value);
    /// - `analysis` is the fresh exact analysis of the sheet's complete operation from the head under the protection
    ///   and policy in force ([`CommandLayer::analyse`]). The sheet stores no result that could stand in for it
    ///   (LB7.2), and a comparison grants nothing: a reuse still needs `worksheet.load` and a fresh engine preview.
    fn compare_now(&self, named: &WorksheetRef, draft: &str) -> Result<Value, Error> {
        self.retained_mode()?;
        let (sheet, saved, _) = self.saved_sheet(named)?;
        let (work, value) = self.drafted(draft)?;
        let version = self.records.get(draft).map_or(0, |record| record.version);
        let current = json::object([
            ("record", Value::String(draft.to_owned())),
            ("version", Value::Int(version as i64)),
            ("digest", Value::String(value.digest())),
        ]);
        let inputs = compare_inputs(&sheet, &work);
        let placed = self.place(sheet.clone(), Some(&saved))?.resolution.expect("place resolves the sheet");
        let moved = placed.pieces.iter().filter(|p| p.moved()).map(|p| Value::String(p.name.clone())).collect();
        let changed = placed.positions.iter().filter(|o| o.changed()).map(|o| Value::String(o.name.clone())).collect();
        let status = match &sheet.macro_version {
            None => "none",
            Some(saved) => match self.records.get(&saved.record) {
                Some(WorkspaceRecord { version, value: Some(value) }) => {
                    if *version == saved.version && value.digest() == saved.digest {
                        "current"
                    } else {
                        "changed"
                    }
                }
                _ => "missing",
            },
        };
        let macro_version = json::object([
            ("saved", sheet.macro_version.as_ref().map_or(Value::Null, MacroVersion::to_json)),
            ("status", Value::String(status.to_owned())),
        ]);
        Ok(json::object([
            ("worksheet", named.to_json()),
            ("draft", current),
            ("inputs", inputs),
            ("resolution", placed.to_json()),
            ("moved", Value::Array(moved)),
            ("occupant_changed", Value::Array(changed)),
            ("macro_version", macro_version),
            ("analysis", self.analyse(&sheet.letters())?),
        ]))
    }

    // ----- jumble.repair.list -----

    /// The answer that completed `jumble.repair.list` job `job` made, while no newer list has taken its place and no action
    /// has moved the state since (draft): the value its completion's result reference digests. A complete list stays until
    /// the next complete one, an answer for a blocked or a closed cap until the next answer. A reopen keeps none.
    pub fn repair_list(&self, job: u64) -> Option<&Value> {
        self.repairs.iter().find(|(id, _)| *id == job).map(|(_, value)| value)
    }

    /// `jumble.repair.list {snapshot, cap, max_chunk}` (BND.2, the 17 October exception; JI.12, JI.33; draft): the
    /// repair list at the cap the invocation names, on the head's poses. Admission queues a job on the exclusive lane,
    /// which a host takes to its worker or [`CommandLayer::run_jobs`] runs ([`listing`]); while the worker computes one,
    /// the solver's ask at its cap has the same job, and one at another cap takes its place. A run's list is not checked
    /// again when it is computed: admission held it to a command the solver invoked, and the list is a query of the
    /// revision it was admitted at that changes nothing and picks no pair. The row names its cap: an invocation
    /// without one is refused with `KN5:input.argument_form` before this admission, so no job starts for an unnamed
    /// cap (BND.64), and nothing here picks a cap. Refused, queuing nothing, in this order:
    /// - no pinned twist menu (`KN5:input.row_not_built`) or Jumble off (`KN5:input.menu_word_needs_jumble_on`);
    /// - `cap` not a `CapId` or `max_chunk` not a `PositiveNat` (`KN5:input.argument_form`; [`repair::named_cap`]);
    /// - `snapshot` not KN0.2's `RevisionRef` (`KN5:input.argument_form`; a derived state reference is not built in the
    ///   headless layer) or not the current revision (`KN5:stale.revision_changed`);
    /// - in a solving session, a run that is not inside a command the solver invoked (`LG3:capability.not_granted`):
    ///   the cap then comes from the solver's command, which the checker's repair-list exception holds to the cap the
    ///   solver named (BND.2, BND.64; c600-check's `Row::RepairList`). Outside a solving session BND.64 does not apply;
    /// - a held exclusive lane (`KN7:busy.lane_full`).
    fn admit_repair(&mut self, caller: &Caller, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        self.jumble_mode(REPAIR_LIST_ROW)?;
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        let (cap, chunk) = repair::named_cap(args)?;
        self.snapshot_is_now(REPAIR_LIST_ROW, args)?;
        if let Caller::Runtime { run } = caller {
            if self.profile == Profile::Solving && !self.inside_solver_command(run) {
                let detail = format!("run `{run}` is not inside a command the solver invoked (BND.64)");
                return refused(code::NOT_GRANTED, detail);
            }
        }
        self.exclusive_free_for(caller)?;
        self.generation += 1;
        let (command, scope) = (invocation.command.clone(), caller.scope());
        if let Some(id) = self.join_list(cap, &(scope.clone(), command.clone())) {
            return Ok((Some(id), Status::Running(id)));
        }
        let id = self.next_job();
        self.end_list(CancelReason::Superseded(command.clone()));
        self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind: JobKind::Repair { cap, chunk } });
        Ok((Some(id), Status::Running(id)))
    }

    /// Whether the `snapshot` of `row`'s arguments names the current revision, the only state that `row` reads (draft).
    fn snapshot_is_now(&self, row: &str, args: &BTreeMap<String, Value>) -> Result<(), Error> {
        let arguments = [("snapshot".to_owned(), "RevisionRef".to_owned())].into();
        if let Err(error) = forms::check_forms(&Row { arguments, ..self.known(row)?.clone() }, args) {
            let detail = "`snapshot` names a revision, KN0.2's RevisionRef; a derived state is not built here";
            return Err(Error::new(error.code, detail));
        }
        if args.get("snapshot") != Some(&self.revision.to_json()) {
            return Err(Error::new(code::REVISION_CHANGED, "`snapshot` names a revision that is not current"));
        }
        Ok(())
    }

    /// The exact analysis of `letters` as one complete operation from the head under the protection and policy in
    /// force (LB2.2, LB2.3; draft): what a preview's summary reports (its literal word, net map, support, conflicts,
    /// verdict, mode and first refused prefix, and the end state's digest, `null` when protection refuses it) and LB2's
    /// gains and losses ([`gains_and_losses`]), which are reported also when protection refuses it.
    fn analyse(&self, letters: &[i64]) -> Result<Value, Error> {
        let recipe = self.kernel.word(letters)?;
        let base = &self.current;
        let locks = self.locks();
        let turned = self.turned(base, &recipe, &locks)?;
        let protection = locks.row(&self.kernel, &recipe, &turned)?;
        let (end, effect, judged) = turned.shown();
        analysis(&self.kernel, base, end.as_ref(), &effect, &protection, &judged)
    }

    // ----- jumble.on -----

    /// `jumble.on` (A5; ONE.54, ONE.55, ONE.80; draft): a crossing commit from Jumble off into Jumble on. Before the
    /// token is spent: the pinned menu (`KN5:input.row_not_built`) and the `revision` argument's form
    /// (`KN5:input.argument_form`). Then ONE.80's order: the token (step 3), the commit lane (step 4), its binding to
    /// this invocation and the session's identity block (step 5); the mode (`KN5:input.retained_tool_needs_jumble_off`:
    /// an already-on position needs no new entry); the named revision and the token's state and protection revisions
    /// (`KN5:stale.revision_changed`); the head hash (`KN5:consistency.state_hash_mismatch`); A5's witness
    /// ([`CommandLayer::plan_entry`]); the durable transaction with its crossing record; the adoption. A refusal
    /// changes nothing.
    fn jumble_on(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        if self.twists.is_none() {
            return refused(code::ROW_NOT_BUILT, format!("`{JUMBLE_ON_ROW}` needs the host's pinned twist menu"));
        }
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        forms::check_forms(row, args)?;
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        if self.jumbled.is_some() {
            return refused(
                code::RETAINED_TOOL_NEEDS_JUMBLE_OFF,
                "Jumble is on already: the position needs no new entry",
            );
        }
        forms::check_revisions(row, args, &self.revision)?;
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        let adoption = self.plan_entry(Meta::of(caller, invocation, request))?;
        self.transact(adoption)
    }

    /// A crossing into Jumble on (A5, JI.25 to JI.27; draft): the head hash, then the witness at the head
    /// ([`CommandLayer::entry_at`]): the active exit's root, or with no active exit the solved witness, replayed
    /// in the jumbling engine under the pinned menu, which must reach the current labels. The crossing is a new node
    /// under the head that holds no retained recipe and has the pose digest; the revision's mode becomes
    /// [`JUMBLE_ON_MODE`], its state revision advances and its digest is the pose digest. The retained state, the
    /// protected set and the policy stay.
    fn plan_entry(&self, meta: Meta) -> Result<Adoption, Error> {
        let Some(twists) = &self.twists else {
            return Err(Error::new(
                code::ROW_NOT_BUILT,
                format!("`{JUMBLE_ON_ROW}` needs the host's pinned twist menu"),
            ));
        };
        if self.current.digest() != self.nodes[&self.head].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"));
        }
        let entry = self.entry_at(twists, self.head, self.current.digest())?;
        let order = self.order + 1;
        let event = format!("e{order}");
        let revision = Revision {
            mode: JUMBLE_ON_MODE,
            head: event.clone(),
            state: self.revision.state + 1,
            digest: entry.digest.clone(),
            ..self.revision.clone()
        };
        let depth = self.nodes[&self.head].depth + 1;
        let node = Node {
            parent: self.head,
            recipe: None,
            twists: Vec::new(),
            exit: None,
            partial: None,
            full_witnessed: false,
            digest: entry.digest.clone(),
            depth,
        };
        let transaction = Transaction {
            kind: TransactionKind::Crossing,
            event,
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: self.current.digest().to_owned(),
            post: entry.digest.clone(),
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: false,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: Some(entry.record.clone()),
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let (identity, record) = (entry.identity, entry.record);
        let change = Change::Crossing { before: self.head, after: order, identity, record };
        let tree = Tree::Push { node: Some((order, node)), change };
        let side = Side::On(Jumbled { derived: entry.derived, digest: entry.digest });
        Ok(Adoption { transaction, state: None, protected: None, head: order, tree, preview: None, side })
    }

    /// The entry at the node `head` with Jumble off, where the labels have the digest `labels` (JI.25 to JI.27; draft):
    /// from the active exit's root ([`CommandLayer::active_exit`], [`jumble::replay_from_exit`]) when there is one, and
    /// otherwise from the solved witness ([`jumble::replay_from_solved`]), whose value is replayed from solved. Either
    /// value's claim is flat, so a suffix derived on the exit's poses keeps it of fixed size however many crossings the
    /// session makes.
    fn entry_at(&self, twists: &Twists, head: u64, labels: &str) -> Result<jumble::Entry, Error> {
        let Some((exit, point, suffix)) = self.active_exit(head)? else {
            let letters = self.solved_witness(head)?;
            return jumble::replay_from_solved(twists, &letters, labels);
        };
        let (root, crossing) = (&point.poses.derived, format!("e{exit}"));
        jumble::replay_from_exit(twists, root, &point.record, &crossing, &suffix, labels)
    }

    /// The active exit at the node `head` with Jumble off (JI.26; draft): the exit that the path from there reaches through
    /// retained commits only, with its order, what its undo restores ([`ExitPoint`], whose poses are the exit's own)
    /// and the retained suffix from the exit to the head as 600-cell-Full's signed primitive letters, in chronological
    /// order. `None` when the path reaches the start first, where the solved witness applies. A pose move cannot
    /// supply a suffix: with Jumble on the path climbs to an entry. No void is built, so none names an exit.
    fn active_exit(&self, head: u64) -> Result<Option<(u64, &ExitPoint, Vec<i32>)>, Error> {
        let mut suffix = Vec::new();
        let mut node = head;
        while let Some(recipe) = &self.nodes[&node].recipe {
            suffix.push(recipe);
            node = self.nodes[&node].parent;
        }
        let Some(point) = self.exit_point(node) else { return Ok(None) };
        let mut letters = Vec::new();
        for recipe in suffix.iter().rev() {
            letters.extend(self.kernel.letters(recipe)?);
        }
        Ok(Some((node, point, letters)))
    }

    /// JI.25's solved witness, when no exit is active (JI.26): the chronological literal retained path from the
    /// session's start to the node `head`, as 600-cell-Full's signed primitive letters. The start must be solved and
    /// every node on the path a retained commit; otherwise there is no witness, and labels alone are refused
    /// (`KN5:input.jumble_on_labels_only`).
    fn solved_witness(&self, head: u64) -> Result<Vec<i32>, Error> {
        let labels_only = |detail: &str| Error::new(code::JUMBLE_ON_LABELS_ONLY, detail);
        if self.nodes[&0].digest != self.kernel.solved().digest() {
            return Err(labels_only("the session did not start at solved, so it holds no retained word from solved"));
        }
        let mut path = Vec::new();
        let mut node = head;
        while node != 0 {
            path.push(node);
            node = self.nodes[&node].parent;
        }
        let mut letters = Vec::new();
        for node in path.iter().rev() {
            let Some(recipe) = &self.nodes[node].recipe else {
                return Err(labels_only("the path from the start crosses a node that holds no retained recipe"));
            };
            letters.extend(self.kernel.letters(recipe)?);
        }
        Ok(letters)
    }

    // ----- jumble.off -----

    /// `jumble.off` (A5; ONE.54, ONE.80, JI.27; draft): a crossing commit from Jumble on back to Jumble off. Before
    /// the token is spent: the pinned menu (`KN5:input.row_not_built`) and the `revision` argument's form
    /// (`KN5:input.argument_form`). Then ONE.80's order, as for `jumble.on`: the token (step 3), the commit lane (step
    /// 4), its binding to this invocation and the session's identity block (step 5); the mode
    /// (`KN5:input.menu_word_needs_jumble_on`: with Jumble off there is no episode to exit); the named revision and
    /// the token's state and protection revisions (`KN5:stale.revision_changed`); the head hash
    /// (`KN5:consistency.state_hash_mismatch`); A5's label checkpoint ([`CommandLayer::plan_exit`]); the durable
    /// transaction with its exit record; the adoption. A refusal changes nothing.
    fn jumble_off(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        if self.twists.is_none() {
            return refused(code::ROW_NOT_BUILT, format!("`{JUMBLE_OFF_ROW}` needs the host's pinned twist menu"));
        }
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        forms::check_forms(row, args)?;
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        if self.jumbled.is_none() {
            return refused(MENU_WORD_NEEDS_JUMBLE_ON, "Jumble is off already: there is no episode to exit");
        }
        forms::check_revisions(row, args, &self.revision)?;
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        let adoption = self.plan_exit(Meta::of(caller, invocation, request))?;
        self.transact(adoption)
    }

    /// An exit to Jumble off (A5, JI.27; draft): the head hash, then A5's label checkpoint at the head's poses
    /// ([`CommandLayer::exit_at_head`]). The exit is a new node under the head that holds no retained recipe and has
    /// the exit's label digest; the poses' labels become the retained state, the revision's mode becomes [`MODE`], its
    /// state revision advances and its digest is the label digest. The protected set and the policy stay: the exit
    /// checks no protected orbit (draft).
    fn plan_exit(&self, meta: Meta) -> Result<Adoption, Error> {
        if self.state_digest() != self.nodes[&self.head].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"));
        }
        let Some(head) = &self.jumbled else {
            return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "Jumble is off already: there is no episode to exit"));
        };
        let exit = self.exit_at_head()?;
        let post = exit.state.digest().to_owned();
        let order = self.order + 1;
        let event = format!("e{order}");
        let revision = Revision {
            mode: MODE,
            head: event.clone(),
            state: self.revision.state + 1,
            digest: post.clone(),
            ..self.revision.clone()
        };
        let depth = self.nodes[&self.head].depth + 1;
        let mark = Some(digest(&exit.record));
        // A retained journal or identity labels supply a Full witness. A label checkpoint alone supplies a theorem.
        let full_witnessed = head.derived.reachability().retained() || post == self.kernel.solved().digest();
        let node = Node {
            parent: self.head,
            recipe: None,
            twists: Vec::new(),
            exit: mark,
            partial: None,
            full_witnessed,
            digest: post.clone(),
            depth,
        };
        let transaction = Transaction {
            kind: TransactionKind::Exit,
            event,
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: self.state_digest().to_owned(),
            post,
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: false,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: Some(exit.record.clone()),
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let point = ExitPoint {
            poses: head.clone(),
            retained: self.current.clone(),
            record: exit.record,
            journal: exit.journal,
        };
        let change = Change::Exit { before: self.head, after: order, point: Box::new(point) };
        let tree = Tree::Push { node: Some((order, node)), change };
        let state = Some(exit.state);
        Ok(Adoption { transaction, state, protected: None, head: order, tree, preview: None, side: Side::Off })
    }

    /// A5's label checkpoint at the head's poses with Jumble on ([`jumble::exit`]): in the episode that the head's
    /// entry began, named by the entry's event, along the jumbling journal from solved to the head.
    fn exit_at_head(&self) -> Result<jumble::Exit, Error> {
        let mismatch = |detail: &str| Error::new(code::STATE_HASH_MISMATCH, detail);
        let (Some(twists), Some(head)) = (&self.twists, &self.jumbled) else {
            return Err(mismatch("an exit needs Jumble on under the pinned twist menu"));
        };
        // With Jumble on the head's path climbs through pose moves to the entry.
        let mut entry = self.head;
        while !self.nodes[&entry].twists.is_empty() {
            entry = self.nodes[&entry].parent;
        }
        if entry == 0 || self.nodes[&entry].recipe.is_some() {
            return Err(mismatch("the head's poses do not descend from an entry"));
        }
        // The journal's digest goes on from the last exit on the head's path, which moved no piece.
        let mut known = entry;
        while known != 0 && self.exit_point(known).is_none() {
            known = self.nodes[&known].parent;
        }
        let mut journal = self.exit_point(known).map_or_else(|| WordDigest::of(&[]), |point| point.journal.clone());
        journal.extend(&self.jumble_journal(known, self.head)?);
        let exit = jumble::exit(twists, &self.kernel, &head.derived, &format!("e{entry}"), journal)?;
        if exit.record.get("poses").and_then(Value::as_str) != Some(head.digest.as_str()) {
            return Err(mismatch("the checkpoint's poses are not the head's"));
        }
        Ok(exit)
    }

    // ----- jumble.twist.menu -----

    /// `jumble.twist.menu` (JI.35, FP.31, JI.27; draft): a live menu twist, committed at once with no preview (ONE.78).
    /// Before the token is spent: the pinned menu (`KN5:input.row_not_built`); the `revision` argument's form
    /// (`KN5:input.argument_form`); `letter`, KN3.7's binding without the cap the row names
    /// (`KN2:input.rotation_request_malformed`), which must resolve against the pinned menu (`KN2:input.*`, as for
    /// `twist.apply`); the item, which must not be the menu's identity (`KN2:input.recipe_shape`) and with Jumble off
    /// must be a retained one (`KN5:input.menu_word_needs_jumble_on`, JI.35). Then the commit steps: the token (step
    /// 3), the commit lane (step 4), its binding to this invocation and the session's identity block (step 5), the
    /// named revision and the token's state and protection revisions (`KN5:stale.revision_changed`), the head hash
    /// (step 7) and the move. With Jumble off the item's retained word is derived by the kernel under the protection
    /// set and policy in force (step 8: `KN2:protection.orbit_would_move`) and committed as a retained commit; with
    /// Jumble on the item's exact twist is a pose move ([`CommandLayer::plan_pose`]). The durable transaction carries
    /// the rotation record (step 9), and the adoption ends the preview and the jobs that read the replaced revision,
    /// except file jobs (step 10, LI.32). A refusal changes nothing.
    fn twist_menu(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        forms::check_forms(row, args)?;
        let (resolution, word) = self.menu_item(&invocation.args)?;
        let recipe = word.map(|word| self.kernel.word(&word)).transpose()?;
        let token = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&token, invocation)?;
        forms::check_revisions(row, args, &self.revision)?;
        if token.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if self.state_digest() != self.nodes[&self.head].digest {
            return refused(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        let meta = Meta::of(caller, invocation, request);
        let adoption = match recipe {
            Some(recipe) => {
                let derived = self.turned(&self.current, &recipe, &self.locks())?.free()?;
                let mut adoption = self.commit_adoption(meta, recipe, derived.state, derived.word, None);
                adoption.transaction.rotation = Some(resolution.to_json());
                adoption
            }
            None => self.plan_pose(meta, resolution.twist.clone(), resolution.to_json())?,
        };
        self.transact(adoption)
    }

    /// The item of the pinned menu that `args` of `jumble.twist.menu` name, for the hint as for the press, with its
    /// retained word while Jumble is off. There a jumble item is refused; with Jumble on every item is a pose move and has
    /// no word (JI.35).
    fn menu_item(&self, args: &Value) -> Result<(rotation::Resolution, Option<Vec<i64>>), Error> {
        let Some(twists) = &self.twists else {
            let detail = format!("`{JUMBLE_TWIST_ROW}` needs the host's pinned twist menu");
            return Err(Error::new(code::ROW_NOT_BUILT, detail));
        };
        let binding = twist::binding_at(args, "letter")?;
        let resolution = rotation::resolve(&twists.context, Some(&*twists.menu), &binding)?;
        if *resolution.twist.matrix == identity4() {
            return Err(Error::new(c600_kernel::codes::RECIPE_SHAPE, "the menu's identity item moves no piece"));
        }
        let word = match self.jumbled {
            Some(_) => None,
            None => Some(rotation::retained_word(&twists.context, &resolution)?),
        };
        Ok((resolution, word))
    }

    // ----- jumble.word.commit -----

    /// `jumble.word.commit` (ADR-D01.12, revision 6; ADR-D02's finding D02-01; draft): the word the solver picked, such
    /// as a three-twist repair from `jumble.repair.list`, committed whole with Jumble on as one durable transaction.
    /// Every check comes before any write, and a refusal leaves the state, the journal and the revision as they were.
    ///
    /// - Before the token is spent: the pinned menu (`KN5:input.row_not_built`); the forms of `revision`, KN0.2's
    ///   `RevisionRef`, of `post`, a text, of `orbits`, a list of naturals, and of `preview`, the number of the preview
    ///   that shows the word (`KN5:input.argument_form`); with Jumble on, that no preview is still computed
    ///   (`KN5:stale.no_fresh_preview`);
    ///   `letters`, a non-empty list of objects of exactly `jumble.twist.menu`'s `cap` and `letter`
    ///   (`KN5:input.argument_form`), each of which binds and resolves against the pinned menu at its cap as
    ///   `jumble.twist.menu` resolves it (`KN2:input.rotation_request_malformed`, `KN2:input.*`) and is not the menu's
    ///   identity (`KN2:input.recipe_shape`); then Jumble on (`KN5:input.menu_word_needs_jumble_on`) and the settle
    ///   interval of that preview (`KN5:busy.preview_settling`).
    /// - Then the commit steps: the token, the commit lane and the token's binding; the named revision and the token's
    ///   state and protection revisions (`KN5:stale.revision_changed`); `orbits`, as a set, against the session's
    ///   protected set (`KN5:stale.revision_changed`); the head hash (`KN5:consistency.state_hash_mismatch`); the
    ///   preview, which must be pending, shown by the newest frame and of this word, with the codes of
    ///   `operation.execute` ([`CommandLayer::shown_word`]; rule 2 of K2's P4 rulings, draft); the word,
    ///   derived from the head's value under the protection in force as `jumble.twist.menu` derives a move
    ///   ([`CommandLayer::pose_word`]: `KN2:protection.piece_would_move`, `KN2:input.word_blocked_prefix`); and its
    ///   final pose digest against `post` (`KN5:consistency.state_hash_mismatch`).
    /// - One durable transaction, `jumble_word`, with the letters' rotation records in order
    ///   ([`CommandLayer::plan_word`]); the adoption ends the pending preview and the jobs that read the replaced
    ///   revision, except file jobs (LI.32). One undo takes the whole word back and one redo applies it again.
    ///
    /// The row runs only on the solver's action, with a user-action token: the runtime is refused every commit row
    /// (KN5.15). It never picks, ranks or completes a word.
    fn word_commit(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        if self.twists.is_none() {
            return refused(code::ROW_NOT_BUILT, format!("`{JUMBLE_WORD_ROW}` needs the host's pinned twist menu"));
        }
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        forms::check_forms(row, args)?;
        let Some(post) = args.get("post").and_then(Value::as_str) else {
            return refused(code::ARGUMENT_FORM, "`post` is the word's final pose digest");
        };
        let orbits = args.get("orbits").and_then(Value::as_array).and_then(|orbits| {
            orbits
                .iter()
                .map(|orbit| orbit.as_i64().and_then(|n| usize::try_from(n).ok()))
                .collect::<Option<BTreeSet<_>>>()
        });
        let Some(orbits) = orbits else {
            return refused(code::ARGUMENT_FORM, "`orbits` is a list of orbits");
        };
        let Some(id) = nat(args.get(PREVIEW)) else {
            return refused(code::ARGUMENT_FORM, "`preview` is the number of the preview that shows the word");
        };
        // As `operation.execute`: a press while a preview is computed leaves its token unspent. A long word takes long to
        // resolve, so this is said first.
        if self.jumbled.is_some() {
            self.none_computing()?;
        }
        let hidden_scramble = args.get("letters") == Some(&jumble_scramble_letters());
        let explicit = if hidden_scramble {
            None
        } else {
            let Some(letters) = args.get("letters").and_then(Value::as_array).filter(|letters| !letters.is_empty())
            else {
                return refused(code::ARGUMENT_FORM, "`letters` is a non-empty list of menu letters with their caps");
            };
            Some(self.menu_word(letters)?)
        };
        if self.jumbled.is_none() {
            return refused(MENU_WORD_NEEDS_JUMBLE_ON, "a menu word commits with Jumble on");
        }
        // So does a press inside the settle interval.
        if let Some(p) = self.slot.as_ref().filter(|p| p.id == id && Self::settles(p)) {
            self.settled(p)?;
        }
        let token = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&token, invocation)?;
        forms::check_revisions(row, args, &self.revision)?;
        if token.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if orbits != self.locked_orbits().iter().copied().collect::<BTreeSet<_>>() {
            return refused(code::REVISION_CHANGED, "the protected orbits are not the ones the word was judged under");
        }
        if self.state_digest() != self.nodes[&self.head].digest {
            return refused(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        let (word, rotations) = match explicit {
            Some((word, rotations)) => {
                self.shown_word(id, token.preview.as_ref(), &word)?;
                (word, rotations)
            }
            None => {
                let Some(bound) = token.preview.as_ref() else {
                    return refused(code::NO_FRESH_PREVIEW, format!("no frame shows preview {id}"));
                };
                let slot = self.shown_slot(id, bound)?;
                let Slot::Word(p) = slot else {
                    return refused(code::TOKEN_MISMATCH, format!("preview {id} shows another word"));
                };
                let matches_record = self.current_jumble_scramble_record().is_some_and(|r| r.literal == p.literal);
                if !p.hidden || !matches_record {
                    return refused(code::TOKEN_MISMATCH, format!("preview {id} does not show the staged scramble"));
                }
                if !self.slot_fresh(slot) || slot.deps != bound.deps {
                    return refused(code::REVISION_CHANGED, "the preview's dependencies changed");
                }
                (p.word.clone(), p.rotations.clone())
            }
        };
        // What the preview's computation derived for this head, or the word derived now.
        let derived = self.derived_word(id).map_or_else(|| self.pose_word(&word), Ok)?;
        if derived.digest != post {
            return refused(code::STATE_HASH_MISMATCH, "the word does not reach the expected final poses");
        }
        // The scramble begins a solve: the time that runs stops first and stays with the solve that ends.
        if hidden_scramble && self.timer_open() {
            self.pause_timer()?;
        }
        let meta = Meta::of(caller, invocation, request);
        let mut adoption = self.plan_poses(meta, word, None, rotations, Some(derived))?;
        adoption.preview = Some(id);
        self.transact(adoption)
    }

    /// A pose move with Jumble on (FP.31's `jumble_move`, JI.27; draft): [`CommandLayer::plan_poses`] for `twist`, an
    /// item of the pinned menu, with `rotation`, the move's rotation record, which the journal keeps.
    fn plan_pose(&self, meta: Meta, twist: Twist, rotation: Value) -> Result<Adoption, Error> {
        self.plan_poses(meta, vec![twist], Some(rotation), Vec::new(), None)
    }

    /// A word commit with Jumble on (`jumble_word`; ADR-D01.12, revision 6; draft): [`CommandLayer::plan_poses`] for
    /// `word`, items of the pinned menu in the order they apply, with `rotations`, their rotation records in that
    /// order, which the journal keeps.
    fn plan_word(&self, meta: Meta, word: Vec<Twist>, rotations: Vec<Value>) -> Result<Adoption, Error> {
        self.plan_poses(meta, word, None, rotations, None)
    }

    /// A pose action with Jumble on (JI.27; draft): the head hash, then `word` derived from the head's value in one
    /// derivation ([`CommandLayer::pose_word`]). The action is a new node under the head that holds the word's twists
    /// and has the new pose digest; the state revision advances and the revision's digest is the new pose digest, while
    /// the mode, the retained state, the protected set and the policy stay. Its literal is the engine's
    /// `Digest<literal word>` of the word, and its `pre` and `post` are pose digests. A move, one twist with its
    /// `rotation`, journals as `jumble_move`; a word with its `rotations` as `jumble_word`.
    fn plan_poses(
        &self,
        meta: Meta,
        word: Vec<Twist>,
        rotation: Option<Value>,
        rotations: Vec<Value>,
        derived: Option<Jumbled>,
    ) -> Result<Adoption, Error> {
        if self.state_digest() != self.nodes[&self.head].digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"));
        }
        let jumbled = derived.map_or_else(|| self.pose_word(&word), Ok)?;
        let kind = match rotation {
            Some(_) => TransactionKind::JumbleMove,
            None => TransactionKind::JumbleWord,
        };
        let order = self.order + 1;
        let event = format!("e{order}");
        let revision = Revision {
            head: event.clone(),
            state: self.revision.state + 1,
            digest: jumbled.digest.clone(),
            ..self.revision.clone()
        };
        let literal = levels::word_digest(&word);
        let depth = self.nodes[&self.head].depth + 1;
        let digest = jumbled.digest.clone();
        let node = Node {
            parent: self.head,
            recipe: None,
            twists: word,
            exit: None,
            partial: None,
            full_witnessed: false,
            digest,
            depth,
        };
        let transaction = Transaction {
            kind,
            event,
            order,
            target: None,
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal,
            pre: self.state_digest().to_owned(),
            post: jumbled.digest.clone(),
            revision,
            recipe: Value::Null,
            orbits: self.locked_orbits().to_vec(),
            confirm: false,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation,
            rotations,
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let change = Change::Pose { before: self.head, after: order };
        let tree = Tree::Push { node: Some((order, node)), change };
        let side = Side::On(jumbled);
        Ok(Adoption { transaction, state: None, protected: None, head: order, tree, preview: None, side })
    }

    /// The jumbling engine's value after `word` from the head's value with Jumble on (draft). `word`, items of the
    /// pinned menu, is derived from the head's value in one derivation under the policy in force, with the pieces that
    /// the closed locks hold there as pose-protected pieces ([`Locks::watch`]; finding B5, the owner's reading of
    /// 18 November 2026, and ADR-D01.65): Strict judges every letter, Net the word's end. The verdict is the engine's own at
    /// the pose level, so no label verdict crosses into Jumble (chapter 03, KN1.11). A word that would move such a
    /// piece is refused with `KN2:protection.piece_would_move`, and a blocked letter with the engine's code
    /// (`KN2:input.word_blocked_prefix`). The derivation keeps the head's flat claim flat (`levels::derive_flat`): its
    /// evidence names solved and the whole word from solved, never the head's claim, so a step costs the same however
    /// long the session. A reopen replays a stored pose move or word commit through this derivation too, so one that
    /// would move a protected piece leaves the layer in read-only recovery before it with the engine's code.
    fn pose_word(&self, word: &[Twist]) -> Result<Jumbled, Error> {
        self.pose_word_after(self.jumbled.as_ref(), word)
    }

    /// [`CommandLayer::pose_word`] from another value than the head's.
    fn pose_word_after(&self, from: Option<&Jumbled>, word: &[Twist]) -> Result<Jumbled, Error> {
        let (Some(twists), Some(head)) = (&self.twists, from) else {
            let detail = "a pose move needs Jumble on under the pinned twist menu";
            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
        };
        let from = self.told.done();
        let mut next = |at: usize| {
            self.told.reach(from + at as u64);
            true
        };
        let derived = derived_after(twists, head, &self.locks(), word, &mut next)?;
        Ok(derived.expect("nothing stops it"))
    }

    /// The jumbling engine's value at node `to` for an undo whose exact inverse the menu does not hold (draft): the
    /// jumbling journal to `to` replayed from solved ([`jumble::replay_poses`]), whose claim is flat. The step that takes
    /// it asks the locks itself.
    /// A menu record must be inverse-closed (`Menu::from_record`), so a menu the layer pins holds every inverse and
    /// this replay, linear in the journal, runs for none of its moves.
    fn replayed_poses(&self, to: u64) -> Result<Jumbled, Error> {
        let Some(twists) = &self.twists else {
            let detail = "a pose move needs Jumble on under the pinned twist menu";
            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
        };
        let (derived, digest) = jumble::replay_poses(twists, &self.jumble_journal(0, to)?)?;
        Ok(Jumbled { derived, digest })
    }

    /// The jumbling journal from solved to node `to` (draft): along the move tree's path from the start, the primitive
    /// letters of every retained commit, the twist of every pose move and the twists of every word commit, in order;
    /// an entry and an exit move no piece. Its part up to node `from` on that path is left out; 0, the start, leaves
    /// nothing out. The start must be solved, as a crossing's witness needs (JI.25). The journal
    /// runs on through an exit: the exit's labels are its poses' labels, and a retained commit after it moves those
    /// poses as it moves the labels, so the journal replays from solved to poses whose labels are the retained state's.
    fn jumble_journal(&self, from: u64, to: u64) -> Result<Vec<Twist>, Error> {
        let mismatch = |detail: String| Error::new(code::STATE_HASH_MISMATCH, detail);
        let Some(twists) = &self.twists else {
            return Err(mismatch(format!("`{JUMBLE_TWIST_ROW}` needs the host's pinned twist menu")));
        };
        if self.nodes[&0].digest != self.kernel.solved().digest() {
            return Err(mismatch(
                "the session did not start at solved, so its journal does not replay from solved".into(),
            ));
        }
        let mut path = Vec::new();
        let mut node = to;
        while node != from {
            path.push(node);
            node = self.nodes[&node].parent;
        }
        let mut word = Vec::new();
        for node in path.iter().rev().map(|node| &self.nodes[node]) {
            if let Some(recipe) = &node.recipe {
                for letter in self.kernel.letters(recipe)? {
                    let primitive = levels::primitive(&twists.context, i64::from(letter));
                    word.push(primitive.map_err(|error| mismatch(format!("the jumbling engine: {error}")))?);
                }
            }
            word.extend(node.twists.iter().cloned());
        }
        Ok(word)
    }

    // ----- language-defined rows -----

    /// The argument blocks of an invocation that an entry serves (BND.22): the host's reader checks each block's form,
    /// as for a record's block (PS1.16). The layer reads nothing else in them.
    fn check_inputs(&self, row: &Row, inputs: &[Vec<u8>]) -> Result<(), Error> {
        if inputs.is_empty() {
            return Ok(());
        }
        let Some(reader) = &self.provenance else {
            let detail = format!("`{}`'s argument blocks need the host's provenance reader", row.id);
            return Err(Error::new(code::ROW_NOT_BUILT, detail));
        };
        inputs.iter().try_for_each(|block| reader.check(block))
    }

    fn admit_program(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        row: &Row,
        inputs: &[Vec<u8>],
        plan: filter_writes::FilterPlan,
    ) -> Result<(Option<u64>, Status), Error> {
        let overlay = row.overlay.clone().expect("an overlay row");
        // The budget is admitted before a job ID exists, so a refusal uses nothing (KN7.7, BM3).
        let budget = Budget::admit(invocation.budget, self.budget_ceiling())?;
        if row.lane == Lane::Program {
            self.program_free()?;
        }
        // A filter is named by its job, so that job's ID is this opening's alone.
        let id = match filter_writes::is_filter_row(&row.id) || row.id == filter::STRUCTURE_LAYER_ROW {
            true => self.next_opening_job()?,
            false => self.next_job(),
        };
        self.attach_filter_plan(id, plan);
        if row.lane == Lane::View {
            let superseded: Vec<u64> = self
                .jobs
                .iter()
                .filter(|job| job.lane == Lane::View && matches!(&job.kind, JobKind::Program(p) if p.row == row.id))
                .map(|job| job.id)
                .collect();
            let (ended, kept) =
                std::mem::take(&mut self.jobs).into_iter().partition(|job| superseded.contains(&job.id));
            self.jobs = kept;
            for job in ended {
                self.drop_pending_filter_job(job.id);
                let reason = CancelReason::Superseded(invocation.command.clone());
                self.settle(&(job.scope, job.command), Status::Cancelled(reason));
            }
            // The row's runner is fenced too (LI.23): its result cannot publish after this request.
            let runners: Vec<u64> =
                self.running.iter().filter(|(_, program)| program.row == row.id).map(|(&job, _)| job).collect();
            for job in runners {
                self.drop_pending_filter_job(job);
                let program = self.running.remove(&job).expect("a listed runner");
                let reason = CancelReason::Superseded(invocation.command.clone());
                self.end_run_word(job, reason.clone());
                self.settle(&(program.caller.scope(), program.command.clone()), Status::Cancelled(reason));
                self.fenced.insert(job, program);
            }
        }
        let program = ProgramJob {
            job: id,
            command: invocation.command.clone(),
            row: row.id.clone(),
            kind: row.kind,
            args: invocation.args.clone(),
            caller: caller.clone(),
            revision: self.revision.clone(),
            overlay,
            inputs: inputs.to_vec(),
            budget,
            module: self.child_module(caller, &invocation.command),
        };
        self.jobs.push_back(Job {
            id,
            command: invocation.command.clone(),
            scope: caller.scope(),
            lane: row.lane,
            kind: JobKind::Program(program),
        });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// Takes the next queued program job for the host to run. A view row's replacement starts only after the host
    /// reported the runner it fenced (LI.23), so until then it stays queued.
    pub fn take_program_job(&mut self) -> Option<ProgramJob> {
        let position = self.jobs.iter().position(|job| match &job.kind {
            JobKind::Program(program) => !self.fenced.values().any(|runner| runner.row == program.row),
            _ => false,
        })?;
        let job = self.jobs.remove(position)?;
        let JobKind::Program(program) = job.kind else { unreachable!("the position names a program job") };
        self.running.insert(program.job, program.clone());
        Some(program)
    }

    /// Reports a program job's result: the host's interface. A job a commit or undo cancelled meanwhile, or a view
    /// runner a newer request of its row fenced, stays cancelled, and its result is dropped (`None`). A workspace row's completion is one durable action, written with
    /// its receipt (KN5.23, L8); in read-only recovery it fails. Other completions stay transient. The same as
    /// [`CommandLayer::finish_program_job_with`] with an output that publishes no view and writes no record.
    pub fn finish_program_job(&mut self, job: u64, result: Result<Value, Error>) -> Option<Receipt> {
        self.finish_program_job_with(job, result.map(JobOutput::of))
    }

    /// Reports a program job's output as the runtime's sinks gave it: the value its entry returned, the views it
    /// published and the workspace records it wrote (LP3's C6, its second common need; draft). The output becomes the
    /// receipt: the completion's result reference carries [`JobOutput::digest`].
    ///
    /// Before the layer takes the output, it checks it: only a workspace row's job writes records
    /// (`LG3:capability.not_granted` otherwise), and every record's provenance block passes the host's reader, as for
    /// `workspace.set` (PS1.16), and a row that takes the gate `fresh_filter_preview` must pass it again, or the job
    /// fails with `KN5:stale.filter_preview` (KN0.9). A job whose output fails a check fails with that error and leaves
    /// nothing written. A workspace row's records are written in its completion's one durable action, which
    /// `desk.undo` reaches for a row whose undo class is `workspace`, every language-defined workspace row's
    /// included, and never for a stored row whose undo class is `none`.
    ///
    /// A `filter.preview` job ends only through its captured request ([`CommandLayer::finish_filter_preview`]). A report
    /// that comes here names it by the job alone, which no other opening has, and takes the same way as an entry's
    /// output. That is the pinned entry's report for a count of the standing layer. A count that the filter editor asked
    /// for takes no entry's output, so it fails, and no such job is left running. A count that is still queued has no
    /// report, and nothing changes (`None`).
    pub fn finish_program_job_with(&mut self, job: u64, result: Result<JobOutput, Error>) -> Option<Receipt> {
        if self.release_fenced(job) {
            return None;
        }
        if let Some(request) = self.filter_preview_request(job) {
            let handle = request.handle();
            return self.finish_filter_preview(match result {
                Ok(output) => handle.entry(output),
                Err(error) => handle.failed(error),
            });
        }
        let program = self.running.remove(&job)?;
        let status = self.completed_program(&program, result).unwrap_or_else(Status::Failed);
        self.drop_pending_filter_job(job);
        self.close_program(&program, status)
    }

    /// Running job `job` stands at a limit until the solver gives it another share or ends it (KN7.7, KN7.10; OV-11). From
    /// now on a turn, an undo or another change of the state does not end it: it goes on with the revision that it read, and
    /// a word that it ends with is refused as [`CommandLayer::finish_run`] refuses it. A reset, a new solve and another mode
    /// end it, and so do `job.stop` and a newer request of its row. Whether it stands: only a job that reads or draws does.
    pub fn let_stand(&mut self, job: u64) -> bool {
        self.stood.retain(|id| self.running.contains_key(id));
        let stands = self.running.get(&job).is_some_and(|program| matches!(program.kind, Kind::Query | Kind::View));
        if stands {
            self.stood.insert(job);
        }
        stands
    }

    /// A fenced runner's report releases its row's runner slot; its result never publishes (LI.23).
    fn release_fenced(&mut self, job: u64) -> bool {
        let fenced = self.fenced.remove(&job).is_some();
        if fenced {
            self.drop_pending_filter_job(job);
            self.generation += 1;
        }
        fenced
    }

    /// What the reported `result` of running job `program` makes of it; the error fails the job.
    fn completed_program(&mut self, program: &ProgramJob, result: Result<JobOutput, Error>) -> Result<Status, Error> {
        let output = self.admit_output(program, result?)?;
        // The gate `fresh_filter_preview` must hold again when the output is published (KN0.9).
        if self.table.row(&program.row).is_some_and(|row| row.has_gate(FRESH_FILTER_PREVIEW)) {
            self.check_filter_fresh(self.filter_state.applies.get(&program.job))?;
        }
        let kind = match program.kind {
            Kind::Query => CompletionKind::Query,
            Kind::File => CompletionKind::File,
            Kind::View => CompletionKind::ViewPublished,
            Kind::Workspace => {
                if self.recovery.is_some() {
                    return Err(Error::new(code::READ_ONLY_RECOVERY, "the session is in read-only recovery"));
                }
                let (result, records) = self.workspace_writes(program, output)?;
                let writes = self.checked_writes(&program.row, &result, Cow::Owned(records))?;
                let key = (program.caller.scope(), program.command.clone());
                let request = self.receipts.get(&key).map(|record| record.request.clone()).unwrap_or_default();
                let meta = Meta {
                    caller: program.caller.clone(),
                    command: program.command.clone(),
                    row: program.row.clone(),
                    request,
                    confirm: false,
                    stored: None,
                };
                let adoption = self.workspace_adoption(meta, program.job, writes, Some(program.budget));
                return self.transact(adoption).map(|(_, status)| status);
            }
            Kind::Commit | Kind::App => unreachable!("an overlay row is never a commit or app row"),
        };
        let result = ResultRef { job: Some(program.job), digest: output.digest() };
        Ok(Status::Completed(Completion { kind, revision: program.revision.clone(), result: Some(result) }))
    }

    /// Settles a program job that has ended and left the running ones, and gives its receipt.
    fn close_program(&mut self, program: &ProgramJob, status: Status) -> Option<Receipt> {
        // A run that ends before its word's preview is there has no preview.
        self.end_run_word(program.job, CancelReason::ReplacedRevision);
        let key = (program.caller.scope(), program.command.clone());
        self.settle(&key, status);
        self.generation += 1;
        let receipt = self.receipts.get(&key).map(|record| record.receipt.clone());
        self.reconcile_children();
        receipt
    }

    /// The checks a job's output passes before the layer takes it (draft): only a workspace row's job writes records,
    /// and the host's reader admits every record's provenance block (PS1.16). Views pass from every row.
    fn admit_output(&self, program: &ProgramJob, output: JobOutput) -> Result<JobOutput, Error> {
        if output.records.is_empty() {
            return Ok(output);
        }
        if program.kind != Kind::Workspace {
            let detail = format!("`{}` is not a workspace row, so its job writes no record", program.row);
            return Err(Error::new(code::NOT_GRANTED, detail));
        }
        let Some(reader) = &self.provenance else {
            let detail = format!("`{}`'s records need the host's provenance reader", program.row);
            return Err(Error::new(code::ROW_NOT_BUILT, detail));
        };
        for value in output.records.values() {
            reader.check(value.provenance.as_bytes())?;
        }
        Ok(output)
    }

    /// A workspace row's completion writes and the digest its result reference carries: the output's records and
    /// [`JobOutput::digest`], except for `set.save` ([`crate::sets`]); another row's record under `set/` fails the job
    /// with `KN2:input.named_object_invalid`. `set.save`'s entry writes the one record `set.save`,
    /// which must name the set the invocation names: the same kind, name and members, these in canonical order.
    /// Otherwise the job fails with `KN2:input.named_object_invalid`. The completion writes the saved set's own record
    /// `set/<name>`, keeping the entry's provenance block, and its result reference carries the exact set's digest
    /// under the model the job read. A name that holds a saved set fails it with `KN5:input.saved_set_exists` unless
    /// the invocation carried `replace: true`. A failed job writes nothing.
    fn workspace_writes(
        &self,
        program: &ProgramJob,
        mut output: JobOutput,
    ) -> Result<(String, Vec<RecordWrite>), Error> {
        // A record that some rows own ([`OWNERS`]) is written by them alone, and a change of the customisations only by
        // the solver's confirmation. A claim's rows are served: their entry writes the claim.
        let kept = |name: &str| {
            let owner = owned(name).filter(|kind| kind.prefix != SAVED_SET_PREFIX);
            name.starts_with(OVERLAY_PREFIX) || owner.is_some_and(|kind| !kind.rows.contains(&&*program.row))
        };
        if let Some(name) = output.records.keys().find(|name| reserved_by_row(name) || kept(name)) {
            let detail = format!("the output's record `{name}` is one that only the row of its kind writes");
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        }
        if let Some((result, write)) = self.filter_row_write(program, &mut output)? {
            return Ok((result, vec![write]));
        }
        if program.row != SET_SAVE_ROW {
            if let Some(name) = output.records.keys().find(|name| name.starts_with(SAVED_SET_PREFIX)) {
                let detail = format!("the output's record `{name}` is a saved set's, which only `set.save` writes");
                return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
            }
            let result = output.digest();
            let records =
                output.records.into_iter().map(|(name, value)| RecordWrite { name, value: Some(value) }).collect();
            return Ok((result, records));
        }
        let mut records = output.records;
        let entry = records.remove(SET_SAVE_RECORD).filter(|_| records.is_empty()).ok_or_else(|| {
            let detail = format!("`{SET_SAVE_ROW}`'s entry writes the one record `{SET_SAVE_RECORD}`");
            Error::new(code::NAMED_OBJECT_INVALID, detail)
        })?;
        let set = SavedSet::from_entry(&entry.payload)?;
        let args = &program.args;
        let mut asked: Vec<u64> = match args.get("members").and_then(Value::as_array) {
            Some(members) => members.iter().filter_map(|m| m.as_i64().and_then(|n| u64::try_from(n).ok())).collect(),
            None => Vec::new(),
        };
        asked.sort_unstable();
        asked.dedup();
        let kind = args.get("kind").and_then(Value::as_str);
        let name = args.get("name").and_then(Value::as_str);
        if (kind, name, &asked) != (Some(set.kind), Some(set.name.as_str()), &set.members) {
            let detail = format!("the entry's record `{SET_SAVE_RECORD}` is not the set the invocation names");
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        }
        self.check_set_name(&set.name, args.get(REPLACE) == Some(&Value::Bool(true)))?;
        let model = &program.revision.identity;
        let value = RecordValue { payload: set.payload(model, &program.revision), provenance: entry.provenance };
        Ok((set.digest(model), vec![RecordWrite { name: saved_set_record(&set.name), value: Some(value) }]))
    }

    /// What a press of `set.save` with `args` writes, and the digest of the set.
    fn pressed_set(&self, args: &BTreeMap<String, Value>) -> Result<(String, RecordWrite), Error> {
        let model = &self.revision.identity;
        let set = SavedSet::pressed(args, model)?;
        self.check_set_name(&set.name, args.get(REPLACE) == Some(&Value::Bool(true)))?;
        let name = saved_set_record(&set.name);
        self.free(&BTreeSet::from([name.clone()]))?;
        let value = RecordValue { payload: set.payload(model, &self.revision), provenance: SET_SAVE_ROW.to_owned() };
        Ok((set.digest(model), RecordWrite { name, value: Some(value) }))
    }

    /// `set.save` as the solver's own press, where no program serves the row: the set is saved at once, as one step of the
    /// desk ([`crate::sets`]).
    fn save_set(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        let (result, write) = self.pressed_set(args)?;
        let writes = self.checked_writes(SET_SAVE_ROW, &result, Cow::Owned(vec![write]))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(Meta::of(caller, invocation, request), job, writes, None);
        self.transact(adoption)
    }

    /// A save under `name` when the name holds a saved set is refused with `KN5:input.saved_set_exists`, unless it
    /// carries `replace: true` (U1-057; draft).
    fn check_set_name(&self, name: &str, replace: bool) -> Result<(), Error> {
        if replace || self.record(&saved_set_record(name)).is_none() {
            return Ok(());
        }
        let detail = format!("a saved set is named `{name}`; a save with `replace: true` replaces it");
        Err(Error::new(code::SAVED_SET_EXISTS, detail))
    }
}

/// A kind of records that one row writes, or a few of one kind.
#[derive(Clone, Copy)]
struct Owned {
    prefix: &'static str,
    rows: &'static [&'static str],
    /// Where the solver's own words stand in the payload: the members on the way there, `*` for each one. What a log leaves
    /// out is counted by them ([`own_words`]); what may pass into a log is the converter's own list.
    words: &'static [&'static str],
}

/// The kinds of records that have rows of their own. No other row writes a record under their prefixes.
const OWNERS: [Owned; 22] = [
    Owned { prefix: START, rows: &[START], words: &[] },
    Owned { prefix: STOP, rows: &[STOP], words: &[] },
    Owned { prefix: SAVED_SET_PREFIX, rows: &[SET_SAVE_ROW], words: &[] },
    Owned { prefix: GRIP_PREFIX, rows: &[GRIP_REBIND_ROW], words: &[] },
    Owned { prefix: MACRO_PREFIX, rows: &[MACRO_SAVE_ROW, variants::CREATE], words: &[] },
    Owned { prefix: NOTE_PREFIX, rows: &[MACRO_METADATA_ROW], words: &["note"] },
    Owned { prefix: SOLVE_NOTE_PREFIX, rows: &[SOLVE_NOTE_ROW], words: &["text"] },
    Owned { prefix: MARK_PREFIX, rows: &[SAVE_ROW], words: &["name"] },
    Owned { prefix: goals::PREFIX, rows: &goals::ROWS, words: &["name", "done"] },
    Owned { prefix: branches::PREFIX, rows: &branches::ROWS, words: &["name"] },
    Owned { prefix: locks::PREFIX, rows: &locks::WRITERS, words: &["name"] },
    Owned { prefix: locks::BLOCK_PREFIX, rows: &locks::BLOCK_WRITERS, words: &[] },
    Owned { prefix: plan::PREFIX, rows: &plan::WRITERS, words: &["tomorrow", "orbits.*.note"] },
    Owned { prefix: next::RECORD, rows: &next::ROWS, words: &[] },
    Owned { prefix: frame::RECORD, rows: &frame::ROWS, words: &[] },
    Owned { prefix: block_reference::PREFIX, rows: &block_reference::ROWS, words: &[] },
    Owned { prefix: sockets::PREFIX, rows: &sockets::ROWS, words: &[] },
    Owned { prefix: endgame::PREFIX, rows: &endgame::WRITERS, words: &[] },
    Owned { prefix: reference::PREFIX, rows: &reference::ROWS, words: &[] },
    Owned { prefix: crate::recording::STRETCH_PREFIX, rows: &stretches::ROWS, words: &["name"] },
    Owned { prefix: BOX_PREFIX, rows: &[BOX_ROW], words: &[] },
    Owned {
        prefix: forms::CLAIM_PREFIX,
        rows: &[CLAIM_MAKE_ROW, CLAIM_EDIT_ROW],
        words: &["sentence", "assumes.*", "tried.*.text", "pictures.*.caption"],
    },
];

fn owned(name: &str) -> Option<Owned> {
    OWNERS.into_iter().find(|kind| name.starts_with(kind.prefix))
}

/// Whether a press of `row` may take the record `name` away: its action has a write without a value. The reader of the journal
/// takes such a write from these rows and no other ([`Transaction::from_json`]). Every other row that lets something go
/// writes a payload that says so, as a role that was let go is null.
pub(crate) fn takes_away(row: &str, name: &str) -> bool {
    row == BOX_ROW && name.starts_with(BOX_PREFIX)
}

/// Whether the row of this name writes a record.
type Writes = fn(&str) -> bool;

/// The other records whose form a row of the table gives: the name, or its beginning where it ends with `/`, and whether a
/// row writes them. Some of these names are free, so another row may have written one too, with any value.
const OTHERS: [(&str, Writes); 18] = [
    (START_RECORD, lifecycle::commit_row),
    (things::PREFIX, |row| row == things::ROW),
    (solving::TARGET, |row| drafts(row) || roles::writes(row, solving::TARGET)),
    (solving::PHASE_PREFIX, drafts),
    (roles::ORBIT, |row| roles::writes(row, roles::ORBIT)),
    (roles::BUFFERS[0], |row| roles::writes(row, roles::BUFFERS[0])),
    (roles::BUFFERS[1], |row| roles::writes(row, roles::BUFFERS[1])),
    (filter::FILTER_APPLY_RECORD, |row| filter::filter_record_owner_allows(row, filter::FILTER_APPLY_RECORD)),
    (filter::FILTER_DRAFT_RECORD, |row| filter::filter_record_owner_allows(row, filter::FILTER_DRAFT_RECORD)),
    (filter::FILTER_SAVED_PREFIX, |row| row == filter::FILTER_SAVE_ROW),
    (filter::STRUCTURE_LAYER_ROW, |row| row == filter::STRUCTURE_LAYER_ROW),
    (OVERLAY_RECORD, |row| customisation::CUSTOMISATION_ROWS.contains(&row)),
    (LAYOUT_RECORD, |row| customisation::CUSTOMISATION_ROWS.contains(&row)),
    (HAND, |row| row == customisation::LAYOUT_SET_ROW),
    (JUMBLE_SCRAMBLE_RECORD, |row| row == JUMBLE_SCRAMBLE_ROW),
    (crate::recording::DRAFT_PREFIX, |row| row == crate::recording::RECORDING_CONVERT_ROW),
    (crate::recording::SOURCE_PREFIX, |row| row == crate::recording::RECORDING_CONVERT_ROW),
    (RESEARCH_PREFIX, |row| row.starts_with(RESEARCH_PREFIX)),
];

/// The record with which a solve begins.
const START_RECORD: &str = "session/start";
/// The records of the research runs, which their served rows write.
const RESEARCH_PREFIX: &str = "research.";

/// Every kind of records whose form a row of the table gives: its name, or the beginning of its names where it ends with `/`
/// or `.`. All other records have free names, and whoever writes one gives it any value.
pub fn record_kinds() -> impl Iterator<Item = &'static str> {
    OWNERS.into_iter().map(|kind| kind.prefix).chain(OTHERS.map(|(kind, _)| kind))
}

/// Whether `row` is one that gives the record `name` its form ([`record_kinds`]). Another row may have written it while the
/// name was free, or where it still is.
pub fn gives_its_form(row: &str, name: &str) -> bool {
    if row == crate::documents::MACRO_IMPORT_ROW {
        return name.starts_with(MACRO_PREFIX) || name.starts_with(NOTE_PREFIX);
    }
    if row == things::ROW {
        return things::keeps(name);
    }
    let other = || OTHERS.iter().find(|(kind, _)| is_of(name, kind)).is_some_and(|(_, writes)| writes(row));
    owned(name).map_or_else(other, |kind| kind.rows.contains(&row))
}

/// Whether the record `name` is of the kind `kind` of [`record_kinds`].
pub fn is_of(name: &str, kind: &str) -> bool {
    name == kind || (kind.ends_with(['/', '.']) && name.starts_with(kind))
}

/// How many texts of the solver's own words the record `name` holds, `None` for one of a kind that has none. Such a record
/// stays in the solve and in its backup.
pub fn own_words(name: &str, payload: Option<&Value>) -> Option<usize> {
    fn count(value: &Value, way: &[&str]) -> usize {
        match (way, value) {
            ([], Value::String(text)) => usize::from(!text.is_empty()),
            (["*", way @ ..], Value::Array(list)) => list.iter().map(|one| count(one, way)).sum(),
            (["*", way @ ..], Value::Object(members)) => members.values().map(|one| count(one, way)).sum(),
            ([member, way @ ..], Value::Object(members)) => members.get(*member).map_or(0, |one| count(one, way)),
            _ => 0,
        }
    }
    let kind = owned(name).filter(|kind| !kind.words.is_empty())?;
    let texts = |way: &&str| payload.map_or(0, |payload| count(payload, &way.split('.').collect::<Vec<_>>()));
    Some(kind.words.iter().map(texts).sum())
}

/// A record name that no other row writes ([`CommandLayer::may_write`]), and that `workspace.set` and `worksheet.save`
/// refuse before they read anything: a name under `set/`, which only a `set.save` completion
/// writes ([`crate::sets`]; draft), under `grip/`, which only `grip.rebind` writes ([`crate::grip`]), under
/// `macro/`, which only `macro.save` and `macro.variant.create` write ([`crate::macros`]), or under `overlay/`, which
/// only a confirmed customisation writes ([`crate::customisation`]).
fn reserved_name(name: &str) -> Result<(), Error> {
    if name == JUMBLE_SCRAMBLE_RECORD {
        return Err(Error::new(
            code::ARGUMENT_FORM,
            format!("`{JUMBLE_SCRAMBLE_RECORD}` is reserved; only `{JUMBLE_SCRAMBLE_ROW}` writes it"),
        ));
    }
    if solving::reserved(name) {
        return Err(Error::new(code::ARGUMENT_FORM, "only the solving rows write the current target and draft"));
    }
    if roles::reserved(name) {
        return Err(Error::new(code::ARGUMENT_FORM, "only the role rows write the working orbit and the buffers"));
    }
    if name.starts_with(things::PREFIX) {
        let detail =
            format!("a name under `{}` is reserved; only the start of a practice copy writes it", things::PREFIX);
        return Err(Error::new(code::ARGUMENT_FORM, detail));
    }
    if name.starts_with(OVERLAY_PREFIX) {
        let detail = format!("a name under `{OVERLAY_PREFIX}` is reserved; only a confirmed customisation writes it");
        return Err(Error::new(code::ARGUMENT_FORM, detail));
    }
    if filter::is_reserved_filter_record(name) {
        return Err(Error::new(code::ARGUMENT_FORM, format!("`{name}` is reserved for its owning filter row")));
    }
    match owned(name) {
        Some(Owned { prefix, rows, .. }) => {
            let rows = rows.join("` or `");
            Err(Error::new(
                code::ARGUMENT_FORM,
                format!("a name under `{prefix}` is reserved; only `{rows}` writes it"),
            ))
        }
        None => Ok(()),
    }
}

/// Whether `row` writes the draft or the Target, apart from the roles' rows ([`roles::writes`]).
fn drafts(row: &str) -> bool {
    solving::row(row) || setups::row(row) || compose::row(row)
}

/// Whether `transaction` is a write of the row that owns the reserved record `name` ([`reserved_name`]).
fn owns_name(transaction: &Transaction, name: &str) -> bool {
    if transaction.row == things::ROW {
        return things::keeps(name);
    }
    if name == HAND {
        return hand_record(transaction);
    }
    if name == JUMBLE_SCRAMBLE_RECORD {
        return transaction.row == JUMBLE_SCRAMBLE_ROW;
    }
    if filter::is_reserved_filter_record(name) {
        return filter::filter_record_owner_allows(&transaction.row, name);
    }
    let goes = roles::goes(&transaction.row) && solving::reserved(name);
    if roles::row(&transaction.row) || roles::reserved(name) || goes {
        return roles::owns(transaction, name);
    }
    if solving::reserved(name) {
        return drafts(&transaction.row);
    }
    if transaction.row == crate::documents::MACRO_IMPORT_ROW {
        return name.starts_with(MACRO_PREFIX) || name.starts_with(NOTE_PREFIX);
    }
    match owned(name) {
        Some(kind) => kind.rows.contains(&&*transaction.row),
        None => name.starts_with(OVERLAY_PREFIX) && matches!(customisation::change_in(transaction), Ok(Some(_))),
    }
}

fn hand_record(t: &Transaction) -> bool {
    t.row == customisation::LAYOUT_SET_ROW
        && t.kind == TransactionKind::Workspace
        && !t.confirm
        && matches!(t.records.as_slice(), [RecordWrite { name, value: Some(v) }]
            if name == HAND && v.provenance == HAND && hand_data(&v.payload)
                && t.result.as_ref() == Some(&digest(&v.payload)))
}

/// Whether record `name` is the applied grip map's or the macro base's, which only their own rows write
/// (EV4.8, EV4.9).
fn reserved_by_row(name: &str) -> bool {
    name == JUMBLE_SCRAMBLE_RECORD
        || name.starts_with(GRIP_PREFIX)
        || name.starts_with(MACRO_PREFIX)
        || solving::reserved(name)
        || roles::reserved(name)
}

/// Whether a stored record write of `name` with `value` is one the live path makes (EV4.8, EV4.9; B7): a write of
/// `grip/` or `macro/`, and a write under `grip.rebind` or `macro.save`, come only from that row, from the shell, to
/// its own record with a value that reads; a `macro.save` write also carries its stored confirmation. A macro's block
/// is an inline word's, or, for a stored word or a phase of the draft, the one that follows from the record its source
/// names, which the replay holds at this point of the journal at the content digest the source pins, with the macro's
/// letters that record's word (BND.32; [`library`]). The reason, otherwise.
fn reserved_write(
    stored: &Transaction,
    name: &str,
    value: &RecordValue,
    layer: &CommandLayer<impl Store>,
) -> Result<(), String> {
    if solving::reserved(name) || solving::row(&stored.row) {
        return layer.replay_solving(stored, name, value);
    }
    if roles::judges(&stored.row, name) {
        return layer.replay_role(stored, name, value);
    }
    if stored.row == MACRO_METADATA_ROW || macro_notes::read(name, value).is_some() {
        return layer.replay_macro_note(stored, name, value);
    }
    if sockets::row(&stored.row) || sockets::read(name, value).is_some() {
        return layer.replay_sockets(stored, name, value);
    }
    if endgame::row(&stored.row) || endgame::read(name, value).is_some() {
        return layer.replay_endgame(stored, name, value);
    }
    if reference::row(&stored.row) || reference::read(name, value).is_some() {
        return layer.replay_reference(stored, name, value);
    }
    if variants::row(&stored.row) {
        return layer.replay_variant(stored, name, value);
    }
    if compose::row(&stored.row) {
        return Err(format!("a write of `{name}` alone under `{}`", stored.row));
    }
    let grip = name.starts_with(GRIP_PREFIX) || stored.row == GRIP_REBIND_ROW;
    let saved = name.starts_with(MACRO_PREFIX) || stored.row == MACRO_SAVE_ROW;
    if !grip && !saved {
        return Ok(());
    }
    let shell = matches!(stored.caller, Caller::Shell);
    let admitted = if grip {
        shell
            && stored.row == GRIP_REBIND_ROW
            && name == SLOT_MAP_RECORD
            && value.provenance == SLOT_MAP_PROVENANCE
            && SlotMap::from_payload(&value.payload).is_some()
    } else {
        let read = Macro::from_payload(&value.payload);
        shell
            && stored.row == MACRO_SAVE_ROW
            && stored.confirm
            && read
                .is_some_and(|read| macro_record(&read.name) == name && layer.macro_as_saved(&read, &value.provenance))
    };
    match admitted {
        true => Ok(()),
        false => Err(format!("a write of `{name}` under `{}` that no rebind or macro save makes", stored.row)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{MemoryStore, Shell};

    /// Never: a file of this crate or of the research rows names a kind of records that [`record_kinds`] does not have. A kind
    /// is named by a constant with its beginning, which ends with `/`, or by one that ends with `RECORD`.
    #[test]
    fn every_kind_of_records_is_in_the_list() {
        // The entry of a saved set, which its completion keeps under `set/`, and what the host grants a claim's pictures as.
        let others = [crate::sets::SET_SAVE_RECORD, "picture/"];
        let mut folders: Vec<std::path::PathBuf> = vec!["src".into(), "../c600-research/src".into()];
        let mut found = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(&folder)).unwrap() {
                let path = folder.join(entry.unwrap().file_name());
                if path.extension().is_none() {
                    folders.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(&path)).unwrap();
                for line in text.lines() {
                    let Some((_, constant)) = line.split_once("const ") else { continue };
                    let Some((name, value)) = constant.split_once(": &str = \"") else { continue };
                    let Some((value, "")) = value.split_once("\";") else { continue };
                    if !(value.ends_with('/') || name.ends_with("RECORD")) || others.contains(&value) {
                        continue;
                    }
                    let listed = record_kinds().any(|kind| is_of(value, kind) || kind.starts_with(value));
                    assert!(listed, "{}: `{value}` is no kind of records in the list", path.display());
                    found += 1;
                }
            }
        }
        assert!(found > 20, "{found}");
    }

    const SECRET: [u8; 32] = [7; 32];
    const TOOL: &str = "tool.propose";

    fn layer() -> (CommandLayer, Shell) {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
        let k = Arc::new(Kernel::load(&assets).expect("the model in assets/ loads"));
        let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
        let table = Table::h08().with_drafts();
        let mut layer =
            CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
        let overlay = Overlay { module: "tools/propose".into(), entry: "run".into() };
        layer.register_overlay(TOOL, Kind::Query, &[], overlay).unwrap();
        layer.set_program_capacity(3);
        (layer, Shell::new(Secret::fixed(SECRET), "shell"))
    }

    #[test]
    fn every_native_handler_excludes_overlays_even_without_host_services() {
        let (layer, _) = layer();
        let mut table = Table::h08().with_drafts();
        for row in layer.table().rows() {
            // Customisation handlers are explicitly fallbacks for unserved rows, and so is the solver's own `set.save`.
            if customisation::native(row) || row.id == SET_SAVE_ROW || layer.native_gates(row) == Ok(None) {
                continue;
            }
            let overlay = Overlay { module: "tools/test".into(), entry: "run".into() };
            assert!(table.serve_row(&row.id, overlay).is_err(), "native row {} accepted an overlay", row.id);
        }
    }

    /// The tool's row, invoked on `caller`'s channel; the host takes the job.
    fn tool(layer: &mut CommandLayer, caller: &Caller, command: &str) -> ProgramJob {
        let invocation = Invocation {
            command: command.to_owned(),
            row: TOOL.to_owned(),
            args: json::object([]),
            token: None,
            epoch: layer.revision().epoch,
            budget: Some(Budget::CEILING),
        };
        let receipt = layer.invoke(caller, invocation);
        assert!(matches!(receipt.status, Status::Running(_)), "{caller:?}: {:?}", receipt.status);
        layer.take_program_job().expect("the tool's job")
    }

    /// A record under a prefix of [`OWNERS`] is written by the rows that the prefix belongs to and by no other: no row of
    /// the table, no tool's row, neither by a press nor by what a job gives back. An import brings macros with their
    /// notes.
    #[test]
    fn a_reserved_prefix_is_written_by_its_own_rows_alone() {
        let (mut layer, mut shell) = layer();
        shell.invoke(&mut layer, TOOL, json::object([])).unwrap();
        let mut job = layer.take_program_job().expect("the tool's job");
        let mut rows: Vec<String> = layer.table().rows().map(|row| row.id.clone()).collect();
        rows.push("tool.m.other".into());
        assert_eq!(rows.len(), 244, "the table's rows and two of a tool");
        let value = RecordValue { payload: Value::Int(1), provenance: "block".into() };
        let meta = |row: &str| Meta {
            caller: Caller::Shell,
            command: "c".into(),
            row: row.to_owned(),
            request: "r".into(),
            confirm: true,
            stored: None,
        };
        for Owned { prefix, rows: owners, .. } in OWNERS {
            for row in &rows {
                let owned = owners.contains(&&**row);
                let imported =
                    row == crate::documents::MACRO_IMPORT_ROW && [MACRO_PREFIX, NOTE_PREFIX].contains(&prefix);
                for name in [format!("{prefix}x"), format!("{prefix}x/y")] {
                    let mut adoption = layer.plan_record(meta(row), name.clone(), value.clone());
                    for kind in [TransactionKind::Record, TransactionKind::Workspace] {
                        adoption.transaction.kind = kind;
                        let written = layer.may_write(&adoption);
                        assert_eq!(written.is_ok(), owned || imported, "{row} writes {name}: {written:?}");
                    }
                    job.row.clone_from(row);
                    let records = [(name.clone(), value.clone())].into();
                    let output = JobOutput { value: Value::Null, views: Vec::new(), records };
                    let given = layer.workspace_writes(&job, output).is_ok();
                    assert!(!given || owned, "a job of {row} gives {name}");
                    assert!(given || prefix != forms::CLAIM_PREFIX || !owned, "{row}'s entry writes the claim {name}");
                }
            }
        }
    }

    /// Never: a row may write one of the solver's roles, a phase of the draft or a scramble, and the list of what gives a
    /// record its form does not know it, so that a log would take the record for a free one and leave it out.
    #[test]
    fn a_row_that_may_write_a_record_of_the_solving_gives_it_its_form() {
        let (layer, _) = layer();
        let value = RecordValue { payload: Value::Int(1), provenance: "block".into() };
        let meta = |row: &str| Meta {
            caller: Caller::Shell,
            command: "c".into(),
            row: row.to_owned(),
            request: "r".into(),
            confirm: true,
            stored: None,
        };
        let names = OTHERS.map(|(kind, _)| if kind.ends_with('/') { format!("{kind}Core") } else { kind.to_owned() });
        let (mut found, mut apart) = (0, Vec::new());
        for name in names.iter().filter(|name| reserved_by_row(name)) {
            for row in layer.table().rows() {
                let mut adoption = layer.plan_record(meta(&row.id), name.clone(), value.clone());
                adoption.transaction.kind = TransactionKind::Workspace;
                let writes = layer.may_write(&adoption).is_ok();
                found += usize::from(writes);
                if writes != gives_its_form(&row.id, name) {
                    apart.push(format!("{} {name}: {writes}", row.id));
                }
            }
        }
        assert!(found > 20 && apart.is_empty(), "{found} {apart:#?}");
    }

    #[test]
    fn a_run_name_names_a_job_only_in_its_one_form() {
        assert_eq!(ProgramJob::job_of("job-0"), Some(0));
        assert_eq!(ProgramJob::job_of("job-17"), Some(17));
        for name in
            ["job-", "job-+1", "job-01", "job--1", "job-1 ", " job-1", "Job-1", "job-1x", "job-18446744073709551616"]
        {
            assert_eq!(ProgramJob::job_of(name), None, "{name:?}");
        }
        for name in ["shell", "runtime/job-1", "tool-run", ""] {
            assert_eq!(ProgramJob::job_of(name), None, "{name:?}");
        }
    }

    #[test]
    fn a_run_is_inside_a_solver_command_only_while_its_chain_reaches_the_shell() {
        let (mut layer, mut shell) = layer();
        let receipt = shell.invoke(&mut layer, TOOL, json::object([])).unwrap();
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        let outer = layer.take_program_job().expect("the solver's tool job");
        assert!(layer.inside_solver_command(&outer.run()));

        // A job the solver's run invoked is inside too; a job a stray run invoked is not.
        let inner = tool(&mut layer, &Caller::Runtime { run: outer.run() }, "inner/1");
        assert!(layer.inside_solver_command(&inner.run()));
        let stray = tool(&mut layer, &Caller::Runtime { run: "stray".into() }, "stray/1");
        assert!(!layer.inside_solver_command(&stray.run()));
        assert!(!layer.inside_solver_command("stray"));
        assert!(!layer.inside_solver_command("job-999"), "a job the layer never admitted");

        // A chain that does not get older is not followed.
        let older = inner.job.min(outer.job);
        layer.running.get_mut(&older).expect("running").caller = Caller::Runtime { run: inner.run() };
        assert!(!layer.inside_solver_command(&inner.run()), "a cycle is not inside");
        layer.running.get_mut(&older).expect("running").caller = Caller::Shell;

        // When the host reports the solver's job, its run and the run it invoked are no longer inside.
        layer.finish_program_job(outer.job, Ok(Value::Null)).expect("reported");
        assert!(!layer.inside_solver_command(&outer.run()));
        assert!(!layer.inside_solver_command(&inner.run()));
    }

    /// An undo of a pose move whose exact inverse the pinned menu does not hold (draft) adopts the jumbling journal's
    /// replay from solved to its target ([`CommandLayer::replayed_poses`]), where an undo by the inverse derives one
    /// step from the head's value ([`CommandLayer::pose_word`]). A menu record must be inverse-closed, so no row
    /// reaches that branch; here it is taken after the first seventy and the first 320 records of the I_a fixture's
    /// jumbling journal, pressed as pose moves past the old chain bound of 64: at every target of the seventy, and at
    /// the solved root, moves 64, 65 and 300 and the head of the 320. Each replay has the chained value's pose digest
    /// and the same flat claim. Seventy undos through the row, by the inverse, reach the same poses again, each with
    /// the flat claim of its path from solved: the moves, then the inverse of each move undone so far. (A replay of a
    /// jumbled word costs some milliseconds a letter, so the longer chain replays at those points only.)
    #[test]
    fn an_undo_without_an_exact_inverse_reaches_the_chained_poses() {
        use c600_kernel::request::{self as wire, Binding as Press, MenuPin, Operation};
        const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
        const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let ctx = Arc::new(Context::load(&root.join("assets")).expect("the exact model loads"));
        let fixture = std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).expect("the I_a fixture");
        let fixture = json::parse(&fixture).expect("the I_a fixture is JSON");
        let records = fixture.get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
        let records = records.expect("the fixture's journal");
        for n in [70, 320] {
            let (mut layer, mut shell) = layer();
            let menu = Menu::from_record(&ctx, fixture.get("menu").expect("a menu")).expect("the pinned I_a menu");
            let (mut presses, mut steps) = (Vec::new(), Vec::new());
            for record in &records[..n] {
                let twist = Twist::from_record(&ctx, record).expect("a journal twist");
                steps.push(twist.clone());
                let items = menu.for_cap(&ctx, twist.grip).expect("the menu at the grip");
                let index = items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the menu");
                presses.push(Press {
                    request: wire::menu_request(SET, ORDER, index as u64),
                    cap: twist.grip as u32,
                    operation: Operation::MenuDirect,
                    menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
                });
            }
            layer.pin_menu(ctx.clone(), menu).unwrap();
            let revision = layer.revision().to_json();
            let entered = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", revision)])).unwrap();
            assert!(matches!(entered.status, Status::Committed(_)), "{n}: {:?}", entered.status);

            // Each node with its chained value's pose digest and claim.
            let value = |layer: &CommandLayer| {
                let jumbled = layer.jumbled.as_ref().expect("Jumble is on");
                (layer.head, jumbled.digest.clone(), jumbled.derived.reachability().clone())
            };
            let mut chain = vec![value(&layer)];
            for (index, press) in presses.iter().enumerate() {
                let Value::Object(mut letter) = press.to_json() else { panic!("a binding is an object") };
                let cap = letter.remove("cap").expect("a binding has a cap");
                let revision = layer.revision().to_json();
                let args = json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", revision)]);
                let receipt = shell.invoke(&mut layer, JUMBLE_TWIST_ROW, args).unwrap();
                assert!(matches!(receipt.status, Status::Committed(_)), "{n}: move {index}: {:?}", receipt.status);
                chain.push(value(&layer));
            }

            let targets: Vec<usize> = if n == 70 { (0..=n).collect() } else { vec![0, 64, 65, 300, n] };
            for k in targets {
                let (node, digest, claim) = &chain[k];
                let replayed = layer.replayed_poses(*node).expect("the journal replays from solved");
                assert_eq!(&replayed.digest, digest, "{n}: the replay to move {k}");
                assert_eq!(replayed.derived.reachability(), claim, "{n}: the claim at move {k}");
            }
            // Seventy undos, to `low`; the path's claim at the first, at the old bound and at the last.
            let low = n - 70;
            for (k, (node, digest, _)) in chain.iter().enumerate().rev().skip(1).take(70) {
                let hint = layer.undo_hint(Direction::Undo).expect("an eligible undo");
                let undone =
                    shell.invoke(&mut layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
                assert!(matches!(undone.status, Status::Committed(_)), "{n}: the undo to {k}: {:?}", undone.status);
                let head = layer.jumbled.as_ref().expect("Jumble is on");
                assert_eq!((layer.head, &head.digest), (*node, digest), "{n}: the undo to move {k}");
                let undone = &steps[k];
                steps.push(Twist::new(&ctx, undone.grip, transpose(&undone.matrix)).expect("the exact inverse"));
                if [n - 1, 64, 63, low].contains(&k) {
                    let twists = layer.twists.as_ref().expect("the pinned menu");
                    let (path, _) = jumble::replay_poses(twists, &steps).expect("the path replays from solved");
                    assert_eq!(head.derived.reachability(), path.reachability(), "{n}: the undo's claim at move {k}");
                }
            }
        }
    }
}
