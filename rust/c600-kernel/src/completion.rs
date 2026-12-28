//! When 600-cell-Full is finished: the facts of a label state, the pieces that are left, the same facts kept up to
//! date turn by turn ([`CompletionTracker`]), and the two moments of a solve ([`moments`]).
//!
//! # Definitions
//!
//! A state is an array of `259,800` labels, where `labels[slot]` is the home slot of the sticker now in `slot`. Facts
//! are given only for a permutation of the slots that keeps the stickers of each of the `177,120` pieces together at
//! one place with as many stickers. Any other array (wrong length, a label out of range or twice, a split piece) is
//! refused with `KN2:input.named_object_invalid` (`rule_3_...`), and a snapshot of another model with
//! `KN1:input.identity_mismatch` (`tests/load.rs`, `ct_kn1_01_...`).
//!
//! - **Complete**: every labelled sticker is in its home slot. No piece is left then, the `600` cell centres of orbit
//!   `-1` included. That is the owner's decision of 25 December 2026. A turn of a piece in its place that no label
//!   shows does not count, in Jumble as here (`c600-jumble`'s `completion`).
//! - **Colours restored**: every sticker is in its home cell (`labels[s] / 433 == s / 433`).
//! - **Left**: the pieces with a sticker away from home, listed only when asked, in ascending piece order, each with
//!   the place where it stands, the place where it belongs (its own number) and whether it was moved or only turned in
//!   its place. Nothing here ranks pieces, chooses a first one or proposes a move.
//!
//! # How few pieces can be left when the colours are restored
//!
//! For the shipped model, each line under the test of `tests/completion.rs` that checks it:
//!
//! 1. Orbit `-1` is `600` pieces of one sticker, one per cell, and none of the `1,200` generators moves their slots
//!    (`math_orbit_minus_one_is_fixed_cell_centres`). [`Kernel::progress`] has no row for them, so it calls a state
//!    with two centres exchanged solved in every row; the facts here do not (`rule_1_...`).
//! 2. No piece has two stickers of one cell (`math_every_piece_has_distinct_colours_...`). So a piece turned in its
//!    place shows a sticker outside its home cell, and pieces left under restored colours all stand in other places:
//!    one alone is impossible.
//! 3. Every generator permutes the pieces of each moving orbit evenly (`math_every_generator_is_even_...`), so every
//!    word of generators does. Two pieces left in one orbit would be one exchange, which is odd. So in a state reached
//!    by legal turns an orbit with pieces left under restored colours has at least three.
//! 4. Three is reached: a legal word of `234` letters leaves pieces `35611`, `35686` and `35778` of orbit `33`
//!    exchanged in cell `112` and every colour restored (`math_explicit_legal_word_...`).
//!
//! The counts assume none of this. An array that no legal turn reaches is counted as it stands: with two pieces of one
//! cell exchanged by hand, the colours are restored and two pieces are left (`rule_2_...`).
//!
//! # Which pieces look alike
//!
//! Two pieces look alike when legal turns bring one from its home to the other's with each of its stickers still in
//! the sticker's home cell. `math_orbit_colour_equivalence_classes_and_sizes` runs through every position and
//! orientation that the generators give one piece of each moving orbit, and finds classes of these sizes:
//!
//! - 1 (no look-alike): orbits `0, 6, 17, 28, 34`;
//! - 3: orbits `3, 8, 9, 11, 14, 16, 20, 22, 23, 25, 30, 32`;
//! - 4: orbits `2, 15, 29, 33`;
//! - 6: orbit `1`;
//! - 12: orbits `4, 5, 7, 10, 12, 13, 18, 19, 21, 24, 26, 27, 31`.
//!
//! Whether a legal word exchanges three look-alikes and nothing else is shown here for orbit `33` alone.

use std::ops::Deref;
use std::sync::Arc;

use crate::model::{self, Model, CELL_STICKERS, ORBITS, PIECES, SLOTS};
use crate::{codes, engine, Effect, Kernel, Refusal, Snapshot};

