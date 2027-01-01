//! When a puzzle is finished (K2 SM-04; draft; owner, 25 December 2026: finished is every labelled sticker home, and the
//! colours alone restored are a smaller moment that says how many pieces are left).
//!
//! The layer keeps two things beside its head. It gives both in [`CommandLayer::completion`] and changes them only in
//! step 10, so a live action, a restart that settles an uncertain write and a reopen's replay all leave the same.
//!
//! - **The facts of the head**: complete, the colours restored, how many pieces are left, and each orbit's counts. A
//!   step reads again only the pieces it moved. With Jumble on they are the jumbled puzzle's own. The facts name the
//!   head they were counted at, and are `None` for any other head: unknown, never zero and never finished.
//! - **The moments of each solve**, which the kernel's [`MomentMachine`] gives from the recorded line. A solve begins
//!   at the session's start and at each new solve, reset, import and scramble. An undo past its beginning goes back to
//!   the solve before with what that one had earned, and so does a partial undo that steps back into the mixed puzzle
//!   of a reset; a redo comes forward again. Only a turn or a word the solver committed earns a moment: not an undo, a
//!   redo, a partial undo or a rollback, and not Jumble on or off. A practice copy earns none, for as long as the
//!   session lasts.
//! - **What came home in each solve** (K2 hook 4), by the labels: a turn that brings home a piece that no turn of the
//!   solve had found or left there earns [`MomentKind::PiecePlaced`], and one that so finishes an orbit
//!   [`MomentKind::OrbitFinished`]. Both keep the rules of the moments above, so what was home when the solve began earns
//!   nothing, and neither does a piece that was taken away and brought back.
//! - **Which blocks a turn joined** ([`super::blocks`]): a turn after which every member of a block of the solver stands
//!   right, and before which one did not, earns [`MomentKind::BlockJoined`], once in a solve for a block with these
//!   members. The solver made the block, so this holds in a solve that began finished as well; a practice copy earns none.
//!
//! The journal has no field for any of this. A scramble is told from a turn by what the journal says already: the
//! commit's literal word is that of a scramble which [`SCRAMBLE_ROW`] staged and which still stands in the draft. Each
//! such commit begins a solve from the state it leads to, also when the same scramble began one before.
//!
//! Nothing here ranks pieces, chooses one or proposes a move.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use c600_jumble::completion::{CompletionFacts, CompletionTotals, LeftPiece, OrbitCompletion, PieceIssue};
use c600_jumble::state::{EngineError, Pose, State};
use c600_jumble::{levels, Context};
use c600_kernel::completion::moments::{MomentMachine, MomentOutput, MomentStep, SolveStart, StateFacts, StepKind};
use c600_kernel::completion::{self as retained, CompletionTracker};
use c600_kernel::json::Value;
use c600_kernel::{Kernel, Recipe, Snapshot, ORBITS, PIECES};

use super::blocks::Stood;
use super::marks::RESTORE_ROW;
use super::scramble::{self, Scramble, JUMBLE_SCRAMBLE_RECORD, JUMBLE_SCRAMBLE_ROW, SCRAMBLE_ROW};
use super::{solving, CommandLayer, Tree, JUMBLE_WORD_ROW, PARTIAL_UNDO_ROW};
use crate::documents::LOG_IMPORT_ROW;
use crate::jumble::JUMBLE_TWIST_ROW;
use crate::macros::{literal_digest, Alphabet, MACRO_PREFIX};
use crate::receipt::Revision;
use crate::store::{Store, Transaction, TransactionKind};
use crate::twist::TWIST_ROW;

/// The moments of a solve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MomentKind {
    /// A piece is home by its labels for the first time in the solve, or several are.
    PiecePlaced,
    /// Every piece of a moving orbit is home by its labels, for the first time in the solve.
    OrbitFinished { orbit: i32 },
    /// Every colour is home and some pieces are not.
    ColoursRestored,
    /// Every labelled sticker is home.
    Complete,
    /// The last member of the solver's block `current` or `home` stands right ([`super::blocks`]).
    BlockJoined { block: &'static str },
}

impl MomentKind {
    pub fn name(self) -> &'static str {
        match self {
            MomentKind::PiecePlaced => "piece_placed",
            MomentKind::OrbitFinished { .. } => "orbit_finished",
            MomentKind::ColoursRestored => "colours_restored",
            MomentKind::Complete => "complete",
            MomentKind::BlockJoined { .. } => "block_joined",
        }
    }

    /// The block that the moment is of, `current` or `home`, or `None` for another moment.
    pub fn block(self) -> Option<&'static str> {
        match self {
            MomentKind::BlockJoined { block } => Some(block),
            _ => None,
        }
    }

    /// The orbit that the moment is of, or `None` for one of the whole puzzle.
    pub fn orbit(self) -> Option<i32> {
        match self {
            MomentKind::OrbitFinished { orbit } => Some(orbit),
            _ => None,
        }
    }
}

/// A moment that a committed turn earned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub kind: MomentKind,
    /// The action order of the turn.
    pub entry: u64,
    /// The action order that began its solve; 0 for the session's start.
    pub solve: u64,
    /// How many pieces the turn left away from home.
    pub left: usize,
}

