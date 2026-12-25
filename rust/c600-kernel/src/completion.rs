//! Completion facts, incremental turn tracking, and pure solve-moment transitions for 600-cell-Full.
//!
//! # Definitions
//!
//! A 600-cell-Full state is a label array `labels` of length `259,800`, where `labels[slot]` is the home slot of
//! the sticker now sitting in `slot`. A valid state for completion must be a permutation of `0..259,800` in which
//! every one of the `177,120` physical pieces keeps its stickers together at a single position of the same sticker
//! count. Any other array (wrong length, out-of-range label, duplicate label, or split piece) is refused with
//! `KN2:input.named_object_invalid`; a snapshot of another model is refused with `KN1:input.identity_mismatch`.
//!
//! - **Complete**: every one of the `259,800` labelled stickers stands in its own home slot (`labels[s] == s`),
//!   equivalently all `177,120` pieces (including the `600` fixed cell centres in orbit `-1`) are home (`left == 0`).
//! - **Colours restored**: every one of the `259,800` stickers stands in its home cell
//!   (`labels[s] / 433 == s / 433`), equivalently every piece (including orbit `-1`) is colour-home.
//! - **Left pieces**: the pieces not at home, reported only when explicitly requested, in ascending piece order,
//!   naming `(piece, orbit, stands, belongs, issue)` with `belongs == piece` and `issue` either `Moved` or
//!   `TurnedInPlace`. Nothing here ranks pieces, chooses a first piece, or proposes a move.
//!
//! # Mathematics of look-alike pieces and the minimum left when colours are restored
//!
//! The facts below hold on the shipped 600-cell-Full model (`assets/model.npz`, `assets/primitives.npz`,
//! `assets/census.json`, `assets/execution_trees.json.gz`, `assets/seed_atlas.json`):
//!
//! 1. **Orbit `-1` (pieces with no moving orbit in `piece_orbit`)**:
//!    Proven by exhaustive scan of `model.npz` and `primitives.npz`: there are `600` pieces with
//!    `piece_orbit[p] == -1`, one single-sticker fixed cell centre per cell `0..599`. None of the `1,200` legal
//!    generators moves any of their `600` slots. Because `ProgressRow` skips `orbit < 0`, a hand-made or corrupted
//!    state that exchanges two centres makes every `ProgressRow` look solved while labels remain away from home;
//!    completion checks orbit `-1` alongside orbits `0..34`.
//!
//! 2. **Distinct sticker colours per piece (impossibility of 1 piece left)**:
//!    Proven by exhaustive check over all `177,120` pieces: no piece carries two stickers of the same cell.
//!    Therefore a piece turned in place (`stands == piece`, orientation non-identity) moves at least two stickers
//!    out of their home cells and is never colour-home. Every colour-restored state thus has `turned_in_place == 0`,
//!    and because a bijection cannot displace a single element, `left == 1` is impossible in any colour-restored
//!    state.
//!
//! 3. **Even piece-permutation parity per orbit (impossibility of 2 pieces left)**:
//!    Proven by exact cycle decomposition of all `1,200` generators in `primitives.npz` (and recorded in
//!    `census.json` as `primitive_parity_bits = [0, 0]`): every legal generator induces an even permutation on the
//!    pieces of each moving orbit `0..34` (and fixes orbit `-1`). Consequently every legal word induces an even
//!    piece permutation in every orbit individually. A colour-restored legal state cannot leave `2` pieces wrong,
//!    as that would be a single transposition (odd parity) in one orbit; more generally, every orbit that has any
//!    piece left in a colour-restored legal state has at least `3` pieces left.
//!
//! 4. **Orientation laws (`census.json` and `c600-jumble::nu`)**:
//!    The orientation groups of the `35` moving orbits are: trivial (24 orbits: 18 one-colour and 6 two-colour),
//!    `C2` (7 orbits: 0, 3, 8, 11, 22, 25, 32; abelian modulus 2, generator totals `[0, 0]`), `D5` (orbit 6;
//!    modulus 2, `[0, 0]`), `C5` (orbits 17, 28; modulus 5, `[0, 0]`), and `A5` (orbit 34; perfect). Because every
//!    piece's stickers have distinct colours, a colour-preserving transport between two positions fixes a unique
//!    sticker orientation at the target.
//!
//! 5. **Look-alike classes (same colours in the same legal arrangement)**:
//!    Computed exhaustively across all `177,120` pieces via breadth-first orbit enumeration under all `1,200`
//!    generators (verifying transitivity and exact `pieces * orientation_order` state counts for all `35` orbits):
//!    - **Unique (`class_size == 1`, 5 moving orbits + orbit `-1`)**:
//!      - Orbit `-1` (`k = 1`, fixed): `600` classes of size `1`.
//!      - Orbit `0` (`k = 2`, `C2`): `1,200` classes of size `1` (1 piece per adjacent cell pair).
//!      - Orbit `6` (`k = 5`, `D5`): `720` classes of size `1` (1 piece per 5-cell edge).
//!      - Orbits `17, 28` (`k = 5`, `C5`): `1,440` classes of size `1` each. Two pieces share each edge's 5 cells,
//!        but with opposite cyclic arrangements; legal `C5` turns cannot map one to the other with all 5 colours
//!        restored.
//!      - Orbit `34` (`k = 20`, `A5`): `120` classes of size `1` (1 piece per 20-cell vertex).
//!    - **Look-alike (`class_size >= 3`, 30 moving orbits)**:
//!      - `k = 1`, trivial, size `4` (`600` classes/orbit): orbits `2, 15, 29, 33` (4 orbits).
//!      - `k = 1`, trivial, size `6` (`600` classes/orbit): orbit `1` (1 orbit).
//!      - `k = 1`, trivial, size `12` (`600` classes/orbit): orbits `4, 5, 7, 10, 12, 13, 18, 19, 21, 24, 26, 27, 31`
//!        (13 orbits).
//!      - `k = 2`, `C2`, size `3` (`1,200` classes/orbit): orbits `3, 8, 11, 22, 25, 32` (6 orbits).
//!      - `k = 2`, trivial, size `3` (`2,400` classes/orbit): orbits `9, 14, 16, 20, 23, 30` (6 orbits; each face's
//!        6 pieces split into two chiral triples of size `3` because legal turns cannot flip a piece in place).
//!
//! 6. **Exact minimum left = 3 (proven) and what is only computed**:
//!    - **Proven**: `left >= 3` for any non-complete colour-restored legal state (items 2 and 3), and `left == 3`
//!      is achievable, witnessed by an explicit `234`-letter legal word (4 stars in orbit `33`:
//!      `[star(33, 132, -1), star(33, 0, +1), star(33, 31, -1), star(33, 132, +1)]`), which 3-cycles pieces
//!      `35611`, `35686`, `35778` (all in cell `112`) and leaves every other sticker fixed.
//!    - **Computed / not proven**: the class partitions above are computed exhaustively for the shipped model's
//!      `1,200` generators; pure single-orbit 3-cycles with zero collateral are certified by `seed_atlas.json` for
//!      the 12 zero-collateral orbits (`1, 4, 5, 7, 18, 19, 20, 27, 30, 31, 32, 33`), while pure single-orbit
//!      3-cycles without collateral for the other 18 look-alike orbits are not proven here.

