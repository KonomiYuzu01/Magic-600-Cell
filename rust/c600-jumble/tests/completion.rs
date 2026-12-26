//! Completion tests for the rigid jumbling puzzle. Finished means that every labelled sticker is home (owner, 25
//! December 2026), as in 600-cell-Full.
//! - Labels home with pieces left turned is complete: after a legal word from solved, after the last turn of a cell
//!   whose centre stays turned, and with every piece that has such poses at each of them.
//! - Which pieces have such poses, read from the model for every orbit.
//! - A piece turned in its place whose labels moved stays left.
//! - On the lattice both crates give the same facts and the same list: solved, turned, scrambled, macro and random
//!   states, and the shipped corrections. A committed finish earns the same moment in both.
//! - Two pieces in one chamber are never `colours_restored`; a piece off the lattice is never home.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::completion::{self, CompletionFacts, PieceIssue};
use c600_jumble::corrections;
use c600_jumble::levels::{self, Base, Partial, Snapshot, Verdict};
use c600_jumble::model::NP;
use c600_jumble::nu;
use c600_jumble::q5::transpose;
use c600_jumble::state::{Pose, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::completion as full_completion;
use c600_kernel::completion::moments::{MomentMachine, MomentOutput, MomentStep, StateFacts, StepKind};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

/// The orbits of the moving pieces, and the row of the 600 centres before them.
const ROWS: usize = 36;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn ctx() -> &'static Context {
    static CTX: OnceLock<Context> = OnceLock::new();
    CTX.get_or_init(|| Context::load(&repository().join("assets")).expect("jumbling model loads"))
}

fn kernel() -> &'static Kernel {
    static KERNEL: OnceLock<Kernel> = OnceLock::new();
    KERNEL.get_or_init(|| Kernel::load(&repository().join("assets")).expect("kernel loads"))
}

fn file(path: &str) -> Value {
    json::parse(&std::fs::read(repository().join(path)).expect(path)).expect("JSON")
}

/// The pinned I_a menu of `wj-I_a.json`.
fn i_a() -> Arc<Menu> {
    static I_A: OnceLock<Arc<Menu>> = OnceLock::new();
    I_A.get_or_init(|| {
        let fixture = file("research/jumbling/fixtures/wj-I_a.json");
        Arc::new(Menu::from_record(ctx(), fixture.get("menu").expect("a menu")).expect("I_a"))
    })
    .clone()
}

/// Plays signed letters of 600-cell-Full as twists, each admissible.
fn play(state: &mut State, letters: &[i32]) {
    for &letter in letters {
        let twist = levels::primitive(ctx(), letter as i64).expect("a legal letter");
        let outcome = state.apply(ctx(), &twist, None, &[]).expect("no engine error");
        assert_eq!(outcome.status, Status::Admissible, "letter {letter}");
    }
}

fn played(letters: &[i32]) -> State {
    let mut state = State::new(None);
    play(&mut state, letters);
    state
}

fn inverse(letters: &[i32]) -> Vec<i32> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

/// A raw pose table on the lattice, one element of K+ per piece.
fn table(poses: &[u16]) -> State {
    let poses: Vec<Pose> = poses.iter().map(|&k| Pose::K(k)).collect();
    levels::state_of(ctx(), None, &poses).expect("the raw table reads")
}

/// The K+ element of each piece of a lattice state.
fn elements(state: &State) -> Vec<u16> {
    (0..NP).map(|p| state.pose_of(p).kidx().expect("on the lattice")).collect()
}