/// Bit flags stored per piece inside [`CompletionTracker`].
const FLAG_HOME: u8 = 1 << 0;
const FLAG_POS_WRONG: u8 = 1 << 1;
const FLAG_TURNED: u8 = 1 << 2;
const FLAG_COLOUR_HOME: u8 = 1 << 3;

/// How many slots [`CompletionTracker::follow`] compares at once.
const FOLLOWED: usize = 512;

/// Per-orbit completion counts (`orbit == -1` is the 600 fixed cell centres; `0..=34` are the 35 moving orbits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitCompletion {
    pub orbit: i32,
    pub pieces: usize,
    pub home: usize,
    pub position_wrong: usize,
    pub turned_in_place: usize,
    pub colour_home: usize,
}

/// Total completion counts over all `177,120` physical pieces (fixed cell centres included).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionTotals {
    pub pieces: usize,
    pub home: usize,
    pub position_wrong: usize,
    pub turned_in_place: usize,
    pub colour_home: usize,
}

/// Whether a piece that is left away from home stands at another place or is only turned in its own place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceIssue {
    Moved,
    TurnedInPlace,
}

/// One piece that is not at home: its piece number, orbit, current place, home place, and issue kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeftPiece {
    pub piece: usize,
    pub orbit: i32,
    pub stands: usize,
    pub belongs: usize,
    pub issue: PieceIssue,
}

/// Completion facts of a 600-cell-Full label state. Does not build the list of left pieces until requested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionFacts {
    /// One row for orbit `-1` (fixed centres) followed by orbits `0..=34`, in ascending orbit order.
    pub orbits: Vec<OrbitCompletion>,
    pub totals: CompletionTotals,
    pub complete: bool,
    pub colours_restored: bool,
    pub left: usize,
}

fn invalid_labels(reason: &'static str) -> Refusal {
    Refusal::new(codes::NAMED_OBJECT_INVALID, reason)
}

/// Validates that `labels` is a permutation of `0..SLOTS` and returns its inverse `now[home_slot] = current_slot`.
fn invert_labels(labels: &[i32]) -> Result<Vec<i32>, Refusal> {
    if labels.len() != SLOTS {
        return Err(invalid_labels("Label array length does not match the model"));
    }
    let mut now = vec![-1i32; SLOTS];
    for (slot, &label) in labels.iter().enumerate() {
        let Some(home) = usize::try_from(label).ok().filter(|&h| h < SLOTS) else {
            return Err(invalid_labels("Label array holds a slot out of range"));
        };
        if now[home] != -1 {
            return Err(invalid_labels("Label array is not a permutation of the slots"));
        }
        now[home] = slot as i32;
    }
    Ok(now)
}

/// Classifies one piece from `now`, verifying that all of its stickers stand together at one position of the same
/// sticker count. Returns `(flags, stands)`.
#[inline]
fn classify_piece(model: &Model, now: &[i32], piece: usize) -> Result<(u8, usize), Refusal> {
    let home = model.home_slots(piece);
    let first_cur = now[home[0] as usize] as usize;
    let place = model.slot_piece[first_cur] as usize;
    if model.home_slots(place).len() != home.len() {
        return Err(invalid_labels("Label array splits a piece over positions"));
    }
    let mut all_home = first_cur == home[0] as usize;
    let mut all_colour_home = first_cur / CELL_STICKERS == home[0] as usize / CELL_STICKERS;
    for &h in &home[1..] {
        let cur = now[h as usize] as usize;
        if model.slot_piece[cur] as usize != place {
            return Err(invalid_labels("Label array splits a piece over positions"));
        }
        if cur != h as usize {
            all_home = false;
        }
        if cur / CELL_STICKERS != h as usize / CELL_STICKERS {
            all_colour_home = false;
        }
    }
    let mut flags = 0u8;
    if all_colour_home {
        flags |= FLAG_COLOUR_HOME;
    }
    if all_home {
        flags |= FLAG_HOME;
    } else if place != piece {
        flags |= FLAG_POS_WRONG;
    } else {
        flags |= FLAG_TURNED;
    }
    Ok((flags, place))
}

fn empty_orbits() -> [OrbitCompletion; ORBITS + 1] {
    std::array::from_fn(|i| OrbitCompletion {
        orbit: i as i32 - 1,
        pieces: 0,
        home: 0,
        position_wrong: 0,
        turned_in_place: 0,
        colour_home: 0,
    })
}