/// Where the present solve stands ([`CommandLayer::completion`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionReading {
    /// The head that `facts` are of.
    pub revision: Revision,
    /// `None` when they are not known. The first row counts the 600 fixed centres (orbit -1), then orbits 0 to 34.
    pub facts: Option<CompletionFacts>,
    /// The action order that began the solve; 0 for the session's start.
    pub solve: u64,
    /// Whether the solve started mixed; only such a solve earns moments, but for the blocks that its turns joined.
    pub start: SolveStart,
    /// Whether the session is a practice copy, which earns none.
    pub practice: bool,
    /// The moments of the solve in the order they were earned: at most one for each orbit, one for each block with other
    /// members and one of each other kind. Of [`MomentKind::PiecePlaced`] it is the newest.
    pub moments: Vec<Moment>,
}

/// The pieces that are home, one bit each by their numbers, and the finished ones of the orbits 0 to 34, one bit each.
#[derive(Clone, Default)]
struct Home {
    pieces: Vec<u64>,
    orbits: u64,
}

impl Home {
    /// Adds what is home `now`. Says whether that is a piece more, and which orbits more are finished, one bit each.
    fn add(&mut self, now: &Home) -> (bool, u64) {
        self.pieces.resize(now.pieces.len(), 0);
        let mut placed = false;
        for (been, now) in self.pieces.iter_mut().zip(&now.pieces) {
            placed |= now & !*been != 0;
            *been |= now;
        }
        let finished = now.orbits & !self.orbits;
        self.orbits |= now.orbits;
        (placed, finished)
    }
}

/// What a solve has earned: the kernel's machine for the finished puzzle, and what its turns have found or left at home.
struct Earning {
    machine: MomentMachine,
    been: Home,
}

/// The action since which an orbit has stayed finished, or `None` while it is not.
pub(super) type Since = Option<u64>;

/// What an action did that put another solve in the place of the present one.
struct Turnover {
    before: u64,
    after: u64,
    /// The orbits as the solve before had them.
    left: Option<Vec<Since>>,
}

/// A scramble that an action staged: what it says of itself, and the literal digest of its word.
struct Staged {
    made: Scramble,
    literal: String,
}

/// What the layer keeps of all this.
pub(super) struct Completion {
    /// The facts of the retained state, which stands still while Jumble is on.
    labels: Option<CompletionTracker<'static>>,
    /// The facts of the poses, while Jumble is on.
    poses: Option<PoseCount>,
    /// Which of the two the head has.
    jumbled: bool,
    /// The digest of the state that the facts are of.
    at: String,
    /// What is home in that state, or `None` when the facts are not known.
    home: Option<Home>,
    /// The solves that the present line or a redo can reach, by the action order that began each.
    solves: BTreeMap<u64, Earning>,
    /// The actions that changed the present solve, by their order: every beginning, and some partial undos.
    turnovers: BTreeMap<u64, Turnover>,
    /// The solves in which the changes were made that stand in another history than the moves, by their order. Such a
    /// change can be made while a beginning is undone that a redo brings back, so its number does not say its solve.
    beside: BTreeMap<u64, u64>,
    pub(super) solve: u64,
    /// The present solve after each action that changed it, undo and redo included, in the order of the journal. Nothing
    /// is ever taken out, so a reader of the journal knows the solve of each action without playing it.
    pub(super) present: Vec<(u64, u64)>,
    /// Whether the session is a practice copy: from the action that made it one on, whatever is undone or begun later.
    pub(super) practice: bool,
    /// Every moment the session earned, oldest first; of [`MomentKind::PiecePlaced`] only the newest of each solve.
    earned: Vec<Moment>,
    /// The scrambles by the action that staged each.
    staged: BTreeMap<u64, Staged>,
    /// The commits of a staged scramble's word, each with the action that staged it.
    scrambles: BTreeMap<u64, u64>,
    /// The resets that made turns.
    resets: BTreeSet<u64>,
    /// The solves that an import began.
    pub(super) imports: BTreeSet<u64>,
    /// The rows of the facts at the head: the fixed centres and the orbits 0 to 34. When the facts are lost these are too,
    /// until another solve begins.
    finished: Option<Vec<Since>>,
    /// What an action of the moves changed of them: the row, and since when before and after.
    finishes: BTreeMap<u64, Vec<(usize, Since, Since)>>,
    /// The rows as each action of the moves left them. The solver can go back to every step, and most steps share them
    /// with the one before.
    stood: BTreeMap<u64, Arc<Option<Vec<Since>>>>,
    /// The macros in a commit's word, where the journal tells them ([`CommandLayer::named_macros`]).
    pub(super) macros: BTreeMap<u64, BTreeSet<String>>,
    /// The two blocks of the solver as they stand at the head, in the order of [`super::blocks::BLOCKS`].
    pub(super) blocks: [Stood; 2],
    /// The blocks that a turn joined: the solve, and the digest of the block's members.
    joined: BTreeSet<(u64, &'static str, String)>,
    /// The solver's words that the newest write of a record took the place of ([`super::solve_record`]).
    pub(super) earlier: BTreeMap<String, String>,
}

impl Completion {
    /// The facts and the first solve of a session that starts at `initial`.
    pub(super) fn at(kernel: &Arc<Kernel>, initial: &Snapshot) -> Completion {
        let mut kept = Completion {
            labels: None,
            poses: None,
            jumbled: false,
            at: String::new(),
            home: None,
            solves: BTreeMap::new(),
            turnovers: BTreeMap::new(),
            beside: BTreeMap::new(),
            solve: 0,
            present: Vec::new(),
            practice: false,
            earned: Vec::new(),
            staged: BTreeMap::new(),
            scrambles: BTreeMap::new(),
            resets: BTreeSet::new(),
            imports: BTreeSet::new(),
            finished: None,
            finishes: BTreeMap::new(),
            stood: BTreeMap::new(),
            macros: BTreeMap::new(),
            blocks: Default::default(),
            joined: BTreeSet::new(),
            earlier: BTreeMap::new(),
        };
        kept.follow_labels(kernel, initial);
        kept.begin(0, StepKind::New, kept.state_facts());
        kept.settle(0, None, None, kept.facts());
        kept
    }