/// The literal letters of a macro star.
fn star(orbit: usize, node: usize, sign: i32) -> Vec<i32> {
    let step = format!(r#"[{{"kind": "star", "orbit": {orbit}, "node": {node}, "sign": {sign}}}]"#);
    kernel().letters(&kernel().recipe(&json::parse(step.as_bytes()).unwrap()).expect("a star")).unwrap()
}

/// The 234 letters that restore every colour and leave three pieces of orbit 33 in cell 112 exchanged.
fn colours_only() -> Vec<i32> {
    [star(33, 132, -1), star(33, 0, 1), star(33, 31, -1), star(33, 132, 1)].concat()
}

/// 190 legal letters from solved after which every label is home and two pieces of orbit 33 stand turned: the seed of
/// orbit 32, a turn whose cap holds none of the three pieces that the seed cycles and one of the two that it turns in
/// place, the seed's inverse and the turn's inverse.
fn labels_home_pieces_turned() -> Vec<i32> {
    let atlas = file("assets/seed_atlas.json");
    let row = atlas.as_array().unwrap().iter().find(|r| r.get("orbit").and_then(Value::as_i64) == Some(32)).unwrap();
    let seed: Vec<i32> =
        row.get("word").and_then(Value::as_array).unwrap().iter().map(|m| m.as_i64().unwrap() as i32).collect();
    [seed.clone(), vec![355], inverse(&seed), vec![-355]].concat()
}

/// Deterministic xorshift64 draws.
struct Draws(u64);

impl Draws {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }

    fn letters(&mut self, count: usize) -> Vec<i32> {
        (0..count).map(|_| (self.below(1200) as i32 + 1) * if self.below(2) == 0 { 1 } else { -1 }).collect()
    }
}

/// The members of each piece orbit of the model with the elements that carry each onto itself, read at its
/// representative: all of them, and those that also bring each labelled sticker home by A3's slot action.
struct Orbit {
    row: usize,
    members: Vec<usize>,
    region: Vec<u16>,
    home: Vec<u16>,
}

fn orbits() -> &'static Vec<Orbit> {
    static ORBITS: OnceLock<Vec<Orbit>> = OnceLock::new();
    ORBITS.get_or_init(|| {
        let ctx = ctx();
        let tables = levels::tables(ctx).expect("tables");
        let mut members = vec![Vec::new(); ctx.regions.reps.len()];
        for p in 0..NP {
            members[ctx.regions.rep_of(p).0].push(p);
        }
        let all = 0..ctx.kplus.perms.len() as u16;
        let row = |(&rep, members): (&u32, Vec<usize>)| {
            let rep = rep as usize;
            let slots = |k| tables.piece_slots(ctx, rep, k).expect("a slot action");
            Orbit {
                row: (ctx.model.orbit_id[rep] + 1) as usize,
                members,
                region: all.clone().filter(|&k| tables.image(ctx, rep, k) as usize == rep).collect(),
                home: all.clone().filter(|&k| slots(k) == tables.slots(rep)).collect(),
            }
        };
        ctx.regions.reps.iter().zip(members).map(row).collect()
    })
}

/// The element `k` read at the representative of p's orbit, carried to p by its transport.
fn carried(p: usize, k: u16) -> u16 {
    let kp = &ctx().kplus;
    let transport = ctx().regions.rep_of(p).1;
    kp.compose(transport, kp.compose(k, kp.inv[transport as usize]))
}