#[inline]
fn add_piece_flags(row: &mut OrbitCompletion, totals: &mut CompletionTotals, flags: u8) {
    let home = usize::from((flags & FLAG_HOME) != 0);
    let pos_wrong = usize::from((flags & FLAG_POS_WRONG) != 0);
    let turned = usize::from((flags & FLAG_TURNED) != 0);
    let col_home = usize::from((flags & FLAG_COLOUR_HOME) != 0);
    row.home += home;
    row.position_wrong += pos_wrong;
    row.turned_in_place += turned;
    row.colour_home += col_home;
    totals.home += home;
    totals.position_wrong += pos_wrong;
    totals.turned_in_place += turned;
    totals.colour_home += col_home;
}

#[inline]
fn sub_piece_flags(row: &mut OrbitCompletion, totals: &mut CompletionTotals, flags: u8) {
    let home = usize::from((flags & FLAG_HOME) != 0);
    let pos_wrong = usize::from((flags & FLAG_POS_WRONG) != 0);
    let turned = usize::from((flags & FLAG_TURNED) != 0);
    let col_home = usize::from((flags & FLAG_COLOUR_HOME) != 0);
    row.home -= home;
    row.position_wrong -= pos_wrong;
    row.turned_in_place -= turned;
    row.colour_home -= col_home;
    totals.home -= home;
    totals.position_wrong -= pos_wrong;
    totals.turned_in_place -= turned;
    totals.colour_home -= col_home;
}

fn scan_full(model: &Model, labels: &[i32]) -> Result<CompletionFacts, Refusal> {
    let now = invert_labels(labels)?;
    let mut orbits = empty_orbits();
    let mut totals = CompletionTotals::default();
    for piece in 0..PIECES {
        let (flags, _) = classify_piece(model, &now, piece)?;
        let orbit_idx = (model.piece_orbit[piece] + 1) as usize;
        let row = &mut orbits[orbit_idx];
        row.pieces += 1;
        totals.pieces += 1;
        add_piece_flags(row, &mut totals, flags);
    }
    let left = totals.pieces - totals.home;
    let complete = left == 0;
    let colours_restored = totals.colour_home == totals.pieces;
    Ok(CompletionFacts { orbits: orbits.to_vec(), totals, complete, colours_restored, left })
}

fn scan_left_pieces(model: &Model, labels: &[i32]) -> Result<Vec<LeftPiece>, Refusal> {
    let now = invert_labels(labels)?;
    let mut out = Vec::new();
    for piece in 0..PIECES {
        let (flags, stands) = classify_piece(model, &now, piece)?;
        if (flags & FLAG_HOME) == 0 {
            let issue = if (flags & FLAG_POS_WRONG) != 0 { PieceIssue::Moved } else { PieceIssue::TurnedInPlace };
            out.push(LeftPiece { piece, orbit: model.piece_orbit[piece], stands, belongs: piece, issue });
        }
    }
    Ok(out)
}

/// Full-scan completion facts for a [`Snapshot`]. Refuses another model's snapshot with
/// `KN1:input.identity_mismatch` and any split-piece snapshot with `KN2:input.named_object_invalid`.
pub fn facts(kernel: &Kernel, state: &Snapshot) -> Result<CompletionFacts, Refusal> {
    kernel.same_model(state.model_id())?;
    scan_full(&kernel.model, state.labels())
}

/// Full-scan completion facts for a raw label array. Refuses non-permutations and split pieces with
/// `KN2:input.named_object_invalid`.
pub fn facts_from_labels(kernel: &Kernel, labels: &[i32]) -> Result<CompletionFacts, Refusal> {
    scan_full(&kernel.model, labels)
}

/// Lists the pieces left away from home in ascending piece order for a [`Snapshot`]. Built only when asked.
pub fn left_pieces(kernel: &Kernel, state: &Snapshot) -> Result<Vec<LeftPiece>, Refusal> {
    kernel.same_model(state.model_id())?;
    scan_left_pieces(&kernel.model, state.labels())
}