    fn follow_labels(&mut self, kernel: &Arc<Kernel>, state: &Snapshot) {
        (self.poses, self.jumbled) = (None, false);
        self.labels = match self.labels.take() {
            Some(mut kept) => kept.follow(state).is_ok().then_some(kept),
            None => CompletionTracker::shared(kernel.clone(), state).ok(),
        };
        self.at = state.digest().to_owned();
        self.home = self.stands_home();
    }

    fn follow_poses(&mut self, ctx: Option<&Context>, state: &State, digest: &str) {
        let mut kept = self.poses.take().unwrap_or_else(PoseCount::solved);
        self.poses = ctx.and_then(|ctx| kept.follow(ctx, state).ok()).map(|()| kept);
        self.jumbled = true;
        self.at = digest.to_owned();
        self.home = self.stands_home();
    }

    fn facts(&self) -> Option<CompletionFacts> {
        match self.jumbled {
            true => self.poses.as_ref().map(PoseCount::facts),
            false => self.labels.as_ref().map(|kept| from_retained(&kept.facts())),
        }
    }

    fn state_facts(&self) -> Option<StateFacts> {
        self.facts().as_ref().map(StateFacts::from)
    }

    /// What is home in the state that the facts are of.
    fn stands_home(&self) -> Option<Home> {
        let mut home = Home { pieces: vec![0; PIECES.div_ceil(64)], orbits: 0 };
        for row in self.facts()?.orbits.iter().filter(|row| row.orbit >= 0 && row.home == row.pieces) {
            home.orbits |= 1 << row.orbit;
        }
        let mut put = |(piece, stands): (usize, bool)| home.pieces[piece / 64] |= u64::from(stands) << (piece % 64);
        match self.jumbled {
            true => self.poses.as_ref()?.flags.iter().map(|flags| flags & HOME != 0).enumerate().for_each(&mut put),
            false => self.labels.as_ref()?.homes().enumerate().for_each(&mut put),
        }
        Some(home)
    }

    /// Begins a solve at the action `order` in a state with these facts. In a practice copy its machine is told of no
    /// start.
    fn begin(&mut self, order: u64, kind: StepKind, after: Option<StateFacts>) {
        self.practice |= kind == StepKind::Practice;
        let mut machine = MomentMachine::new();
        if !self.practice {
            machine.step(MomentStep { kind, before: None, after });
        }
        self.solves.insert(order, Earning { machine, been: self.home.clone().unwrap_or_default() });
        if kind == StepKind::Import {
            self.imports.insert(order);
        }
        if order != self.solve {
            self.turn_over(order, order);
        }
    }

    /// Makes `after` the present solve, by the action `order`.
    fn turn_over(&mut self, order: u64, after: u64) {
        self.turnovers.insert(order, Turnover { before: self.solve, after, left: self.finished.clone() });
        self.solve = after;
    }

    /// The solve that the action `order` on the line is in: an undo or a new action drops the beginnings that only a redo
    /// could reach, so it is the one of the last beginning up to it.
    pub(super) fn solve_at(&self, order: u64) -> u64 {
        self.turnovers.range(..=order).next_back().map_or(0, |(_, over)| over.after)
    }

    /// The solve in which the action `order` of any history was made.
    fn made_in(&self, order: u64) -> u64 {
        self.beside.get(&order).copied().unwrap_or_else(|| self.solve_at(order))
    }

    /// The action `order` goes from the moves to another history, which has no line, and stays of its solve.
    pub(super) fn leave_line(&mut self, order: u64) {
        self.beside.insert(order, self.solve_at(order));
    }

    pub(super) fn start_of(&self, solve: u64) -> SolveStart {
        self.solves.get(&solve).map_or(SolveStart::Unknown, |earning| earning.machine.start())
    }