/// The facts of a state on the lattice, after checking them and the list of what is left against 600-cell-Full's on
/// the labels of the same state: every count of every orbit, the totals, both answers and every row of the list.
fn agreed(tag: &str, state: &State) -> CompletionFacts {
    let Partial::Total(labels) = levels::labels(ctx(), state).expect("no engine error") else {
        panic!("{tag}: the labels are not total");
    };
    let facts = completion::facts(ctx(), state).expect("facts");
    let full = full_completion::facts_from_labels(kernel(), &labels.labels).expect("facts from labels");
    assert_eq!(
        (facts.complete, facts.colours_restored, facts.left, facts.off_lattice),
        (full.complete, full.colours_restored, full.left, 0),
        "{tag}: complete, colours restored, left, off the lattice"
    );
    assert_eq!(StateFacts::from(&facts), StateFacts::from(&full), "{tag}");
    assert_eq!((facts.orbits.len(), full.orbits.len()), (ROWS, ROWS), "{tag}");
    for (a, b) in facts.orbits.iter().zip(&full.orbits) {
        assert_eq!(
            (a.orbit, a.pieces, a.home, a.position_wrong, a.turned_in_place, a.colour_home, a.off_lattice),
            (b.orbit, b.pieces, b.home, b.position_wrong, b.turned_in_place, b.colour_home, 0),
            "{tag}"
        );
    }
    let (a, b) = (&facts.totals, &full.totals);
    assert_eq!(
        (a.pieces, a.home, a.position_wrong, a.turned_in_place, a.colour_home, a.off_lattice),
        (b.pieces, b.home, b.position_wrong, b.turned_in_place, b.colour_home, 0),
        "{tag}"
    );
    let left = completion::left_pieces(ctx(), state).expect("a list");
    let full_left = full_completion::left_pieces_from_labels(kernel(), &labels.labels).expect("a list");
    assert_eq!((left.len(), full_left.len()), (facts.left, facts.left), "{tag}: the list is as long as the count");
    for (a, b) in left.iter().zip(&full_left) {
        let issue = match b.issue {
            full_completion::PieceIssue::Moved => PieceIssue::Moved,
            full_completion::PieceIssue::TurnedInPlace => PieceIssue::TurnedInPlace,
        };
        assert_eq!(
            (a.piece, a.orbit, a.stands, a.belongs, a.issue),
            (b.piece, b.orbit, Some(b.stands), b.belongs, issue),
            "{tag}"
        );
    }
    facts
}

/// Requires a finished puzzle in both crates, with nothing left.
fn finished(tag: &str, state: &State) {
    let facts = agreed(tag, state);
    assert!(facts.complete && facts.colours_restored, "{tag}: every label is home, so the puzzle is finished");
    assert_eq!((facts.left, facts.totals.home, facts.totals.colour_home), (0, NP, NP), "{tag}");
    assert!(completion::left_pieces(ctx(), state).expect("a list").is_empty(), "{tag}: nothing is left");
}

#[test]
fn solved_is_finished() {
    finished("solved", &State::new(None));
}

/// Legal turns alone reach labels home with pieces left turned.
#[test]
fn labels_home_after_a_legal_word_is_finished_though_pieces_stay_turned() {
    let word = labels_home_pieces_turned();
    assert_eq!(word.len(), 190);
    let state = played(&word);
    let turned: Vec<usize> = (0..NP).filter(|&p| state.pose_of(p).kidx() != Some(0)).collect();
    assert_eq!(turned, [60546, 63762], "two pieces of orbit 33 stand turned");
    assert_ne!(state.digest(ctx()), State::new(None).digest(ctx()), "the poses are not those of solved");
    finished("190 legal letters", &state);
}

/// A cell is turned, and its last turn brings every label home while its centre stays turned. The puzzle is mixed
/// before that turn and finished after it, in both crates.
#[test]
fn labels_home_after_the_last_turn_of_a_cell_is_finished_though_its_centre_stays_turned() {
    let ctx = ctx();
    for letter in [1, -1, 2, -2] {
        let mut poses = elements(&played(&[-letter]));
        let centre =
            *ctx.model.centre_pieces.iter().find(|&&p| ctx.model.signature(p as usize) == [0]).unwrap() as usize;
        assert_ne!(poses[centre], 0, "a turn of cell 0 turns its centre");
        poses[centre] = 0;
        let mut state = table(&poses);
        let before = agreed("before the last turn", &state);
        assert!(!before.complete && !before.colours_restored && before.left > 3000, "{before:?}");

        play(&mut state, &[letter]);
        assert_ne!(state.pose_of(centre).kidx(), Some(0), "the centre stays turned");
        finished("after the last turn", &state);
        assert_eq!(finish(&before, &completion::facts(ctx, &state).unwrap()), MomentOutput::Complete);
    }
}