use crate::model::{self, Model, CELL_STICKERS, ORBITS, PIECES, SLOTS};
use crate::{codes, engine, Effect, Kernel, Refusal, Snapshot};

/// Bit flags stored per piece inside [`CompletionTracker`].
const FLAG_HOME: u8 = 1 << 0;
const FLAG_POS_WRONG: u8 = 1 << 1;
const FLAG_TURNED: u8 = 1 << 2;
const FLAG_COLOUR_HOME: u8 = 1 << 3;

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

/// Incremental completion tracker that updates only the pieces whose stickers moved on each turn, producing the
/// exact same answers as a full scan.
pub struct CompletionTracker<'k> {
    kernel: &'k Kernel,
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
            kernel,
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
        let (source, destination) = self.kernel.model.pairs(letter as i32);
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
        let model = &self.kernel.model;
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.stamp.fill(0);
            self.generation = 1;
        }
        let gen_tag = self.generation;

        self.scratch.clear();
        self.scratch.extend(source.iter().map(|&s| self.labels[s as usize]));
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
                let issue =
                    if (flags & FLAG_POS_WRONG) != 0 { PieceIssue::Moved } else { PieceIssue::TurnedInPlace };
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

/// Pure solve-moment state machine (Part B): decides whether a single recorded step awards a colours-restored
/// moment, a complete moment, or none (with a typed reason).
pub mod moments {
    use super::CompletionFacts;

    /// Where a step came from. Only [`StepKind::Committed`] can produce a congratulation; [`StepKind::Reset`] and
    /// [`StepKind::New`] begin a new solve.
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

    /// Whether the current solve began mixed, at home, or with an unknown starting state.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SolveStart {
        Mixed,
        AtHome,
        Unknown,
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
        pub start: SolveStart,
    }

    /// Typed reason why a step produced no congratulation moment.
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

    /// Pure deterministic machine tracking whether the current solve has already awarded its moments.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MomentMachine {
        awarded_colours: bool,
        awarded_complete: bool,
    }

    impl MomentMachine {
        /// Starts a new machine for a fresh solve.
        pub fn new() -> MomentMachine {
            MomentMachine::default()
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
            if matches!(step.kind, StepKind::Reset | StepKind::New) {
                self.awarded_colours = false;
                self.awarded_complete = false;
                return MomentOutput::None(NoMomentReason::NotCommitted);
            }
            if step.kind != StepKind::Committed {
                return MomentOutput::None(NoMomentReason::NotCommitted);
            }
            match step.start {
                SolveStart::AtHome => return MomentOutput::None(NoMomentReason::SolveNotMixed),
                SolveStart::Unknown => return MomentOutput::None(NoMomentReason::StartUnknown),
                SolveStart::Mixed => {}
            }
            let (Some(before), Some(after)) = (step.before, step.after) else {
                return MomentOutput::None(NoMomentReason::FactsUnknown);
            };
            if !before.is_consistent() || !after.is_consistent() {
                return MomentOutput::None(NoMomentReason::InconsistentFacts);
            }
            if self.awarded_complete {
                return MomentOutput::None(NoMomentReason::AlreadyAwardedComplete);
            }
            if after.complete {
                if before.complete {
                    return MomentOutput::None(NoMomentReason::AlreadyAtTarget);
                }
                self.awarded_complete = true;
                return MomentOutput::Complete;
            }
            if after.colours_restored {
                if before.colours_restored {
                    return MomentOutput::None(NoMomentReason::AlreadyAtTarget);
                }
                if self.awarded_colours {
                    return MomentOutput::None(NoMomentReason::AlreadyAwardedColours);
                }
                self.awarded_colours = true;
                return MomentOutput::ColoursRestored { left: after.left };
            }
            MomentOutput::None(NoMomentReason::NotFinished)
        }

        /// Rebuilds the machine from a recorded prefix of steps.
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