    /// The orbits before the action `order`, which has left them as `finished`.
    fn before(&self, order: u64, mut finished: Option<Vec<Since>>) -> Option<Vec<Since>> {
        if let Some(over) = self.turnovers.get(&order) {
            return over.left.clone();
        }
        for (finished, changed) in finished.iter_mut().zip(self.finishes.get(&order)) {
            changed.iter().for_each(|&(row, before, _)| finished[row] = before);
        }
        finished
    }

    /// Follows the new action `order` to the orbits that are finished with these facts. One that goes back into the entry
    /// `inside` finishes nothing itself: the orbits are again as that entry's first turns left them. One that leads to
    /// another step, by a return to a mark or a move to a line, takes them as they were there: `there`.
    fn settle(
        &mut self,
        order: u64,
        inside: Option<u64>,
        there: Option<Option<Vec<Since>>>,
        facts: Option<CompletionFacts>,
    ) {
        let left = self.finished.take();
        let begun = || self.solves.contains_key(&order).then(|| vec![None; 36]);
        let undone = || inside.map_or_else(|| left.clone(), |entry| self.before(entry, self.stood_at(entry)));
        let kept = there.unwrap_or_else(undone).or_else(begun);
        if let Some((mut finished, facts)) = kept.zip(facts) {
            for (since, row) in finished.iter_mut().zip(&facts.orbits) {
                *since = (row.home == row.pieces).then(|| since.unwrap_or(inside.unwrap_or(order)));
            }
            let before = |row: usize| left.as_ref().and_then(|left| left[row]);
            let changed = finished.iter().enumerate().map(|(row, after)| (row, before(row), *after));
            self.finishes.insert(order, changed.filter(|(_, before, after)| before != after).collect());
            self.finished = Some(finished);
        }
        let shared = self.stood.last_key_value().map(|(_, last)| last).filter(|last| ***last == self.finished);
        let stood = shared.cloned().unwrap_or_else(|| Arc::new(self.finished.clone()));
        self.stood.insert(order, stood);
    }

    /// The orbits as the action `order` of the moves left them.
    pub(super) fn stood_at(&self, order: u64) -> Option<Vec<Since>> {
        self.stood.get(&order).and_then(|stood| (**stood).clone())
    }

    /// Takes the solver's committed action `order` to what the present solve has earned: the facts before and after it, and
    /// `was`, what was home before it, or `None` when that is not known or nothing moved, and the blocks that it `joined`. A
    /// practice copy earns nothing.
    fn turn(
        &mut self,
        order: u64,
        before: Option<StateFacts>,
        after: Option<StateFacts>,
        was: Option<Home>,
        joined: Vec<(&'static str, String)>,
    ) {
        let solve = self.solve;
        let Some(earning) = self.solves.get_mut(&solve).filter(|_| !self.practice) else { return };
        let whole = earning.machine.step(MomentStep { kind: StepKind::Committed, before, after });
        let mut kinds = Vec::new();
        if let Some(was) = &was {
            earning.been.add(was);
        }
        let mut orbits = 0;
        if let Some(home) = &self.home {
            let (placed, finished) = earning.been.add(home);
            if was.is_some() && earning.machine.start() == SolveStart::Mixed {
                kinds.extend(placed.then_some(MomentKind::PiecePlaced));
                orbits = finished;
            }
        }
        for (block, members) in joined {
            if self.joined.insert((solve, block, members)) {
                kinds.push(MomentKind::BlockJoined { block });
            }
        }
        let orbits = (0..ORBITS as i32).filter(|orbit| orbits & 1 << orbit != 0);
        kinds.extend(orbits.map(|orbit| MomentKind::OrbitFinished { orbit }));
        match whole {
            MomentOutput::None(_) => {}
            MomentOutput::ColoursRestored { .. } => kinds.push(MomentKind::ColoursRestored),
            MomentOutput::Complete => kinds.push(MomentKind::Complete),
        }
        if kinds.contains(&MomentKind::PiecePlaced) {
            self.earned.retain(|moment| (moment.kind, moment.solve) != (MomentKind::PiecePlaced, solve));
        }
        let left = after.map_or(0, |facts| facts.left);
        self.earned.extend(kinds.into_iter().map(|kind| Moment { kind, entry: order, solve, left }));
    }
}

fn from_retained(facts: &retained::CompletionFacts) -> CompletionFacts {
    let row = |row: &retained::OrbitCompletion| OrbitCompletion {
        orbit: row.orbit,
        pieces: row.pieces,
        home: row.home,
        position_wrong: row.position_wrong,
        turned_in_place: row.turned_in_place,
        off_lattice: 0,
        colour_home: row.colour_home,
    };
    let orbits: Vec<OrbitCompletion> = facts.orbits.iter().map(row).collect();
    facts_of(orbits, facts.colours_restored)
}

/// The facts of a puzzle with these rows.
fn facts_of(orbits: Vec<OrbitCompletion>, colours_restored: bool) -> CompletionFacts {
    let mut totals = CompletionTotals::default();
    for row in &orbits {
        totals.pieces += row.pieces;
        totals.home += row.home;
        totals.position_wrong += row.position_wrong;
        totals.turned_in_place += row.turned_in_place;
        totals.off_lattice += row.off_lattice;
        totals.colour_home += row.colour_home;
    }
    let left = totals.pieces - totals.home;
    CompletionFacts { orbits, totals, complete: left == 0, colours_restored, left, off_lattice: totals.off_lattice }
}

/// A pose off the lattice, where a K⁺ element's number stands otherwise.
const OFF: u16 = u16::MAX;

const HOME: u8 = 1 << 0;
const MOVED: u8 = 1 << 1;
const TURNED: u8 = 1 << 2;
const OFF_LATTICE: u8 = 1 << 3;
const COLOURS: u8 = 1 << 4;

/// The jumbled puzzle's facts, kept from state to state: `c600_jumble::completion::facts`, but only the pieces whose
/// pose changed are read again.
struct PoseCount {
    /// Each piece's K⁺ element, or [`OFF`].
    poses: Vec<u16>,
    flags: Vec<u8>,
    rows: Vec<OrbitCompletion>,
    colours_restored: bool,
}

/// How a piece at `pose` differs from home. A piece in its own chamber whose cells all stand has every sticker home.
fn stand(ctx: &Context, piece: usize, pose: u16) -> u8 {
    if pose == OFF {
        return OFF_LATTICE;
    }
    let perm = &ctx.kplus.perms[pose as usize];
    let chamber = ctx.model.signature(piece).iter().all(|&e| ctx.model.in_sig(piece, perm[e as usize] as usize));
    let cells = ctx.model.hosts(piece).iter().all(|&cell| perm[cell as usize] == cell);
    match (chamber, cells) {
        (true, true) => HOME | COLOURS,
        (true, false) => TURNED,
        (false, true) => MOVED | COLOURS,
        (false, false) => MOVED,
    }
}

/// Whether every sticker of a piece at `pose` is home.
pub(super) fn pose_home(ctx: &Context, piece: usize, pose: &Pose) -> bool {
    stand(ctx, piece, pose.kidx().unwrap_or(OFF)) & HOME != 0
}

/// Adds a piece with these flags to its orbit's row, or takes it away.
fn count(row: &mut OrbitCompletion, flags: u8, by: isize) {
    let put = |number: &mut usize, flag: u8| {
        if flags & flag != 0 {
            *number = number.wrapping_add_signed(by);
        }
    };
    put(&mut row.home, HOME);
    put(&mut row.position_wrong, MOVED);
    put(&mut row.turned_in_place, TURNED);
    put(&mut row.off_lattice, OFF_LATTICE);
    put(&mut row.colour_home, COLOURS);
}

impl PoseCount {
    /// The solved state, before any row has its pieces: the first [`PoseCount::follow`] counts them.
    fn solved() -> PoseCount {
        PoseCount { poses: vec![0; PIECES], flags: vec![0; PIECES], rows: Vec::new(), colours_restored: true }
    }

