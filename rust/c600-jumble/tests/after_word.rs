//! What stands at a state and after a word (K2, package P8-H): the read of the three gauges ([`cuts::standing_until`])
//! against the reads that it joins, its stop, what its parts cost, and that the repair list stays as it was.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use c600_digest::sha256_hex;
use c600_jumble::model::POLES;
use c600_jumble::observe::{self, cuts};
use c600_jumble::q5::transpose;
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};

/// A letter of the pinned menu: its cap and its item.
type Letter = (usize, usize);

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

struct Setup {
    ctx: Context,
    menu: Arc<Menu>,
    records: Vec<Value>,
}

impl Setup {
    fn load() -> Setup {
        let ctx = Context::load(&repository().join("assets")).expect("the jumbling model loads");
        let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("the fixture");
        let fixture = json::parse(&fixture).expect("the I_a fixture is JSON");
        let menu = Menu::from_record(&ctx, fixture.get("menu").expect("a menu")).expect("the pinned I_a menu");
        let journal = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array);
        Setup { ctx, menu: Arc::new(menu), records: journal.expect("the journal's records").to_vec() }
    }

    fn twist(&self, (cap, item): Letter) -> Twist {
        self.menu.item_at(&self.ctx, cap, item).expect("a menu item")
    }

    /// The state after the first `n` records of the pinned journal.
    fn after(&self, n: usize) -> State {
        let mut state = State::new(Some(self.menu.clone()));
        for record in &self.records[..n] {
            let twist = Twist::from_record(&self.ctx, record).expect("a menu record");
            self.play(&mut state, &twist);
        }
        state
    }

    /// A visible start of the acceptance words, by its name.
    fn visible_start(&self, name: &str) -> State {
        let file =
            std::fs::read(repository().join("renderer/shell/k2_reference/ej_words.json")).expect("ej_words.json");
        let file = json::parse(&file).expect("JSON");
        let starts = file.get("states").and_then(Value::as_array).expect("states");
        let start = starts.iter().find(|s| s.get("name").and_then(Value::as_str) == Some(name)).expect("the start");
        assert_eq!(start.get("hidden"), Some(&Value::Bool(false)), "{name} is visible");
        let mut state = State::new(Some(self.menu.clone()));
        for pair in start.get("word").and_then(Value::as_array).expect("word") {
            let pair = pair.as_array().expect("a letter");
            let (cap, item) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
            self.play(&mut state, &self.twist((cap, item)));
        }
        assert_eq!(state.digest(&self.ctx), start.get("state_digest").and_then(Value::as_str).unwrap(), "{name}");
        state
    }

    fn play(&self, state: &mut State, twist: &Twist) {
        assert_eq!(state.apply(&self.ctx, twist, None, &[]).expect("no engine error").status, Status::Admissible);
    }

    /// The states that the brief names, by their greatest height. A state of height 2 early in a solve and a later one
    /// cost very differently, so both are here.
    fn starts(&self) -> Vec<(&'static str, i64, State)> {
        let starts = vec![
            ("3 turns", 2, self.after(3)),
            ("40 turns", 2, self.after(40)),
            ("EJ6", 6, self.visible_start("EJ6")),
            ("EJ8", 8, self.visible_start("EJ8")),
        ];
        for (name, height, state) in &starts {
            let (totals, _) = observe::height_totals_until(&self.ctx, state, 1, Cancel::NEVER).expect("the heights");
            assert_eq!(totals.get("max_left_height").and_then(Value::as_i64), Some(*height), "{name}");
        }
        starts
    }

    /// The first misaligned cap that can turn and that such another one meets: the repair list has pairs there.
    fn cap_with_repairs(&self, state: &mut State) -> usize {
        let summary = cuts::rim_summary(&self.ctx, state, None, None).expect("the rims");
        let rows = summary.get("rows").and_then(Value::as_array).expect("rows");
        let open = |c: usize| rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|n| n > 0);
        let meets = |state: &mut State, c: usize| {
            let table = cuts::covers(&self.ctx, state, c as i64, Some(0)).expect("the caps that it meets");
            let met = table.get("domain").and_then(Value::as_array).expect("a domain").to_vec();
            met.iter().filter_map(Value::as_i64).any(|d| open(d as usize))
        };
        (0..POLES).find(|&c| open(c) && meets(state, c)).expect("a cap with repairs")
    }

    /// A legal word of `n` letters from `state`, drawn with a fixed seed.
    fn legal_word(&self, state: &State, n: usize, draw: &mut Draw) -> Vec<Letter> {
        let (mut end, mut word) = (state.clone(), Vec::new());
        while word.len() < n {
            let letter = (draw.below(POLES), draw.below(self.menu.items.len()));
            let twist = self.twist(letter);
            if twist.kidx == Some(0) {
                continue;
            }
            if end.apply(&self.ctx, &twist, None, &[]).expect("no engine error").status == Status::Admissible {
                word.push(letter);
            }
        }
        word
    }
}