/// What the committed action between two Jumble states earns in a solve that began mixed.
fn finish(before: &CompletionFacts, after: &CompletionFacts) -> MomentOutput {
    let mut machine = MomentMachine::new();
    machine.step(MomentStep { kind: StepKind::New, before: None, after: Some(before.into()) });
    machine.step(MomentStep { kind: StepKind::Committed, before: Some(before.into()), after: Some(after.into()) })
}

/// The pieces that more than one pose brings home, read from the model: for each orbit, the elements of K+ under
/// which every labelled sticker keeps its slot. The 600 centres have 12, orbits 0, 2, 15, 29 and 33 have 3, orbit 1
/// has 2, and every other piece has the first pose alone. With each such piece at each of those poses the puzzle is
/// finished.
#[test]
fn the_pieces_that_several_poses_bring_home() {
    let mut poses = [0usize; ROWS];
    let mut pieces = [0usize; ROWS];
    for orbit in orbits() {
        assert_eq!(poses[orbit.row], 0, "one orbit per row");
        poses[orbit.row] = orbit.home.len();
        pieces[orbit.row] = orbit.members.len();
        let last = *orbit.members.last().unwrap();
        let stabiliser = levels::sticker_stabiliser(ctx(), last).expect("S_A");
        let mut home: Vec<u16> = orbit.home.iter().map(|&k| carried(last, k)).collect();
        home.sort_unstable();
        assert_eq!(home, stabiliser, "row {}: the last piece has the representative's poses", orbit.row);
    }
    let mut expected = [1usize; ROWS];
    for (orbit, count) in [(-1i32, 12), (0, 3), (1, 2), (2, 3), (15, 3), (29, 3), (33, 3)] {
        expected[(orbit + 1) as usize] = count;
    }
    assert_eq!(poses, expected);
    let several: usize = (0..ROWS).filter(|&row| poses[row] > 1).map(|row| pieces[row]).sum();
    assert_eq!((pieces[0], several), (600, 15_000));

    for i in 1..12 {
        let mut state = vec![0u16; NP];
        for orbit in orbits() {
            let k = orbit.home[i % orbit.home.len()];
            orbit.members.iter().for_each(|&p| state[p] = carried(p, k));
        }
        finished(&format!("pose {i} of every such piece"), &table(&state));
    }
}

/// A piece turned in its own place whose labels moved is left, and is named with its place: one piece of each orbit
/// that has such a pose, then all of them at once.
#[test]
fn a_piece_turned_in_its_place_whose_labels_moved_stays_left() {
    let mut all = vec![0u16; NP];
    let mut turned = 0;
    let mut rows = Vec::new();
    for orbit in orbits() {
        let Some(k) = orbit.region.iter().copied().find(|k| !orbit.home.contains(k)) else { continue };
        let piece = orbit.members[orbit.members.len() / 2];
        let mut one = vec![0u16; NP];
        one[piece] = carried(piece, k);
        let state = table(&one);
        let facts = agreed("one piece", &state);
        assert!(!facts.complete && !facts.colours_restored);
        assert_eq!((facts.left, facts.totals.turned_in_place, facts.totals.position_wrong), (1, 1, 0));
        let left = completion::left_pieces(ctx(), &state).unwrap();
        assert_eq!(
            (left[0].piece, left[0].stands, left[0].belongs, left[0].issue),
            (piece, Some(piece), piece, PieceIssue::TurnedInPlace)
        );
        orbit.members.iter().for_each(|&p| all[p] = carried(p, k));
        turned += orbit.members.len();
        rows.push(orbit.row as i32 - 1);
    }
    rows.sort_unstable();
    assert_eq!(rows, [0, 3, 6, 8, 11, 17, 22, 25, 28, 32, 34], "the orbits with a frame that labels show");
    let facts = agreed("every such piece", &table(&all));
    assert_eq!((facts.left, facts.totals.turned_in_place), (turned, turned));
}