    /// Follows to `state`, whichever way it was reached.
    fn follow(&mut self, ctx: &Context, state: &State) -> Result<(), EngineError> {
        let row_of = |piece: usize| (ctx.model.orbit_id[piece] + 1) as usize;
        if self.rows.is_empty() {
            let empty = |orbit| OrbitCompletion {
                orbit,
                pieces: 0,
                home: 0,
                position_wrong: 0,
                turned_in_place: 0,
                off_lattice: 0,
                colour_home: 0,
            };
            self.rows = (-1..35).map(empty).collect();
            for piece in 0..PIECES {
                self.flags[piece] = HOME | COLOURS;
                self.rows[row_of(piece)].pieces += 1;
                count(&mut self.rows[row_of(piece)], self.flags[piece], 1);
            }
        }
        let poses: Vec<u16> = state.poses().iter().map(|pose| Pose::kidx(pose).unwrap_or(OFF)).collect();
        if state.pose_ids().len() != PIECES {
            return Err(EngineError("the state holds another number of pieces".to_owned()));
        }
        for (piece, &id) in state.pose_ids().iter().enumerate() {
            let pose = poses[id as usize];
            if pose == self.poses[piece] {
                continue;
            }
            self.poses[piece] = pose;
            let flags = stand(ctx, piece, pose);
            if flags != self.flags[piece] {
                count(&mut self.rows[row_of(piece)], self.flags[piece], -1);
                count(&mut self.rows[row_of(piece)], flags, 1);
                self.flags[piece] = flags;
            }
        }
        self.colours_restored = self.every_colour_is_home(ctx)?;
        Ok(())
    }

    /// Every sticker is in its home cell and no two pieces stand in one chamber. A piece at home has its own chamber, so
    /// the pieces that are left must stand in each other's, one in each.
    fn every_colour_is_home(&self, ctx: &Context) -> Result<bool, EngineError> {
        if self.rows.iter().any(|row| row.colour_home != row.pieces) {
            return Ok(false);
        }
        let left: Vec<usize> = (0..PIECES).filter(|&piece| self.flags[piece] & HOME == 0).collect();
        if left.is_empty() {
            return Ok(true);
        }
        let tables = levels::tables(ctx)?;
        let mut stands: Vec<usize> =
            left.iter().map(|&piece| tables.image(ctx, piece, self.poses[piece]) as usize).collect();
        stands.sort_unstable();
        Ok(stands == left)
    }