/// SplitMix64.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(Setup::load)
}

/// Whole microseconds, written in milliseconds: this crate has no floating-point type (CT-KN2-05).
fn millis(micros: u128) -> String {
    format!("{}.{}", micros / 1000, micros % 1000 / 100)
}

/// The middle and the longest of `runs` timings.
fn timed(runs: usize, mut work: impl FnMut()) -> String {
    let run = |_| {
        let start = Instant::now();
        work();
        start.elapsed().as_micros()
    };
    middle_and_longest((0..runs).map(run).collect())
}

fn middle_and_longest(mut micros: Vec<u128>) -> String {
    micros.sort_unstable();
    format!("{:>8} / {:>8}", millis(micros[micros.len() / 2]), millis(micros[micros.len() - 1]))
}

/// The gauges of a state are what the reads of their own say: the survey of all 600 caps, the rim summary, the misaligned
/// cut cells and the totals by height.
fn stands_as_its_own_reads_say(name: &str, state: &State) {
    let (ctx, all) = (&setup().ctx, (0..POLES).collect::<Vec<_>>());
    let got = cuts::standing_until(ctx, &mut state.clone(), Cancel::NEVER).expect("the gauges");
    let n = observe::seam_cells_until(ctx, state, Cancel::NEVER).expect("the cells").cells.len() as i64;
    assert_eq!(got.counts.n, n, "{name}: N");
    assert_eq!(cuts::counts_until(ctx, state, Cancel::NEVER).unwrap(), got.counts, "{name}: the counts by themselves");
    assert_eq!(got.caps, state.clone().survey(ctx, &all, None).unwrap(), "{name}: the caps");

    let rims = cuts::rim_summary(ctx, &mut state.clone(), None, None).unwrap();
    let rims = rims.get("rows").and_then(Value::as_array).unwrap();
    let blocked = |row: &Value| row.get("blocked") == Some(&Value::Bool(true));
    assert_eq!(got.blocked(), (0..POLES as u32).filter(|&c| blocked(&rims[c as usize])).collect::<Vec<_>>(), "{name}");

    let (totals, _) = observe::height_totals_until(ctx, state, 1, Cancel::NEVER).unwrap();
    let totals = totals.get("height_counts").unwrap();
    for (key, height) in [("n_0", 0), ("n_2", 2), ("n_4", 4), ("n_6", 6)] {
        let there = got.counts.heights.get(&height).copied().unwrap_or(0);
        assert_eq!(totals.get(key).and_then(Value::as_i64), Some(there), "{name}: height {height}");
    }
    assert_eq!(totals.get("n_above_6").and_then(Value::as_i64), Some(got.counts.above_6()), "{name}: above 6");
    let largest = totals.get("max_above_6").unwrap().as_i64();
    assert_eq!(got.counts.largest_above_6(), largest, "{name}: the largest height above 6");
    assert_eq!(largest.is_some(), got.counts.above_6() > 0, "{name}: it is there where a piece stands above 6");
    assert_eq!(got.counts.heights.values().sum::<i64>(), 177_120, "{name}: every piece has one height");
}