/// Lists the pieces left away from home in ascending piece order for a raw label array. Built only when asked.
pub fn left_pieces_from_labels(kernel: &Kernel, labels: &[i32]) -> Result<Vec<LeftPiece>, Refusal> {
    scan_left_pieces(&kernel.model, labels)
}

/// The kernel a tracker reads: borrowed, or shared, so that the kernel's holder can keep a tracker beside it.
#[derive(Clone)]
enum Held<'k> {
    Borrowed(&'k Kernel),
    Shared(Arc<Kernel>),
}

impl Deref for Held<'_> {
    type Target = Kernel;

    fn deref(&self) -> &Kernel {
        match self {
            Held::Borrowed(kernel) => kernel,
            Held::Shared(kernel) => kernel,
        }
    }
}

/// Incremental completion tracker that updates only the pieces whose stickers moved on each turn, producing the
/// exact same answers as a full scan.
pub struct CompletionTracker<'k> {
    kernel: Held<'k>,
    labels: Vec<i32>,
    now: Vec<i32>,
    piece_flags: Vec<u8>,
    orbits: [OrbitCompletion; ORBITS + 1],
    totals: CompletionTotals,
    stamp: Vec<u32>,
    generation: u32,
    scratch: Vec<i32>,
    touched: Vec<usize>,
}