    fn facts(&self) -> CompletionFacts {
        facts_of(self.rows.clone(), self.colours_restored)
    }

    /// The pieces that are left, in ascending order.
    fn left_pieces<'a>(&'a self, ctx: &'a Context) -> Result<impl Iterator<Item = LeftPiece> + 'a, EngineError> {
        let tables = levels::tables(ctx)?;
        Ok((0..PIECES).filter(|&piece| self.flags[piece] & HOME == 0).map(move |piece| {
            let (stands, issue) = match self.flags[piece] & !COLOURS {
                TURNED => (Some(piece), PieceIssue::TurnedInPlace),
                OFF_LATTICE => (None, PieceIssue::OffLattice),
                _ => (Some(tables.image(ctx, piece, self.poses[piece]) as usize), PieceIssue::Moved),
            };
            LeftPiece { piece, orbit: ctx.model.orbit_id[piece].into(), stands, belongs: piece, issue }
        }))
    }
}

impl<S: Store> CommandLayer<S> {
    /// Where the present solve stands: the facts of the head, and the moments that the solve has earned.
    pub fn completion(&self) -> CompletionReading {
        let kept = &self.completion;
        CompletionReading {
            revision: self.revision.clone(),
            facts: kept.facts().filter(|_| self.counted()),
            solve: kept.solve,
            start: kept.start_of(kept.solve),
            practice: kept.practice,
            moments: kept.earned.iter().filter(|moment| moment.solve == kept.solve).copied().collect(),
        }
    }

    /// The orbits that are finished behind the action `order` of the moves; none where that is not known.
    pub fn finished_at(&self, order: u64) -> BTreeSet<usize> {
        let rows = self.completion.stood_at(order).unwrap_or_default();
        (0..ORBITS).filter(|orbit| rows.get(orbit + 1).is_some_and(Option::is_some)).collect()
    }

    /// Whether the solve of the action `order` began with an imported log.
    pub fn of_an_import(&self, order: u64) -> bool {
        self.completion.imports.contains(&self.completion.solve_at(order))
    }

    /// Whether the present solve began with an imported log.
    pub fn stands_on_an_import(&self) -> bool {
        self.completion.imports.contains(&self.completion.solve)
    }

    /// The present solve after each action that changed it, in the order of the journal; before the first it is solve 0.
    pub(crate) fn present_solves(&self) -> &[(u64, u64)] {
        &self.completion.present
    }

    /// Up to `limit` of the pieces that are not home, in ascending order from the first after `after`, and whether more
    /// follow; `None` when the facts are not known. The order is the pieces' numbers and says nothing else.
    pub fn completion_left(&self, after: Option<usize>, limit: usize) -> Option<(Vec<LeftPiece>, bool)> {
        let later = |piece: usize| after.is_none_or(|after| piece > after);
        if !self.counted() {
            return None;
        }
        let mut page: Vec<LeftPiece> = match &self.jumbled {
            Some(_) => {
                let (poses, twists) = (self.completion.poses.as_ref()?, self.twists.as_ref()?);
                poses.left_pieces(&twists.context).ok()?.filter(|left| later(left.piece)).take(limit + 1).collect()
            }
            None => {
                let left = self.completion.labels.as_ref()?.left_pieces();
                let from = left.partition_point(|left| !later(left.piece));
                let page = left[from..].iter().take(limit + 1).map(|left| LeftPiece {
                    piece: left.piece,
                    orbit: left.orbit,
                    stands: Some(left.stands),
                    belongs: left.belongs,
                    issue: match left.issue {
                        retained::PieceIssue::Moved => PieceIssue::Moved,
                        retained::PieceIssue::TurnedInPlace => PieceIssue::TurnedInPlace,
                    },
                });
                page.collect()
            }
        };
        let more = page.len() > limit;
        page.truncate(limit);
        Some((page, more))
    }

    /// The moments that the session keeps, oldest first, whichever solve is the present one ([`super::Position`]).
    pub(super) fn earned(&self) -> Vec<Moment> {
        self.completion.earned.clone()
    }

    /// Whether the value of `record` was written in the present solve. An undo gives a value back with the action that
    /// wrote it.
    pub(super) fn of_this_solve(&self, record: &str) -> bool {
        self.origins.get(record).is_some_and(|origin| self.completion.made_in(origin.order) == self.completion.solve)
    }

    /// The centres and the orbits 0 to 34 as the solve `solve` has them, or as it left them when another one began: `None`
    /// for a solve that is not on the line, and an inner `None` when they are not known.
    pub(super) fn finished_in(&self, solve: u64) -> Option<Option<&Vec<Since>>> {
        let kept = &self.completion;
        if solve == kept.solve {
            return Some(kept.finished.as_ref().filter(|_| self.counted()));
        }
        // What only a redo can reach has a number above every action on the line. A step back into an earlier solve takes
        // the later ones off it.
        let line = ..self.redo.last().copied().unwrap_or(u64::MAX);
        let mut left = kept.turnovers.range(line).rev().map(|(_, over)| over).take_while(|over| over.after >= solve);
        left.find(|over| over.before == solve).map(|over| over.left.as_ref())
    }