#[test]
fn the_gauges_of_a_state_are_what_its_own_reads_say() {
    let s = setup();
    let solved = cuts::standing_until(&s.ctx, &mut State::new(Some(s.menu.clone())), Cancel::NEVER).unwrap();
    assert_eq!((solved.counts.n, solved.blocked()), (0, vec![]), "nothing is misaligned at the start");
    for (name, _, start) in s.starts() {
        stands_as_its_own_reads_say(name, &start);
        let mut draw = Draw(1);
        for word in 0..3 {
            let mut end = start.clone();
            s.legal_word(&start, 3, &mut draw).into_iter().for_each(|letter| s.play(&mut end, &s.twist(letter)));
            stands_as_its_own_reads_say(&format!("{name}, word {word}"), &end);
        }
    }
}

/// The read ends at the first yes to its question, wherever that comes, asks nothing more and leaves the state with the
/// caches that it had. It asks often: between two questions lies no more than one cap.
#[test]
fn the_read_of_the_gauges_stops_where_it_is_told_to() {
    let s = setup();
    // The shared tables ask too while they are built, which happens once.
    observe::tables_until(&s.ctx, Cancel::NEVER).expect("the shared tables");
    let state = s.after(40);
    let stopped_at = |at: u64, read: &dyn Fn(&mut State, Cancel) -> Result<(), Halt>| {
        let (asked, mut copy) = (Cell::new(0), state.clone());
        let before = copy.cache_state();
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() >= at
        };
        let ended = read(&mut copy, Cancel(Some(&stop)));
        assert!(ended.is_ok() || copy.cache_state() == before, "a stop at question {at} left something behind");
        (ended, asked.get())
    };
    type Read<'a> = &'a dyn Fn(&mut State, Cancel) -> Result<(), Halt>;
    let gauges: Read = &|state, cancel| cuts::standing_until(&s.ctx, state, cancel).map(|_| ());
    let counts: Read = &|state, cancel| cuts::counts_until(&s.ctx, state, cancel).map(|_| ());
    for (read, least) in [(gauges, POLES as u64), (counts, 40)] {
        let (whole, questions) = stopped_at(u64::MAX, read);
        assert_eq!(whole, Ok(()));
        assert!(questions >= least, "{questions} questions");
        for at in (1..=questions).step_by((questions / 24).max(1) as usize).chain([questions]) {
            assert_eq!(stopped_at(at, read), (Err(Halt::Cancelled), at), "of {questions}");
        }
    }
}

/// The repair list is byte for byte the one from before the comparison of its rows was built (P8-H, test 6): the digests
/// were taken from the unchanged engine. The whole list early in a solve, and the first pairs of two deep ones.
#[test]
fn the_repair_list_is_byte_for_byte_the_same() {
    let s = setup();
    let list = |state: &State, cap: usize, pairs: Option<u64>| {
        let list = cuts::repair_list(&s.ctx, state, cap as i64, pairs, None, None).expect("the list");
        let rows = |field| list.get(field).and_then(Value::as_array).map_or(0, |rows| rows.len());
        assert!(rows("rows") > 0 || rows("outcomes") > 0, "a list without a pair proves nothing");
        sha256_hex(list.canonical().as_bytes())
    };
    let got: Vec<String> = [(s.after(3), None), (s.visible_start("EJ6"), Some(2)), (s.visible_start("EJ8"), Some(2))]
        .into_iter()
        .map(|(mut state, pairs)| {
            let cap = s.cap_with_repairs(&mut state);
            format!("{cap}:{}", list(&state, cap, pairs))
        })
        .collect();
    let before = [
        "57:0e45d171959fea26ca8192fde3c59081e752fc2b0735e8a86f3afa5ae0ebe5e1",
        "9:a1805ca22c3a2a078093aa50a21194fce51d2ba473033cc1b332f977cea06560",
        "2:b7afb509fa6ad1170aa9a4164a271f9c89fa0b97b961d81bdc05bcf529f7e511",
    ];
    assert_eq!(got, before);
}