impl<'k> CompletionTracker<'k> {
    /// Starts a tracker at the solved state.
    pub fn from_solved(kernel: &'k Kernel) -> CompletionTracker<'k> {
        let model = &kernel.model;
        let labels: Vec<i32> = (0..SLOTS as i32).collect();
        let now = labels.clone();
        let piece_flags = vec![FLAG_HOME | FLAG_COLOUR_HOME; PIECES];
        let mut orbits = empty_orbits();
        let mut totals = CompletionTotals::default();
        for piece in 0..PIECES {
            let row = &mut orbits[(model.piece_orbit[piece] + 1) as usize];
            row.pieces += 1;
            row.home += 1;
            row.colour_home += 1;
            totals.pieces += 1;
            totals.home += 1;
            totals.colour_home += 1;
        }
        CompletionTracker {
            kernel: Held::Borrowed(kernel),
            labels,
            now,
            piece_flags,
            orbits,
            totals,
            stamp: vec![0; PIECES],
            generation: 0,
            scratch: Vec::with_capacity(4096),
            touched: Vec::with_capacity(4096),
        }
    }

    /// Starts a tracker from an existing [`Snapshot`].
    pub fn from_snapshot(kernel: &'k Kernel, state: &Snapshot) -> Result<CompletionTracker<'k>, Refusal> {
        kernel.same_model(state.model_id())?;
        CompletionTracker::from_labels(kernel, state.labels())
    }

    /// Starts a tracker from a validated label array.
    pub fn from_labels(kernel: &'k Kernel, labels: &[i32]) -> Result<CompletionTracker<'k>, Refusal> {
        CompletionTracker::held(Held::Borrowed(kernel), labels)
    }

    /// Starts a tracker from `state` that shares the kernel, so that whoever holds the kernel can keep it.
    pub fn shared(kernel: Arc<Kernel>, state: &Snapshot) -> Result<CompletionTracker<'static>, Refusal> {
        kernel.same_model(state.model_id())?;
        CompletionTracker::held(Held::Shared(kernel), state.labels())
    }

    fn held(kernel: Held<'k>, labels: &[i32]) -> Result<CompletionTracker<'k>, Refusal> {
        let model = &kernel.model;
        let now = invert_labels(labels)?;
        let mut piece_flags = vec![0u8; PIECES];
        let mut orbits = empty_orbits();
        let mut totals = CompletionTotals::default();
        for piece in 0..PIECES {
            let (flags, _) = classify_piece(model, &now, piece)?;
            piece_flags[piece] = flags;
            let row = &mut orbits[(model.piece_orbit[piece] + 1) as usize];
            row.pieces += 1;
            totals.pieces += 1;
            add_piece_flags(row, &mut totals, flags);
        }
        Ok(CompletionTracker {
            kernel,
            labels: labels.to_vec(),
            now,
            piece_flags,
            orbits,
            totals,
            stamp: vec![0; PIECES],
            generation: 0,
            scratch: Vec::with_capacity(4096),
            touched: Vec::with_capacity(4096),
        })
    }

    /// Applies one legal primitive turn (`±1..±1200`), updating only the pieces touched by its moved slots.
    pub fn apply_primitive(&mut self, letter: i64) -> Result<(), Refusal> {
        if !model::valid_primitive(letter) {
            return Err(Refusal::new(codes::RECIPE_SHAPE, engine::BAD_PRIMITIVE));
        }
        let kernel = self.kernel.clone();
        let (source, destination) = kernel.model.pairs(letter as i32);
        self.apply_pairs(source, destination)
    }

    /// Applies a precomputed [`Effect`], updating only the pieces touched by its moved slots.
    pub fn apply_effect(&mut self, effect: &Effect) -> Result<(), Refusal> {
        self.apply_pairs(effect.source(), effect.destination())
    }

    fn apply_pairs(&mut self, source: &[i32], destination: &[i32]) -> Result<(), Refusal> {
        if source.len() != destination.len() {
            return Err(invalid_labels("Move source and destination lengths differ"));
        }
        self.scratch.clear();
        self.scratch.extend(source.iter().map(|&s| self.labels[s as usize]));
        self.put(destination)
    }

    /// Follows to `state`, whichever way it was reached, updating only the pieces whose stickers stand elsewhere there.
    /// After a refusal the tracker is of no state: drop it.
    pub fn follow(&mut self, state: &Snapshot) -> Result<(), Refusal> {
        self.kernel.same_model(state.model_id())?;
        self.scratch.clear();
        let mut changed = Vec::new();
        for (at, (old, new)) in self.labels.chunks(FOLLOWED).zip(state.labels().chunks(FOLLOWED)).enumerate() {
            if old == new {
                continue;
            }
            for (slot, (old, &new)) in old.iter().zip(new).enumerate() {
                if *old != new {
                    changed.push((at * FOLLOWED + slot) as i32);
                    self.scratch.push(new);
                }
            }
        }
        self.put(&changed)
    }

    /// Puts the labels in `scratch` into the slots `destination`, which hold the same labels in another order.
    fn put(&mut self, destination: &[i32]) -> Result<(), Refusal> {
        let model = &self.kernel.model;
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.stamp.fill(0);
            self.generation = 1;
        }
        let gen_tag = self.generation;
        self.touched.clear();

        for (&d, &label) in destination.iter().zip(self.scratch.iter()) {
            self.labels[d as usize] = label;
            self.now[label as usize] = d;
            let piece = model.slot_piece[label as usize] as usize;
            if self.stamp[piece] != gen_tag {
                self.stamp[piece] = gen_tag;
                self.touched.push(piece);
            }
        }

        for &piece in &self.touched {
            let old_flags = self.piece_flags[piece];
            let (new_flags, _) = classify_piece(model, &self.now, piece)?;
            if new_flags != old_flags {
                let row = &mut self.orbits[(model.piece_orbit[piece] + 1) as usize];
                sub_piece_flags(row, &mut self.totals, old_flags);
                add_piece_flags(row, &mut self.totals, new_flags);
                self.piece_flags[piece] = new_flags;
            }
        }
        Ok(())
    }

    /// Current completion facts in O(1) time without building the list of left pieces.
    pub fn facts(&self) -> CompletionFacts {
        let left = self.totals.pieces - self.totals.home;
        CompletionFacts {
            orbits: self.orbits.to_vec(),
            totals: self.totals,
            complete: left == 0,
            colours_restored: self.totals.colour_home == self.totals.pieces,
            left,
        }
    }

    /// Whether each piece has every sticker home, in ascending piece order.
    pub fn homes(&self) -> impl Iterator<Item = bool> + '_ {
        self.piece_flags.iter().map(|flags| flags & FLAG_HOME != 0)
    }

    /// Lists the pieces currently left away from home in ascending piece order. Built only when asked.
    pub fn left_pieces(&self) -> Vec<LeftPiece> {
        let model = &self.kernel.model;
        let left_count = self.totals.pieces - self.totals.home;
        let mut out = Vec::with_capacity(left_count);
        if left_count == 0 {
            return out;
        }
        for (piece, &flags) in self.piece_flags.iter().enumerate() {
            if (flags & FLAG_HOME) == 0 {
                let stands = model.slot_piece[self.now[model.first_slot[piece] as usize] as usize] as usize;
                let issue = if (flags & FLAG_POS_WRONG) != 0 { PieceIssue::Moved } else { PieceIssue::TurnedInPlace };
                out.push(LeftPiece { piece, orbit: model.piece_orbit[piece], stands, belongs: piece, issue });
            }
        }
        out
    }

    /// The current label array held by the tracker.
    pub fn labels(&self) -> &[i32] {
        &self.labels
    }
}

/// Creates a [`CompletionTracker`] from an existing [`Snapshot`].
pub fn tracker<'k>(kernel: &'k Kernel, state: &Snapshot) -> Result<CompletionTracker<'k>, Refusal> {
    CompletionTracker::from_snapshot(kernel, state)
}