    /// The macros in the `turns` turns that `t` commits, as far as the journal tells: none in one pressed turn, and the
    /// ones that the phases of the draft name when these are its first turns.
    fn named_macros(&self, t: &Transaction, turns: usize) -> Option<BTreeSet<String>> {
        if t.row == TWIST_ROW || t.row == JUMBLE_TWIST_ROW {
            return Some(BTreeSet::new());
        }
        let (mut word, mut names) = (Vec::new(), BTreeSet::new());
        let whole = self.committed_phases(&t.literal);
        let phases = whole.unwrap_or_else(|| solving::phases(self).map(|(_, parts)| parts));
        for part in phases.into_iter().flatten() {
            if t.row != "operation.execute" || word.len() >= turns {
                break;
            }
            word.extend(self.read_phase(std::slice::from_ref(part), None).ok()?);
            let name = part.get("record").and_then(Value::as_str).and_then(|name| name.strip_prefix(MACRO_PREFIX));
            names.extend(name.map(str::to_owned));
        }
        word.truncate(turns);
        (!names.is_empty() && literal_digest(Alphabet::Full, &word) == t.literal).then_some(names)
    }

    /// Whether the facts are those of the head.
    fn counted(&self) -> bool {
        self.completion.at == self.revision.digest && self.completion.at == self.state_digest()
    }

    /// Step 10 for the facts and the moments: the new head stands already, and the stacks are still those the action
    /// found.
    pub(super) fn follow_completion(&mut self, t: &Transaction, tree: &Tree) {
        let known = self.completion.at == t.pre;
        let (before, mut was) = (self.completion.state_facts().filter(|_| known), None);
        let moved = self.completion.at != self.state_digest();
        let joined = self.follow_blocks(t, moved);
        if moved {
            was = self.completion.home.take().filter(|_| known);
            match &self.jumbled {
                Some(jumbled) => {
                    let ctx = self.twists.as_ref().map(|twists| &*twists.context);
                    self.completion.follow_poses(ctx, &jumbled.derived.state(), &jumbled.digest);
                }
                None => self.completion.follow_labels(&self.kernel, &self.current),
            }
        }
        let facts = self.completion.facts();
        let after = facts.as_ref().map(StateFacts::from);
        match tree {
            Tree::Push { node, .. } => {
                for order in &self.redo {
                    self.completion.solves.remove(order);
                    self.completion.turnovers.remove(order);
                }
                let scramble = self.keep_whole(t);
                match self.solve_step(t, scramble) {
                    Some(StepKind::Committed) => {
                        self.completion.turn(t.order, before, after, was, joined);
                        let turns =
                            node.as_ref().and_then(|(_, node)| node.recipe.as_ref()).map(Recipe::primitive_count);
                        let named = turns.and_then(|turns| self.named_macros(t, turns));
                        self.completion.macros.extend(named.map(|names| (t.order, names)));
                    }
                    Some(begin) => self.completion.begin(t.order, begin, after),
                    None => {
                        if let Some((entry, keep)) = node.as_ref().and_then(|(_, node)| node.partial) {
                            let solve = self.solve_inside(entry, keep);
                            if solve != self.completion.solve {
                                self.completion.turn_over(t.order, solve);
                            }
                        }
                    }
                }
                let inside = node.as_ref().and_then(|(_, node)| node.partial).map(|(entry, _)| entry);
                let there = match self.marks.of(t.order) {
                    Some(mark) => Some(mark.finished.clone()),
                    None => {
                        t.target.filter(|_| t.kind == TransactionKind::Branch).map(|to| self.completion.stood_at(to))
                    }
                };
                self.completion.settle(t.order, inside, there, facts);
            }
            Tree::Undo => {
                if let Some(over) = self.undo.last().and_then(|order| self.completion.turnovers.get(order)) {
                    self.completion.solve = over.before;
                }
                if let Some(order) = self.undo.last() {
                    self.completion.finished = self.completion.before(*order, self.completion.finished.clone());
                }
            }
            Tree::Redo => {
                if let Some(over) = self.redo.last().and_then(|order| self.completion.turnovers.get(order)) {
                    self.completion.solve = over.after;
                }
                let changed = self.redo.last().and_then(|order| self.completion.finishes.get(order));
                for (finished, changed) in self.completion.finished.iter_mut().zip(changed) {
                    changed.iter().for_each(|&(row, _, after)| finished[row] = after);
                }
            }
            Tree::DeskPush(_) | Tree::LayoutPush(_) | Tree::None => {
                self.completion.beside.insert(t.order, self.completion.solve);
            }
            Tree::DeskUndo | Tree::DeskRedo | Tree::LayoutUndo | Tree::LayoutRedo => {}
        }
        let solve = self.completion.solve;
        if self.completion.present.last().map_or(0, |(_, last)| *last) != solve {
            self.completion.present.push((t.order, solve));
        }
        let staged = t.record.as_ref().filter(|_| t.row == SCRAMBLE_ROW).and_then(|write| write.value.as_ref());
        if let Some((made, literal)) = staged.and_then(scramble::staged) {
            self.completion.staged.insert(t.order, Staged { made, literal });
        }
        if t.kind == TransactionKind::Workspace && t.row == JUMBLE_SCRAMBLE_ROW {
            let staged = t
                .records
                .iter()
                .find(|w| w.name == JUMBLE_SCRAMBLE_RECORD)
                .and_then(|w| w.value.as_ref())
                .and_then(scramble::jumble_staged);
            if let Some((made, literal)) = staged {
                self.completion.staged.insert(t.order, Staged { made, literal });
            }
        }
    }