/// Milliseconds, middle / longest of the runs, of each part of the answer on the state after a legal word of three
/// letters. `cargo test --release --locked --offline -p c600-jumble --test after_word -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, for a release build"]
fn measure_the_parts_after_a_word_of_three() {
    let s = setup();
    let all: Vec<usize> = (0..POLES).collect();
    let first = Instant::now();
    observe::tables_until(&s.ctx, Cancel::NEVER).expect("the shared tables");
    println!("the shared tables, once per program: {} ms", millis(first.elapsed().as_micros()));
    for (name, height, start) in s.starts() {
        let word: Vec<Twist> = s.legal_word(&start, 3, &mut Draw(600)).into_iter().map(|l| s.twist(l)).collect();
        let end_of = |start: &State| {
            let mut end = start.clone();
            word.iter().for_each(|twist| s.play(&mut end, twist));
            end
        };
        let end = end_of(&start);
        let statuses = end.clone().survey(&s.ctx, &all, None).expect("the survey");
        let blocked = statuses.iter().filter(|&&status| status == Status::Blocked).count();
        let one = statuses.iter().position(|&status| status == Status::Blocked).unwrap_or(0);
        let n = observe::seam_cells_until(&s.ctx, &end, Cancel::NEVER).expect("N").cells.len();
        println!("{name}, height {height}: after the word N = {n}, {blocked} caps blocked");
        println!("  the end state          {}", timed(9, || drop(end_of(&start))));
        println!(
            "  N                      {}",
            timed(9, || {
                observe::seam_cells_until(&s.ctx, &end, Cancel::NEVER).expect("N");
            })
        );
        println!(
            "  the heights            {}",
            timed(9, || {
                observe::height_totals_until(&s.ctx, &end, 1, Cancel::NEVER).expect("the heights");
            })
        );
        println!(
            "  all 600 caps           {}",
            timed(5, || {
                end.clone().survey(&s.ctx, &all, None).expect("the survey");
            })
        );
        println!(
            "  one cap, blocked       {}",
            timed(9, || {
                end.clone().straddler_set(&s.ctx, one, None).expect("the cap");
            })
        );
        let open = statuses.iter().position(|&status| status == Status::Admissible).expect("a cap that can turn");
        println!(
            "  one cap, open          {}",
            timed(9, || {
                end.clone().straddler_set(&s.ctx, open, None).expect("the cap");
            })
        );
    }
}

/// Milliseconds, middle / longest of 24 steps, of one step of the walk back that says N and the heights at every step of
/// a solve: the turn is undone, the state's digest is taken, and its counts are read. No pose that the walk meets has
/// been read before. Then the counts alone.
/// `cargo test --release --locked --offline -p c600-jumble --test after_word a_step_back -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, for a release build"]
fn measure_a_step_back() {
    let s = setup();
    for (name, height, mut state) in s.starts().into_iter().skip(1) {
        let word: Vec<Twist> = s.legal_word(&state, 24, &mut Draw(24)).into_iter().map(|l| s.twist(l)).collect();
        word.iter().for_each(|twist| s.play(&mut state, twist));
        // A model of its own, whose memory holds the poses of the head alone, as when a solve is opened.
        let ctx = Context::load(&repository().join("assets")).expect("the jumbling model loads");
        cuts::counts_until(&ctx, &state, Cancel::NEVER).expect("the counts of the head");
        let (mut steps, mut counts) = (Vec::new(), Vec::new());
        for turn in word.iter().rev() {
            let begun = Instant::now();
            s.play(&mut state, &Twist::new(&ctx, turn.grip, transpose(&turn.matrix)).expect("the turn back"));
            state.digest(&ctx);
            let read = Instant::now();
            cuts::counts_until(&ctx, &state, Cancel::NEVER).expect("the counts");
            counts.push(read.elapsed().as_micros());
            steps.push(begun.elapsed().as_micros());
        }
        let (steps, counts) = (middle_and_longest(steps), middle_and_longest(counts));
        println!("{name}, height {height}: a step {steps}, its counts alone {counts}");
    }
}