/// Creates a [`CompletionTracker`] starting at the solved state.
pub fn tracker_from_solved(kernel: &Kernel) -> CompletionTracker<'_> {
    CompletionTracker::from_solved(kernel)
}

pub mod moments {
    //! The two moments of a solve: which recorded action earns "the colours are restored" and which "the puzzle is
    //! finished", each at most once in a solve. A machine without a clock or a store: the recorded actions with
    //! their facts give the same moments again after a restart ([`MomentMachine::replay`]).
    //!
    //! # The machine's rules
    //!
    //! - A solve begins with [`StepKind::New`], [`StepKind::Reset`] or [`StepKind::Import`]. That step clears both
    //!   moments, earns none, and its state after says how the solve starts ([`SolveStart`]): mixed, at home, or
    //!   unknown. A scramble belongs to the step that begins the solve; turns committed from a puzzle at home mix
    //!   nothing.
    //! - Only [`StepKind::Committed`] earns a moment, and only in a solve that started mixed.
    //! - Undo, redo and rollback move along the recorded actions of the same solve. They keep what was earned, so a
    //!   puzzle finished again after them earns nothing new, and they do not change the start by themselves.
    //! - A committed action that leaves a finished puzzle goes on from home, however the puzzle came to stand there.
    //!   So after a rollback to a solved checkpoint, one turn and its inverse earn nothing, while a solver who only
    //!   looked there and went forward again is still in the solve that started mixed.

    use super::CompletionFacts;