    /// The solve of the state after the first `keep` turns of the entry `entry`, which the head was inside: the one that
    /// stood when the entry was made, or the one that the entry began.
    pub(super) fn solve_inside(&self, entry: u64, keep: usize) -> u64 {
        match self.completion.turnovers.get(&entry) {
            Some(begun) if keep == 0 => begun.before,
            _ => self.lines.tree.solve_of(entry).unwrap_or(self.completion.solve),
        }
    }

    /// What a new action of the move history is to the solve: the beginning of another, a turn the solver committed, or
    /// nothing. `scramble` says that it commits a standing scramble.
    fn solve_step(&self, t: &Transaction, scramble: bool) -> Option<StepKind> {
        let word =
            matches!(t.kind, TransactionKind::Commit | TransactionKind::JumbleMove | TransactionKind::JumbleWord);
        match t.row.as_str() {
            "session.new" => Some(StepKind::New),
            "session.reset" => Some(StepKind::Reset),
            "session.practice" => Some(StepKind::Practice),
            LOG_IMPORT_ROW => Some(StepKind::Import),
            PARTIAL_UNDO_ROW | RESTORE_ROW => None,
            JUMBLE_SCRAMBLE_ROW if word => Some(StepKind::New),
            _ if scramble => Some(StepKind::New),
            _ => word.then_some(StepKind::Committed),
        }
    }

    /// Follows `t`, which the layer has seen only as a stand-in that moves nothing, to the solve that it began or, as a
    /// partial undo, went back to. `inside` is the entry the head then stands in, and how many of its turns stay.
    pub(crate) fn follow_solve(&mut self, t: &Transaction, inside: Option<(u64, u64)>) {
        let scramble = self.keep_whole(t);
        let solve = match self.solve_step(t, scramble) {
            Some(StepKind::Committed) => return,
            Some(_) => t.order,
            None => inside.map_or(self.completion.solve, |(entry, keep)| self.solve_inside(entry, keep as usize)),
        };
        if solve != self.completion.solve {
            self.completion.turn_over(t.order, solve);
        }
    }

    pub(super) fn crosses_solve(&self, order: u64) -> bool {
        self.completion.turnovers.contains_key(&order)
    }

    /// The action that staged this word while it still stands in the draft.
    pub(super) fn staged_literal(&self, literal: &str) -> Option<u64> {
        let mut standing = self.origins.values().map(|origin| origin.order);
        standing.find(|order| self.completion.staged.get(order).is_some_and(|s| s.literal == literal))
    }

    /// Remembers `t` when it is undone only as a whole, as a scramble's commit, a return or a reset
    /// ([`CommandLayer::may_undo_part`]), and says whether it is a scramble's.
    fn keep_whole(&mut self, t: &Transaction) -> bool {
        self.follow_return(t);
        if t.row == "session.reset" {
            self.completion.resets.insert(t.order);
        }
        let staging = match (t.kind, t.row.as_str()) {
            (TransactionKind::Commit, "operation.execute") => self.staged_literal(&t.literal),
            // A jumbled scramble stands in a record of its own, not in a phase of the draft.
            (TransactionKind::JumbleWord, JUMBLE_WORD_ROW) => {
                let order = self.origins.get(JUMBLE_SCRAMBLE_RECORD).map(|origin| origin.order);
                order.filter(|order| self.completion.staged.get(order).is_some_and(|s| s.literal == t.literal))
            }
            _ => None,
        };
        self.completion.scrambles.extend(staging.map(|staging| (t.order, staging)));
        staging.is_some()
    }

    /// Whether an action that stands before the head committed the scramble of the record `jumble/scramble`.
    pub(super) fn used_jumble_scramble(&self) -> bool {
        let Some(staging) = self.origins.get(JUMBLE_SCRAMBLE_RECORD).map(|origin| origin.order) else { return false };
        let mut commits = self.completion.scrambles.iter().filter(|(_, of)| **of == staging);
        commits.any(|(commit, _)| self.undo.contains(commit))
    }

    /// Every scramble that this session staged, committed or not.
    pub(super) fn staged_scrambles(&self) -> impl Iterator<Item = &Scramble> {
        self.completion.staged.values().map(|staged| &staged.made)
    }

    /// Whether the action `order` is a reset.
    pub(super) fn reset_at(&self, order: u64) -> bool {
        self.completion.resets.contains(&order)
    }

    /// The scramble that the commit `order` made, as the journal says it.
    pub(super) fn scramble_at(&self, order: u64) -> Option<&Scramble> {
        let staging = self.completion.scrambles.get(&order)?;
        Some(&self.completion.staged.get(staging)?.made)
    }
}