/// One check over states of every kind on the lattice: both crates agree on every count, both answers and the list.
#[test]
fn both_crates_agree_on_every_kind_of_lattice_state() {
    let mut draws = Draws(0x600_C311);

    // Solved, single turns, and scrambles by random legal turns.
    agreed("solved", &State::new(None));
    for letter in [1, -1, 2, -2, 777, -1200] {
        assert!(!agreed("one turn", &played(&[letter])).complete);
    }
    for count in [2, 5, 10, 40, 150] {
        let mut state = played(&draws.letters(count));
        assert!(!agreed("scrambled", &state).complete);
        // Macros and their inverses from the scrambled state.
        for word in [star(33, 31, 1), star(32, 5, -1), star(6, 11, 1), star(26, 100, 1), star(26, 100, -1)] {
            play(&mut state, &word);
            agreed("a macro after a scramble", &state);
        }
    }

    // Macros from solved, with the prefixes on the way, and back.
    let colours = colours_only();
    let mut state = played(&colours);
    let facts = agreed("colours only", &state);
    assert_eq!((facts.complete, facts.colours_restored, facts.left), (false, true, 3));
    play(&mut state, &inverse(&colours));
    finished("colours only and back", &state);
    let mut state = State::new(None);
    for part in labels_home_pieces_turned().chunks(19) {
        play(&mut state, part);
        agreed("on the way to labels home with pieces turned", &state);
    }

    // Random states: every orbit's pieces exchanged at random, each at a random pose of the place it stands in.
    for _ in 0..4 {
        let kp = &ctx().kplus;
        let mut poses = vec![0u16; NP];
        for orbit in orbits() {
            let mut places = orbit.members.clone();
            for i in (1..places.len()).rev() {
                places.swap(i, draws.below(i + 1));
            }
            for (&p, &place) in orbit.members.iter().zip(&places) {
                let k = orbit.region[draws.below(orbit.region.len())];
                let (from, to) = (ctx().regions.rep_of(p).1, ctx().regions.rep_of(place).1);
                poses[p] = kp.compose(to, kp.compose(k, kp.inv[from as usize]));
            }
        }
        assert!(!agreed("random", &table(&poses)).complete);
    }
}

/// Jumble turns that end on the lattice: every shipped correction of at most 37 letters (ids 0 to 16), played once
/// and twice from solved and once after a scramble. The crates agree at each end; the ends where A5's label checkpoint
/// answers yes are those where Jumble can be turned off.
#[test]
fn both_crates_agree_where_jumble_turns_end_on_the_lattice() {
    let (ctx, menu) = (ctx(), i_a());
    let catalogue = corrections::catalogue().expect("the catalogue reads");
    let mut draws = Draws(0x000F_F0FF);
    let mut exits = 0;
    for id in 0..=16 {
        let word = catalogue.twists(ctx, &menu, id).expect("no engine error").expect("the word reads");
        let scramble: Vec<Twist> =
            draws.letters(12).iter().map(|&m| levels::primitive(ctx, m as i64).expect("a letter")).collect();
        for (tag, twists) in [
            ("once", word.clone()),
            ("twice", [&word[..], &word].concat()),
            ("after a scramble", [scramble, word].concat()),
        ] {
            let tag = format!("correction {id}, {tag}");
            let mut state = State::new(Some(menu.clone()));
            for twist in &twists {
                let outcome = state.apply(ctx, twist, None, &[]).expect("no engine error");
                assert_eq!(outcome.status, Status::Admissible, "{tag}");
            }
            agreed(&tag, &state);
            let snapshot = Snapshot::witnessed(ctx, state, &twists, None).expect("no engine error").expect("a witness");
            let Partial::Total(nu) = nu::nu(ctx, Base::Snapshot(&snapshot)).expect("no engine error").expect("nu")
            else {
                panic!("{tag}: nu is not total");
            };
            let nu: Vec<i64> = nu.values().iter().map(|&x| x as i64).collect();
            let verdict = levels::label_checkpoint(ctx, snapshot.state(), snapshot.reachability(), Some(&nu));
            exits += usize::from(matches!(verdict.expect("no engine error"), Verdict::Yes(_)));
        }
    }
    assert!(exits >= 17, "Jumble can be turned off at {exits} of the ends");
}