    /// Where a step came from.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum StepKind {
        Committed,
        Undo,
        Redo,
        Rollback,
        Reset,
        New,
        Import,
        Practice,
        Reopen,
        Replay,
    }

    /// Whether the current solve started mixed, at home, or in a state whose facts are unknown.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SolveStart {
        Mixed,
        AtHome,
        #[default]
        Unknown,
    }

    impl SolveStart {
        /// The start of a solve that begins in a state with these facts.
        fn of(facts: Option<StateFacts>) -> SolveStart {
            match facts.filter(|facts| facts.is_consistent()) {
                Some(facts) if facts.complete => SolveStart::AtHome,
                Some(_) => SolveStart::Mixed,
                None => SolveStart::Unknown,
            }
        }
    }

    /// The completion summary needed by the moment machine for the state before or after a step.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct StateFacts {
        pub complete: bool,
        pub colours_restored: bool,
        pub left: usize,
    }

    impl StateFacts {
        fn is_consistent(self) -> bool {
            if self.complete {
                self.colours_restored && self.left == 0
            } else {
                self.left > 0
            }
        }
    }

    impl From<&CompletionFacts> for StateFacts {
        fn from(facts: &CompletionFacts) -> StateFacts {
            StateFacts { complete: facts.complete, colours_restored: facts.colours_restored, left: facts.left }
        }
    }

    /// One recorded step fed to [`MomentMachine`]. `None` in `before` or `after` means the facts are unknown.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct MomentStep {
        pub kind: StepKind,
        pub before: Option<StateFacts>,
        pub after: Option<StateFacts>,
    }

    /// Typed reason why a step earned no moment.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum NoMomentReason {
        NotCommitted,
        SolveNotMixed,
        StartUnknown,
        FactsUnknown,
        InconsistentFacts,
        NotFinished,
        AlreadyAtTarget,
        AlreadyAwardedComplete,
        AlreadyAwardedColours,
    }

    /// Output of one step of [`MomentMachine`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MomentOutput {
        None(NoMomentReason),
        ColoursRestored { left: usize },
        Complete,
    }

    /// The start of the current solve and the moments that it has earned. A new machine knows no start until a step
    /// begins a solve.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MomentMachine {
        start: SolveStart,
        awarded_colours: bool,
        awarded_complete: bool,
    }

    impl MomentMachine {
        /// A machine before the first recorded step.
        pub fn new() -> MomentMachine {
            MomentMachine::default()
        }

        /// How the current solve started, or [`SolveStart::AtHome`] once a committed action has left a finished puzzle.
        pub fn start(&self) -> SolveStart {
            self.start
        }

        /// Whether the small (colours-restored) moment has already fired in the current solve.
        pub fn awarded_colours(&self) -> bool {
            self.awarded_colours
        }

        /// Whether the full (complete) moment has already fired in the current solve.
        pub fn awarded_complete(&self) -> bool {
            self.awarded_complete
        }

        /// Advances the machine by one recorded step.
        pub fn step(&mut self, step: MomentStep) -> MomentOutput {
            match step.kind {
                StepKind::Committed => match self.commit(step.before, step.after) {
                    Ok(moment) => moment,
                    Err(reason) => MomentOutput::None(reason),
                },
                StepKind::New | StepKind::Reset | StepKind::Import => {
                    *self = MomentMachine { start: SolveStart::of(step.after), ..MomentMachine::default() };
                    MomentOutput::None(NoMomentReason::NotCommitted)
                }
                StepKind::Undo
                | StepKind::Redo
                | StepKind::Rollback
                | StepKind::Practice
                | StepKind::Reopen
                | StepKind::Replay => MomentOutput::None(NoMomentReason::NotCommitted),
            }
        }

        /// What a committed action earns.
        fn commit(
            &mut self,
            before: Option<StateFacts>,
            after: Option<StateFacts>,
        ) -> Result<MomentOutput, NoMomentReason> {
            if before.is_some_and(|facts| facts.is_consistent() && facts.complete) {
                self.start = SolveStart::AtHome;
            }
            if self.awarded_complete {
                return Err(NoMomentReason::AlreadyAwardedComplete);
            }
            match self.start {
                SolveStart::AtHome => return Err(NoMomentReason::SolveNotMixed),
                SolveStart::Unknown => return Err(NoMomentReason::StartUnknown),
                SolveStart::Mixed => {}
            }
            let (Some(before), Some(after)) = (before, after) else {
                return Err(NoMomentReason::FactsUnknown);
            };
            if !before.is_consistent() || !after.is_consistent() {
                return Err(NoMomentReason::InconsistentFacts);
            }
            if after.complete {
                self.awarded_complete = true;
                return Ok(MomentOutput::Complete);
            }
            if !after.colours_restored {
                return Err(NoMomentReason::NotFinished);
            }
            if before.colours_restored {
                return Err(NoMomentReason::AlreadyAtTarget);
            }
            if self.awarded_colours {
                return Err(NoMomentReason::AlreadyAwardedColours);
            }
            self.awarded_colours = true;
            Ok(MomentOutput::ColoursRestored { left: after.left })
        }

        /// Rebuilds the machine from the recorded steps so far.
        pub fn from_recorded(steps: &[MomentStep]) -> MomentMachine {
            let mut machine = MomentMachine::new();
            for &step in steps {
                machine.step(step);
            }
            machine
        }

        /// Replays all steps from a fresh machine, returning the final machine and each step's output.
        pub fn replay(steps: &[MomentStep]) -> (MomentMachine, Vec<MomentOutput>) {
            let mut machine = MomentMachine::new();
            let outputs = steps.iter().map(|&s| machine.step(s)).collect();
            (machine, outputs)
        }
    }
}