/// A synthetic raw lattice table with colliding pieces in the same cell is never called colours-restored.
#[test]
fn colliding_raw_lattice_table_is_not_colours_restored() {
    let ctx = ctx();
    let tables = levels::tables(ctx).unwrap();

    // Pick a piece `p` in cell 0 (1 host cell = 0) and a non-identity `k` in A4_0 that moves `p` to another piece `q`
    // in cell 0; leaving `q` at K(0) and setting `p` to K(k) makes both fix cell 0 while colliding in chamber `q`.
    let k = *ctx.kplus.a4(0).iter().find(|&&k| k != 0).unwrap();
    let p = (0..NP)
        .find(|&p| ctx.model.hosts(p) == [0] && tables.image(ctx, p, k) as usize != p)
        .expect("a cell-0 piece moved by A4_0");

    let mut poses = vec![0u16; NP];
    poses[p] = k;
    let state = table(&poses);
    let facts = completion::facts(ctx, &state).unwrap();
    assert_eq!(facts.off_lattice, 0);
    assert!(!facts.complete);
    assert!(!facts.colours_restored, "colliding lattice state must not be colours_restored");
}

/// The first three turns of `wj-I_a.json` leave the lattice: a piece off it is never home or in its own colours and
/// is listed with `OffLattice`, without a place. Taken back, they finish the puzzle again.
#[test]
fn off_the_lattice_nothing_is_finished_and_the_way_back_is() {
    let ctx = ctx();
    let fixture = file("research/jumbling/fixtures/wj-I_a.json");
    let records = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();
    let twists: Vec<Twist> = records[..3].iter().map(|record| Twist::from_record(ctx, record).unwrap()).collect();
    let mut state = State::new(Some(i_a()));
    for twist in &twists {
        assert_eq!(state.apply(ctx, twist, None, &[]).unwrap().status, Status::Admissible);

        let facts = completion::facts(ctx, &state).unwrap();
        assert!(facts.off_lattice > 0);
        assert_eq!((facts.off_lattice, facts.totals.off_lattice), (state.off_lattice_count(), facts.off_lattice));
        assert!(!facts.complete && !facts.colours_restored);
        let totals = &facts.totals;
        assert_eq!(totals.home + totals.position_wrong + totals.turned_in_place + totals.off_lattice, NP);
        assert_eq!(facts.left, NP - totals.home);
        assert!(totals.colour_home <= NP - facts.off_lattice);

        let left = completion::left_pieces(ctx, &state).unwrap();
        assert_eq!(left.len(), facts.left);
        assert!(left.windows(2).all(|w| w[0].piece < w[1].piece));
        for piece in &left {
            let off = !state.is_lattice_piece(piece.piece);
            assert_eq!((piece.issue == PieceIssue::OffLattice, piece.stands.is_none()), (off, off));
        }
        assert_eq!(left.iter().filter(|piece| piece.stands.is_none()).count(), facts.off_lattice);
    }
    for twist in twists.iter().rev() {
        let matrix = Arc::new(transpose(&twist.matrix));
        let back = Twist { grip: twist.grip, matrix, kidx: twist.kidx.map(|k| ctx.kplus.inv[k as usize]) };
        assert_eq!(state.apply(ctx, &back, None, &[]).unwrap().status, Status::Admissible);
    }
    finished("the way back", &state);
}

/// Release measurement: `completion::facts` and `completion::left_pieces` on all `wj-*.json` end states
/// and on the `ej_words.json` states (`EJ4`, `EJ6`, `EJ8`).
#[test]
#[ignore]
fn measure_release_recorded_states() {
    use std::time::Instant;

    let ctx = ctx();
    let fmt_ms = |ns: u128| format!("{}.{:03}", ns / 1_000_000, (ns % 1_000_000) / 1_000);
    let median = |v: &[u128]| {
        if v.len() % 2 == 1 {
            v[v.len() / 2]
        } else {
            (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2
        }
    };

    let measure = |label: &str, state: &State| {
        let _ = completion::facts(ctx, state).unwrap();
        let _ = completion::left_pieces(ctx, state).unwrap();
        let runs = 20usize;
        let mut facts_ns = Vec::with_capacity(runs);
        let mut left_ns = Vec::with_capacity(runs);
        let mut last_facts = None;
        for _ in 0..runs {
            let t0 = Instant::now();
            let f = completion::facts(ctx, state).unwrap();
            facts_ns.push(t0.elapsed().as_nanos());
            last_facts = Some(f);

            let t1 = Instant::now();
            let l = completion::left_pieces(ctx, state).unwrap();
            left_ns.push(t1.elapsed().as_nanos());
            assert_eq!(l.len(), last_facts.as_ref().unwrap().left);
        }
        facts_ns.sort_unstable();
        left_ns.sort_unstable();
        let f = last_facts.unwrap();
        println!(
            "jumble_{label}: poses={} off={} left={} | facts median={} ms worst={} ms | left_pieces median={} ms worst={} ms",
            state.poses().len(),
            f.off_lattice,
            f.left,
            fmt_ms(median(&facts_ns)),
            fmt_ms(*facts_ns.last().unwrap()),
            fmt_ms(median(&left_ns)),
            fmt_ms(*left_ns.last().unwrap()),
        );
    };

    // 1. All wj-*.json fixtures at their end states.
    let mut ia_menu = None;
    for name in ["wj-I_a.json", "wj-I_b.json", "wj-S4.json"] {
        let raw = std::fs::read(repository().join("research/jumbling/fixtures").join(name)).expect(name);
        let fixture = json::parse(&raw).expect("JSON");
        let menu = Arc::new(Menu::from_record(ctx, fixture.get("menu").unwrap()).unwrap());
        if name == "wj-I_a.json" {
            ia_menu = Some(menu.clone());
        }
        let records = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();
        let mut state = State::new(Some(menu));
        for record in records {
            let twist = Twist::from_record(ctx, record).unwrap();
            let out = state.apply(ctx, &twist, None, &[]).unwrap();
            assert_eq!(out.status, Status::Admissible);
        }
        if let Some(expected) =
            fixture.get("stages").and_then(|s| s.get("end")).and_then(|e| e.get("digest")).and_then(Value::as_str)
        {
            assert_eq!(state.digest(ctx), expected, "{name} end digest");
        }
        measure(name, &state);
    }

    // 2. ej_words.json states (EJ4, EJ6, EJ8) if present.
    let ej_path = repository().join("renderer/shell/k2_reference/ej_words.json");
    if ej_path.is_file() {
        let menu = ia_menu.expect("I_a menu loaded");
        let ej = json::parse(&std::fs::read(&ej_path).unwrap()).unwrap();
        let states = ej.get("states").and_then(Value::as_array).unwrap();
        for target in ["EJ4", "EJ6", "EJ8"] {
            let entry = states.iter().find(|s| s.get("name").and_then(Value::as_str) == Some(target)).unwrap();
            let mut state = State::new(Some(menu.clone()));
            for pair in entry.get("word").and_then(Value::as_array).unwrap() {
                let pair = pair.as_array().unwrap();
                let (g, x) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
                let twists = menu.for_cap(ctx, g).unwrap();
                let out = state.apply(ctx, &twists[x], None, &[]).unwrap();
                assert_eq!(out.status, Status::Admissible);
            }
            assert_eq!(state.digest(ctx), entry.get("state_digest").and_then(Value::as_str).unwrap(), "{target}");
            measure(target, &state);
        }
    }
}
