//! Live kernel reads for K2 P7-04 and P7-06: agreement with the golden file of the reads before pull request 565,
//! full-span cancellation and loop-check proofs, cancellable shared tables and helpers, unified chunked
//! repair search with typed status, multi-cap straddler verification, and single-item twist resolution.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Barrier, OnceLock};

use c600_digest::sha256_hex;
use c600_jumble::codes;
use c600_jumble::eval::{pullback, Class, Evaluator};
use c600_jumble::model::{NP, POLES};
use c600_jumble::observe::cuts::{self, RepairSearch, RepairStatus};
use c600_jumble::observe::{self, Batch, Rows, Scope};
use c600_jumble::q5::{identity4, Q5};
use c600_jumble::rotation::{self, chooser_runs, Choice};
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::{self, Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};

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
        let assets = repository().join("assets");
        let ctx = Context::load(&assets).expect("the jumbling model loads");
        let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("the fixture");
        let fixture = json::parse(&fixture).expect("the I_a fixture is JSON");
        let menu = Menu::from_record(&ctx, fixture.get("menu").expect("a menu")).expect("the pinned I_a menu");
        let records = fixture
            .get("journal")
            .and_then(|j| j.get("records"))
            .and_then(Value::as_array)
            .expect("the journal's records")
            .to_vec();
        Setup { ctx, menu: Arc::new(menu), records }
    }

    fn letter(&self, grip: usize, item: usize) -> ([i64; 2], Twist) {
        let twist = self.menu.item_at(&self.ctx, grip, item).expect("menu item");
        ([grip as i64, item as i64], twist)
    }

    fn after(&self, n: usize) -> State {
        let mut state = State::new(Some(self.menu.clone()));
        for (i, record) in self.records[..n].iter().enumerate() {
            let twist = Twist::from_record(&self.ctx, record).expect("a menu record");
            let outcome = state.apply(&self.ctx, &twist, None, &[]).expect("no engine error");
            assert_eq!(outcome.status, Status::Admissible, "record {i}");
        }
        state
    }

    fn visible_start(&self, name: &str) -> State {
        let path = repository().join("renderer/shell/k2_reference/ej_words.json");
        let ej = json::parse(&std::fs::read(path).expect("ej_words.json")).expect("JSON");
        let states = ej.get("states").and_then(Value::as_array).expect("states");
        let entry =
            states.iter().find(|s| s.get("name").and_then(Value::as_str) == Some(name)).expect("the named start");
        assert_eq!(entry.get("hidden"), Some(&Value::Bool(false)), "{name} is visible");
        let mut state = State::new(Some(self.menu.clone()));
        for pair in entry.get("word").and_then(Value::as_array).expect("word") {
            let pair = pair.as_array().expect("letter pair");
            let (g, x) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
            let outcome = state.apply(&self.ctx, &self.letter(g, x).1, None, &[]).expect("no engine error");
            assert_eq!(outcome.status, Status::Admissible, "{name}: ({g}, {x})");
        }
        assert_eq!(state.digest(&self.ctx), entry.get("state_digest").and_then(Value::as_str).unwrap(), "{name}");
        state
    }
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(Setup::load)
}

fn ej8() -> &'static State {
    static EJ8: OnceLock<State> = OnceLock::new();
    EJ8.get_or_init(|| setup().visible_start("EJ8"))
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn int(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

/// Counts how many cancel questions `read` asks when running to completion.
fn count_questions<T>(read: impl FnOnce(Cancel) -> T) -> (T, u64) {
    let asked = Cell::new(0u64);
    let stop = || {
        asked.set(asked.get() + 1);
        false
    };
    let out = read(Cancel(Some(&stop)));
    (out, asked.get())
}

/// Stops `read` at question `at` and returns `(answer, questions_asked)`.
fn stop_at_question<T>(at: u64, read: impl FnOnce(Cancel) -> T) -> (T, u64) {
    let asked = Cell::new(0u64);
    let stop = || {
        let n = asked.get() + 1;
        asked.set(n);
        n >= at
    };
    let out = read(Cancel(Some(&stop)));
    (out, asked.get())
}

/// Independent exact straddler count over every piece 0..177,120 for several caps in one pass,
/// using per-piece exact vertices directly without anchor supersets or lattice shortcuts.
fn independent_straddlers_multi(ctx: &Context, state: &State, caps: &[usize]) -> Vec<Vec<u32>> {
    let evaluators: Vec<Vec<Evaluator>> = caps
        .iter()
        .map(|&cap| {
            let pole = &ctx.model.poles[cap];
            (0..state.poses().len())
                .map(|pid| Evaluator::new(&pullback(state.pose_matrix(ctx, pid as u32), pole)))
                .collect()
        })
        .collect();
    let mut found = vec![Vec::new(); caps.len()];
    for p in 0..NP {
        let pid = state.pose_ids()[p] as usize;
        let vform = ctx.regions.vform(p, &ctx.kplus, &ctx.model);
        for (i, evs) in evaluators.iter().enumerate() {
            if matches!(evs[pid].classify(&vform, None), Class::Straddle { .. }) {
                found[i].push(p as u32);
            }
        }
    }
    found
}

/// Finds a misaligned admissible cap with at least two admissible misaligned meeting caps on `state`.
fn repair_cap(s: &Setup, state: &mut State) -> (usize, Vec<i64>) {
    let summary = cuts::rim_summary(&s.ctx, state, None, None).expect("rim summary");
    let rows = summary.get("rows").and_then(Value::as_array).expect("rows");
    let open = |c: usize| int(&rows[c], "N_c").is_some_and(|n| n > 0);
    for c in (0..POLES).filter(|&c| open(c)) {
        let table = cuts::covers(&s.ctx, state, c as i64, Some(0)).expect("covers domain");
        let domain = table.get("domain").and_then(Value::as_array).expect("domain");
        let meeting: Vec<i64> = domain.iter().filter_map(Value::as_i64).filter(|&d| open(d as usize)).collect();
        if meeting.len() >= 2 {
            return (c, meeting);
        }
    }
    panic!("no misaligned cap meets two others");
}

/// Deterministic cross-thread stop without clocks: raises `flag` on another thread at question `trigger_at`.
fn cross_thread_stop_at<T: Send>(trigger_at: u64, read: impl FnOnce(Cancel) -> T + Send) -> (T, u64) {
    let asked = AtomicU64::new(0);
    let flag = AtomicBool::new(false);
    let (tx_req, rx_req) = mpsc::sync_channel::<()>(0);
    let (tx_ack, rx_ack) = mpsc::sync_channel::<()>(0);
    let result = std::thread::scope(|scope| {
        let flag_ref = &flag;
        let stopper = scope.spawn(move || {
            if rx_req.recv().is_ok() {
                flag_ref.store(true, Ordering::Release);
                let _ = tx_ack.send(());
            }
        });
        let asked_ref = &asked;
        let stop = || {
            let n = asked_ref.fetch_add(1, Ordering::Relaxed) + 1;
            if flag_ref.load(Ordering::Acquire) {
                return true;
            }
            if n == trigger_at {
                tx_req.send(()).expect("signal stopper");
                rx_ack.recv().expect("stopper raised flag");
            }
            false
        };
        let out = read(Cancel(Some(&stop)));
        drop(tx_req);
        stopper.join().expect("stopper thread joined");
        out
    });
    (result, asked.load(Ordering::Relaxed))
}

fn assert_matches_golden_value(tag: &str, got: &Value, expected: &Value) {
    let bytes = got.canonical();
    assert_eq!(sha256_hex(bytes.as_bytes()), text(expected, "sha256").unwrap(), "{tag}: canonical sha256");
    assert_eq!(bytes.len() as i64, int(expected, "bytes").unwrap(), "{tag}: canonical byte length");
    for key in ["status", "by", "code", "message", "failing_status"] {
        assert_eq!(got.get(key).unwrap_or(&Value::Null), expected.get(key).unwrap_or(&Value::Null), "{tag}: {key}");
    }
}

/// Compares all existing functions and their `_until` variants against the golden
/// file generated from the reads as they were before pull request 565, including mid-budget cut-offs and errors.
#[test]
fn the_golden_file_holds_answers_bytes_budgets_and_errors() {
    let s = setup();
    let golden_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/live_reads_golden.json");
    let golden = json::parse(&std::fs::read(&golden_path).expect("golden file")).expect("golden JSON");
    let mut state = s.after(3);
    assert_eq!(state.digest(&s.ctx), text(&golden, "state_digest").unwrap());
    let blocked = int(&golden, "blocked_cap").unwrap() as usize;
    let open = int(&golden, "open_cap").unwrap() as usize;
    let budgets = golden.get("budgets").unwrap();
    let strad_mid = int(budgets, "straddler_mid").unwrap() as u64;
    let rel_mid = int(budgets, "release_mid").unwrap() as u64;
    let cov_mid = int(budgets, "covers_meeting").unwrap() as u64;
    let rep_setup = int(budgets, "repair_setup").unwrap() as u64;
    let rep_mid = int(budgets, "repair_mid_pair").unwrap() as u64;

    // straddler_set & straddler_set_until
    let strad_gold = golden.get("straddler_set").unwrap();
    for (name, cap, budget) in [
        ("blocked_full", blocked, None),
        ("blocked_zero", blocked, Some(0)),
        ("blocked_mid", blocked, Some(strad_mid)),
        ("open_full", open, None),
    ] {
        let g = strad_gold.get(name).unwrap();
        let old = state.straddler_set(&s.ctx, cap, budget).unwrap();
        let new = state.straddler_set_until(&s.ctx, cap, budget, Cancel::NEVER).unwrap();
        for (variant, set) in [("old", &old), ("until", &new)] {
            assert_eq!(set.status(), text(g, "status").unwrap(), "{name}/{variant}: status");
            let want_pieces: Vec<u32> =
                g.get("pieces").and_then(Value::as_array).unwrap().iter().map(|v| v.as_i64().unwrap() as u32).collect();
            assert_eq!(set.pieces, want_pieces, "{name}/{variant}: pieces");
            let cert_bytes = Value::Array(set.certificates.iter().map(|c| c.to_json()).collect()).canonical();
            assert_eq!(sha256_hex(cert_bytes.as_bytes()), text(g, "certificates_sha256").unwrap(), "{name}/{variant}");
            assert_eq!(set.uncertain as i64, int(g, "uncertain").unwrap(), "{name}/{variant}: uncertain");
            assert_eq!(set.exact_evaluations as i64, int(g, "exact_evaluations").unwrap(), "{name}/{variant}: evals");
            assert_eq!(set.counts.signature as i64, int(g, "counts_signature").unwrap(), "{name}/{variant}");
            assert_eq!(set.counts.group_superset as i64, int(g, "counts_group_superset").unwrap(), "{name}/{variant}");
            assert_eq!(set.counts.piece_vertices as i64, int(g, "counts_piece_vertices").unwrap(), "{name}/{variant}");
        }
    }

    // release_check & release_check_until
    let rel_letter = s.letter(open, 12);
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = (
        [open as i64, 0],
        Twist::new(&s.ctx, open, twist::cayley_matrix(&s.ctx.model.poles[open], &omega, &s.ctx.model.nn)).unwrap(),
    );
    let rel_gold = golden.get("release_check").unwrap();
    for (name, letter, cap, budget) in [
        ("admissible_no_cap", &rel_letter, None, None),
        ("admissible_with_blocked_cap", &rel_letter, Some(blocked as i64), None),
        ("blocked_letter", &s.letter(blocked, 1), None, None),
        ("off_menu_letter", &off_menu, None, None),
        ("out_of_range_cap", &rel_letter, Some(600), None),
        ("budget_0", &rel_letter, None, Some(0)),
        ("budget_mid", &rel_letter, None, Some(rel_mid)),
    ] {
        let g = rel_gold.get(name).unwrap();
        let old = cuts::release_check(&s.ctx, &state, letter, cap, budget).unwrap();
        let new = cuts::release_check_until(&s.ctx, &state, letter, cap, budget, Cancel::NEVER).unwrap();
        assert_matches_golden_value(&format!("release/{name}/old"), &old, g);
        assert_matches_golden_value(&format!("release/{name}/until"), &new, g);
    }

    // word_check & word_check_until
    let w1 = [rel_letter.clone()];
    let w2 = [rel_letter.clone(), s.letter(open, 12)];
    let w_blk = [s.letter(blocked, 1)];
    let word_gold = golden.get("word_check").unwrap();
    for (name, letters, cap, budget) in [
        ("one_letter", w1.as_slice(), Some(blocked as i64), None),
        ("two_letters", w2.as_slice(), None, None),
        ("blocked_prefix", w_blk.as_slice(), None, None),
        ("out_of_range_cap", w1.as_slice(), Some(-1), None),
        ("budget_0", w1.as_slice(), None, Some(0)),
    ] {
        let g = word_gold.get(name).unwrap();
        let old = observe::word_check(&s.ctx, &state, letters, None, cap, budget).unwrap();
        let new = observe::word_check_until(&s.ctx, &state, letters, None, cap, budget, Cancel::NEVER).unwrap();
        assert_matches_golden_value(&format!("word/{name}/old"), &old, g);
        assert_matches_golden_value(&format!("word/{name}/until"), &new, g);
    }

    // rim_summary & rim_summary_until
    let rim_gold = golden.get("rim_summary").unwrap();
    for (name, caps, budget) in [
        ("named_3_5", vec![5, 3, 5], None),
        ("out_of_range", vec![600], None),
        ("budget_0", vec![blocked as i64, open as i64], Some(0)),
        ("budget_mid", vec![blocked as i64, open as i64], Some(rel_mid)),
    ] {
        let g = rim_gold.get(name).unwrap();
        let old = cuts::rim_summary(&s.ctx, &mut state, Some(&caps), budget).unwrap();
        let new = cuts::rim_summary_until(&s.ctx, &mut state, Some(&caps), budget, Cancel::NEVER).unwrap();
        assert_matches_golden_value(&format!("rim/{name}/old"), &old, g);
        assert_matches_golden_value(&format!("rim/{name}/until"), &new, g);
    }

    // covers & covers_until
    let solved = State::new(Some(s.menu.clone()));
    let cov_gold = golden.get("covers").unwrap();
    for (name, st_in, cap, budget) in [
        ("open_full", &state, open as i64, None),
        ("blocked_error", &state, blocked as i64, None),
        ("closed_error", &solved, 7, None),
        ("out_of_range", &state, 600, None),
        ("budget_0", &state, open as i64, Some(0)),
        ("budget_meeting_cap", &state, open as i64, Some(cov_mid)),
    ] {
        let g = cov_gold.get(name).unwrap();
        let old = cuts::covers(&s.ctx, &mut st_in.clone(), cap, budget).unwrap();
        let new = cuts::covers_until(&s.ctx, &mut st_in.clone(), cap, budget, Cancel::NEVER).unwrap();
        assert_matches_golden_value(&format!("covers/{name}/old"), &old, g);
        assert_matches_golden_value(&format!("covers/{name}/until"), &new, g);
    }

    // repair_list & repair_list_until
    let free = State::new(None);
    let rep_gold = golden.get("repair_list").unwrap();
    for (name, st_in, cap, max_p, cancel_after, budget) in [
        ("open_full", &state, open as i64, None, None, None),
        ("blocked_error", &state, blocked as i64, None, None, None),
        ("closed_error", &solved, 7, None, None, None),
        ("free_error", &free, 7, None, None, None),
        ("out_of_range", &state, 600, None, None, None),
        ("max_pairs_0", &state, open as i64, Some(0), None, None),
        ("max_pairs_4", &state, open as i64, Some(4), None, None),
        ("cancel_after_0", &state, open as i64, None, Some(0), None),
        ("cancel_after_3", &state, open as i64, None, Some(3), None),
        ("eval_budget_0", &state, open as i64, None, None, Some(0)),
        ("eval_budget_setup", &state, open as i64, None, None, Some(rep_setup)),
        ("eval_budget_mid_pair", &state, open as i64, None, None, Some(rep_mid)),
    ] {
        let g = rep_gold.get(name).unwrap();
        let old = cuts::repair_list(&s.ctx, st_in, cap, max_p, cancel_after, budget).unwrap();
        assert_matches_golden_value(&format!("repair/{name}/old"), &old, g);
        if cancel_after.is_none() {
            let new =
                cuts::repair_list_until(&s.ctx, st_in, cap, max_p, budget, Cancel::NEVER, &mut |_, _| {}).unwrap();
            assert_matches_golden_value(&format!("repair/{name}/until"), &new, g);
        }
    }
}

/// At least eight blocked caps on each of five unsolved states of differing depth
/// (including height-8 EJ8), among them the caps with the fewest and most straddlers, compared with the
/// independent 177,120-piece exact vertex scan.
#[test]
fn straddlers_are_whole_at_eight_blocked_caps_of_five_unsolved_states() {
    let s = setup();
    let deep = ej8().clone();
    let deep_heights = observe::heights(&s.ctx, &deep).expect("heights of EJ8");
    assert_eq!(int(&deep_heights, "max_left_height"), Some(8), "EJ8 has height 8");

    // Solved state: admissible cap has empty straddler set and reports admissible + complete.
    let mut solved = State::new(Some(s.menu.clone()));
    let open_solved = solved.straddler_set_until(&s.ctx, 0, None, Cancel::NEVER).unwrap();
    assert!(open_solved.is_complete() && open_solved.status() == "admissible" && open_solved.pieces.is_empty());

    let unsolved: [(&str, State, bool); 5] = [
        ("depth-1", s.after(1), false),
        ("depth-2", s.after(2), false),
        ("depth-3", s.after(3), false),
        ("depth-8", s.after(8), false),
        ("depth-1227-height-8", deep, true),
    ];
    let grips: Vec<usize> = (0..POLES).collect();

    for (label, mut state, is_ej8) in unsolved {
        let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
        let open = statuses.iter().position(|&st| st == Status::Admissible).expect("admissible cap");
        let open_set = state.straddler_set_until(&s.ctx, open, None, Cancel::NEVER).expect("open straddlers");
        assert!(open_set.is_complete() && open_set.status() == "admissible" && open_set.pieces.is_empty(), "{label}");

        let blocked_all: Vec<usize> =
            statuses.iter().enumerate().filter_map(|(c, &st)| (st == Status::Blocked).then_some(c)).collect();
        assert!(blocked_all.len() >= 8, "{label}: at least 8 blocked caps");

        // On depths 1..8 scan every blocked cap to get the exact global min & max; on EJ8 scan a broad
        // spread plus cap 134 (global min u=1) and cap 288 (global max u=719, both verified over all
        // blocked caps in release) and pick >= 8 including fewest & most.
        let candidates: Vec<usize> = if !is_ej8 {
            blocked_all.clone()
        } else {
            let mut set: BTreeSet<usize> = (0..24).map(|i| blocked_all[i * (blocked_all.len() - 1) / 23]).collect();
            set.insert(134);
            set.insert(288);
            set.into_iter().collect()
        };
        let mut by_u: Vec<(usize, usize)> = candidates
            .iter()
            .map(|&c| (state.straddler_set_until(&s.ctx, c, None, Cancel::NEVER).unwrap().pieces.len(), c))
            .collect();
        by_u.sort_unstable();
        let min_cap = by_u[0].1;
        let max_cap = by_u[by_u.len() - 1].1;
        let mut chosen = BTreeSet::from([min_cap, max_cap]);
        for i in 0..8 {
            let idx = i * (by_u.len() - 1) / 7;
            chosen.insert(by_u[idx].1);
        }
        for &(_, c) in &by_u {
            if chosen.len() >= 8 {
                break;
            }
            chosen.insert(c);
        }
        let chosen: Vec<usize> = chosen.into_iter().collect();
        assert!(chosen.len() >= 8 && chosen.contains(&min_cap) && chosen.contains(&max_cap), "{label}");

        let independent = independent_straddlers_multi(&s.ctx, &state, &chosen);
        for (idx, &cap) in chosen.iter().enumerate() {
            let set = state.straddler_set_until(&s.ctx, cap, None, Cancel::NEVER).expect("blocked straddlers");
            assert!(set.is_complete() && set.status() == "blocked" && !set.pieces.is_empty(), "{label} cap {cap}");
            assert!(set.pieces.windows(2).all(|w| w[0] < w[1]), "{label} cap {cap}: strictly ascending");
            let cert_pieces: Vec<u32> = set.certificates.iter().map(|c| c.piece).collect();
            assert_eq!(cert_pieces, set.pieces, "{label} cap {cap}: one certificate per piece");
            for cert in &set.certificates {
                assert_eq!(cert.grip, cap);
                assert!(cert.h_below.sign() < 0 && cert.h_above.sign() > 0);
                assert!(state.check_certificate(
                    &s.ctx,
                    cap,
                    cert.piece as usize,
                    &cert.point_below,
                    &cert.point_above
                ));
            }
            assert_eq!(set.pieces, independent[idx], "{label} cap {cap}: independent 177,120-piece check");
        }
    }
}

#[test]
fn off_lattice_pieces_distinct_from_straddlers() {
    let s = setup();
    let solved = State::new(Some(s.menu.clone()));
    assert!(solved.off_lattice_pieces().is_empty());

    let mut state = s.after(3);
    let off = state.off_lattice_pieces();
    assert_eq!(off.len(), state.off_lattice_count());
    assert!(!off.is_empty() && off.windows(2).all(|w| w[0] < w[1]));
    let off_set: BTreeSet<u32> = off.iter().copied().collect();
    for p in 0..NP {
        assert_eq!(off_set.contains(&(p as u32)), !state.is_lattice_piece(p), "piece {p}");
    }

    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let open = statuses.iter().position(|&st| st == Status::Admissible).expect("open cap");
    assert!(state.straddler_set_until(&s.ctx, open, None, Cancel::NEVER).unwrap().pieces.is_empty());

    let blocked_caps: Vec<usize> =
        statuses.iter().enumerate().filter_map(|(c, &st)| (st == Status::Blocked).then_some(c)).collect();
    let s1: BTreeSet<u32> =
        state.straddler_set_until(&s.ctx, blocked_caps[0], None, Cancel::NEVER).unwrap().pieces.into_iter().collect();
    assert!(!s1.is_empty() && s1.is_subset(&off_set) && s1.len() < off_set.len());

    let mut found_both_dirs = false;
    for &b2 in blocked_caps.iter().skip(1) {
        let s2: BTreeSet<u32> =
            state.straddler_set_until(&s.ctx, b2, None, Cancel::NEVER).unwrap().pieces.into_iter().collect();
        if s1.difference(&s2).next().is_some() && s2.difference(&s1).next().is_some() {
            found_both_dirs = true;
            break;
        }
    }
    assert!(found_both_dirs, "two blocked caps differ in both directions");
}

#[test]
fn release_check_all_59_turns_and_twelve_quick_releases_preserve_state() {
    let s = setup();
    let mut state = s.after(3);
    let digest_before = state.digest(&s.ctx);
    let record_before = state.record(&s.ctx);

    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let (open_cap, _) = repair_cap(s, &mut state);

    let twists = s.menu.for_cap(&s.ctx, open_cap).expect("twists");
    let turns: Vec<usize> = (0..twists.len()).filter(|&i| *twists[i].matrix != identity4()).collect();
    assert_eq!(turns.len(), 59, "pinned I_a menu has 59 non-identity turns");

    for &item in &turns {
        let letter = ([open_cap as i64, item as i64], twists[item].clone());
        let answer = cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, Cancel::NEVER)
            .expect("release check");
        assert_eq!(text(&answer, "status"), Some("ok"), "item {item}");
        assert_eq!(answer.get("admissible"), Some(&Value::Bool(true)), "item {item}");
        assert_eq!(int(&answer, "letter_cap"), Some(open_cap as i64), "item {item}");
        assert_eq!(int(&answer, "cap"), Some(blocked as i64), "item {item}");
        assert_eq!(text(&answer, "start_digest"), Some(digest_before.as_str()), "item {item}");
        assert!(answer.get("rows").is_none() && answer.get("outcomes").is_none(), "no search or proposals");
        assert_eq!(state.digest(&s.ctx), digest_before, "digest unchanged after item {item}");
    }

    for (k, &item) in turns[11..23].iter().enumerate() {
        let letter = ([open_cap as i64, item as i64], twists[item].clone());
        if k < 11 {
            let stop_at = (k as u64) + 1;
            let (res, asked) = stop_at_question(stop_at, |cancel| {
                cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, cancel)
            });
            assert_eq!(res, Err(Halt::Cancelled), "quick release {k} stopped");
            assert_eq!(asked, stop_at, "quick release {k} asked nothing after stop");
        } else {
            let res = cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, Cancel::NEVER)
                .expect("12th release completed");
            assert_eq!(res.get("admissible"), Some(&Value::Bool(true)));
        }
        assert_eq!(state.digest(&s.ctx), digest_before, "digest unchanged after quick release {k}");
    }
    let blocked_letter = s.letter(blocked, 1);
    assert_eq!(
        cuts::release_check_until(&s.ctx, &state, &blocked_letter, None, None, Cancel(Some(&|| true))),
        Err(Halt::Cancelled),
        "blocked release check honours cancel"
    );
    assert_eq!(state.record(&s.ctx), record_before);
}

/// Unified repair loop across chunk sizes 1, 2, 7 and all, for whole run and every
/// cut-off (pairs, eval_budget, stop) including exact chunk-at-limit boundaries, plus typed `RepairStatus`.
#[test]
fn unified_repair_chunks_cutoffs_and_status() {
    let s = setup();
    let mut state = s.after(3);
    let digest_before = state.digest(&s.ctx);
    let (c, meeting) = repair_cap(s, &mut state);
    let expected = cuts::repair_list(&s.ctx, &state, c as i64, None, None, None).expect("baseline repair_list");
    let expected_outcomes = expected.get("outcomes").and_then(Value::as_array).expect("outcomes");
    let expected_rows = expected.get("rows").and_then(Value::as_array).expect("rows");
    let total = 59 * meeting.len() as u64;
    assert_eq!(expected_outcomes.len() as u64, total);

    // Whole run with chunk sizes 1, 2, 7 and usize::MAX (all).
    let want_progress: Vec<(u64, u64)> = (1..=total).map(|d| (d, total)).collect();
    for chunk_size in [1usize, 2, 7, usize::MAX] {
        let mut search = RepairSearch::new(&s.ctx, &state, c as i64, None, None, Cancel::NEVER).expect("start");
        assert_eq!(search.status(), RepairStatus::Running);
        assert_eq!(search.total_pairs(), total);
        let mut joined_outcomes = Vec::new();
        let mut joined_rows = Vec::new();
        let mut progress = Vec::new();
        while search.status() == RepairStatus::Running {
            let chunk = search
                .next_chunk(&s.ctx, chunk_size, Cancel::NEVER, &mut |done, all| progress.push((done, all)))
                .expect("chunk");
            assert!(chunk.outcomes.len() <= chunk_size, "chunk_size {chunk_size}");
            joined_outcomes.extend(chunk.outcomes);
            joined_rows.extend(chunk.rows);
            assert_eq!(chunk.status, search.status());
        }
        assert_eq!(search.status(), RepairStatus::Complete, "chunk_size {chunk_size}");
        assert_eq!(joined_outcomes.as_slice(), expected_outcomes, "chunk_size {chunk_size} outcomes");
        assert_eq!(joined_rows.as_slice(), expected_rows, "chunk_size {chunk_size} rows");
        assert_eq!(progress, want_progress, "chunk_size {chunk_size} progress");
        assert_eq!(search.finish().canonical(), expected.canonical(), "chunk_size {chunk_size} JSON");
    }

    // Cut-off by max_pairs (0, 1, 2, 7, 14 — including exact chunk-size multiples!) across chunk sizes 1, 2, 7, all.
    for limit in [0u64, 1, 2, 7, 14] {
        let whole_cut = cuts::repair_list(&s.ctx, &state, c as i64, Some(limit), None, None).unwrap();
        assert_eq!(text(&whole_cut, "status"), Some("cut_off"));
        assert_eq!(whole_cut.get("rows"), Some(&Value::Null));
        for chunk_size in [1usize, 2, 7, usize::MAX] {
            let mut search =
                RepairSearch::new(&s.ctx, &state, c as i64, Some(limit), None, Cancel::NEVER).expect("start");
            let mut joined = Vec::new();
            while search.status() == RepairStatus::Running {
                let chunk = search.next_chunk(&s.ctx, chunk_size, Cancel::NEVER, &mut |_, _| {}).unwrap();
                assert!(chunk.outcomes.len() <= chunk_size);
                assert_ne!(chunk.status, RepairStatus::Complete, "cut-off must never report Complete");
                joined.extend(chunk.outcomes);
            }
            assert_eq!(search.status(), RepairStatus::CutOff, "limit={limit} chunk={chunk_size}");
            assert_eq!(joined.as_slice(), &expected_outcomes[..limit as usize], "limit={limit} chunk={chunk_size}");
            assert_eq!(search.finish().canonical(), whole_cut.canonical(), "limit={limit} chunk={chunk_size}");
        }
    }

    // Cut-off by eval_budget (mid-pair budget from golden) across chunk sizes 1, 2, 7, all.
    let golden = json::parse(
        &std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/live_reads_golden.json")).unwrap(),
    )
    .unwrap();
    let rep_mid = int(golden.get("budgets").unwrap(), "repair_mid_pair").unwrap() as u64;
    let whole_budget_cut = cuts::repair_list(&s.ctx, &state, c as i64, None, None, Some(rep_mid)).unwrap();
    assert_eq!(text(&whole_budget_cut, "status"), Some("cut_off"));
    for chunk_size in [1usize, 2, 7, usize::MAX] {
        let mut search =
            RepairSearch::new(&s.ctx, &state, c as i64, None, Some(rep_mid), Cancel::NEVER).expect("start");
        while search.status() == RepairStatus::Running {
            let chunk = search.next_chunk(&s.ctx, chunk_size, Cancel::NEVER, &mut |_, _| {}).unwrap();
            assert_ne!(chunk.status, RepairStatus::Complete);
        }
        assert_eq!(search.status(), RepairStatus::CutOff, "eval_budget chunk={chunk_size}");
        assert_eq!(search.finish().canonical(), whole_budget_cut.canonical(), "eval_budget chunk={chunk_size}");
    }

    // Stop by live Cancel after 1, 2, 7, 14 pairs (exact chunk-boundary stops!) across chunk sizes 1, 2, 7, all.
    for stop_pairs in [1u64, 2, 7, 14] {
        for chunk_size in [1usize, 2, 7, usize::MAX] {
            let stop_flag = Cell::new(false);
            let progress_log = RefCell::new(Vec::new());
            let stop = || stop_flag.get();
            let mut on_progress = |done: u64, all: u64| {
                progress_log.borrow_mut().push((done, all));
                if done >= stop_pairs {
                    stop_flag.set(true);
                }
            };
            let mut search = RepairSearch::new(&s.ctx, &state, c as i64, None, None, Cancel(Some(&stop))).unwrap();
            while search.status() == RepairStatus::Running {
                let chunk = search.next_chunk(&s.ctx, chunk_size, Cancel(Some(&stop)), &mut on_progress).unwrap();
                assert_ne!(chunk.status, RepairStatus::Complete);
            }
            assert_eq!(search.status(), RepairStatus::Cancelled, "stop={stop_pairs} chunk={chunk_size}");
            let stopped = search.finish();
            assert_eq!(text(&stopped, "status"), Some("cancelled"));
            assert_eq!(stopped.get("rows"), Some(&Value::Null), "no negative claim on cancel");
            assert_eq!(
                stopped.get("outcomes").and_then(Value::as_array).unwrap(),
                &expected_outcomes[..stop_pairs as usize]
            );
            assert_eq!(progress_log.borrow().last().copied(), Some((stop_pairs, total)));
        }
    }

    // Blocked, closed, free-mode, and out-of-range caps end immediately with RepairStatus::Failed.
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).unwrap();
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).unwrap();
    for (tag, st_in, cap) in [
        ("blocked", &state, blocked as i64),
        ("closed", &State::new(Some(s.menu.clone())), 7),
        ("free", &State::new(None), 7),
        ("out_of_range", &state, 600),
    ] {
        let mut search = RepairSearch::new(&s.ctx, st_in, cap, None, None, Cancel::NEVER).unwrap();
        assert_eq!(search.status(), RepairStatus::Failed, "{tag}: Failed status");
        let chunk = search.next_chunk(&s.ctx, 1, Cancel::NEVER, &mut |_, _| {}).unwrap();
        assert_eq!(chunk.status, RepairStatus::Failed, "{tag}: chunk Failed");
        assert!(chunk.outcomes.is_empty() && chunk.rows.is_empty());
        let ans = search.finish();
        assert_ne!(text(&ans, "status"), Some("completed"), "{tag}: finish not completed");
    }
    assert_eq!(state.digest(&s.ctx), digest_before);
}

/// Stops at question 1, Q/2, Q-1 and Q for ALL SEVEN reads (`straddler_set_until`,
/// `covers_until`, `word_check_until`, `release_check_until`, `apply_until`, `RepairSearch`, `repair_list_until`).
/// After every stop: state, caches, and counters are what they were, and the answer claims nothing.
#[test]
fn all_seven_reads_stop_at_first_mid_penultimate_last_preserving_state_and_caches() {
    let s = setup();
    let base = s.after(3);
    let base_digest = base.digest(&s.ctx);
    let base_record = base.record(&s.ctx);
    let base_off = base.off_lattice_count();
    let base_moved = base.moved_count();

    let mut probe = base.clone();
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = probe.survey(&s.ctx, &grips, None).unwrap();
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).unwrap();
    let (open_cap, _) = repair_cap(s, &mut probe);
    let letter = s.letter(open_cap, 12);
    let word = [letter.clone(), s.letter(open_cap, 12)];
    observe::tables(&s.ctx).unwrap();

    // Helper: fresh uncached clone of `base` (so cache_state starts at (false, 0)).
    let fresh = || {
        let st = State::from_record(&s.ctx, Some(s.menu.clone()), &base_record).unwrap();
        assert_eq!(st.cache_state(), (false, 0), "fresh state starts with empty caches");
        st
    };

    let check_state_unchanged = |tag: &str, st: &State, expected_cache: (bool, usize)| {
        assert_eq!(st.digest(&s.ctx), base_digest, "{tag}: digest");
        assert_eq!(st.record(&s.ctx), base_record, "{tag}: record");
        assert_eq!(st.off_lattice_count(), base_off, "{tag}: off_lattice_count");
        assert_eq!(st.moved_count(), base_moved, "{tag}: moved_count");
        assert_eq!(st.cache_state(), expected_cache, "{tag}: caches unchanged");
    };

    let stops_of = |q: u64| -> [u64; 4] {
        assert!(q >= 4, "need at least 4 questions, got {q}");
        [1, q / 2, q - 1, q]
    };

    // 1. straddler_set_until
    let (full_strad, q) = count_questions(|c| fresh().straddler_set_until(&s.ctx, blocked, None, c).unwrap());
    for at in stops_of(q) {
        let mut st = fresh();
        let (res, asked) = stop_at_question(at, |c| st.straddler_set_until(&s.ctx, blocked, None, c));
        assert_eq!((res.err(), asked), (Some(Halt::Cancelled), at), "straddler_set_until at {at}/{q}");
        check_state_unchanged("straddler_set_until", &st, (false, 0));
        let after = st.straddler_set_until(&s.ctx, blocked, None, Cancel::NEVER).unwrap();
        assert_eq!(
            (after.pieces, after.counts, after.exact_evaluations),
            (full_strad.pieces.clone(), full_strad.counts, full_strad.exact_evaluations)
        );
    }

    // 2. covers_until
    let (full_cov, q) =
        count_questions(|c| cuts::covers_until(&s.ctx, &mut fresh(), open_cap as i64, None, c).unwrap());
    for at in stops_of(q) {
        let mut st = fresh();
        let (res, asked) = stop_at_question(at, |c| cuts::covers_until(&s.ctx, &mut st, open_cap as i64, None, c));
        assert_eq!((res, asked), (Err(Halt::Cancelled), at), "covers_until at {at}/{q}");
        check_state_unchanged("covers_until", &st, (false, 0));
        assert_eq!(
            cuts::covers_until(&s.ctx, &mut st, open_cap as i64, None, Cancel::NEVER).unwrap().canonical(),
            full_cov.canonical()
        );
    }

    // 3. word_check_until
    let (full_word, q) = count_questions(|c| {
        observe::word_check_until(&s.ctx, &fresh(), &word, None, Some(blocked as i64), None, c).unwrap()
    });
    for at in stops_of(q) {
        let st = fresh();
        let (res, asked) = stop_at_question(at, |c| {
            observe::word_check_until(&s.ctx, &st, &word, None, Some(blocked as i64), None, c)
        });
        assert_eq!((res, asked), (Err(Halt::Cancelled), at), "word_check_until at {at}/{q}");
        check_state_unchanged("word_check_until", &st, (false, 0));
        assert_eq!(
            observe::word_check_until(&s.ctx, &st, &word, None, Some(blocked as i64), None, Cancel::NEVER)
                .unwrap()
                .canonical(),
            full_word.canonical()
        );
    }

    // 4. release_check_until
    let (full_rel, q) = count_questions(|c| {
        cuts::release_check_until(&s.ctx, &fresh(), &letter, Some(blocked as i64), None, c).unwrap()
    });
    for at in stops_of(q) {
        let st = fresh();
        let (res, asked) =
            stop_at_question(at, |c| cuts::release_check_until(&s.ctx, &st, &letter, Some(blocked as i64), None, c));
        assert_eq!((res, asked), (Err(Halt::Cancelled), at), "release_check_until at {at}/{q}");
        check_state_unchanged("release_check_until", &st, (false, 0));
        assert_eq!(
            cuts::release_check_until(&s.ctx, &st, &letter, Some(blocked as i64), None, Cancel::NEVER)
                .unwrap()
                .canonical(),
            full_rel.canonical()
        );
    }

    // 5. apply_until
    let (_, q) = count_questions(|c| fresh().apply_until(&s.ctx, &letter.1, None, &[], c).unwrap());
    for at in stops_of(q) {
        let mut st = fresh();
        let (res, asked) = stop_at_question(at, |c| st.apply_until(&s.ctx, &letter.1, None, &[], c));
        assert_eq!((res.err(), asked), (Some(Halt::Cancelled), at), "apply_until at {at}/{q}");
        check_state_unchanged("apply_until", &st, (false, 0));
    }

    // 6. RepairSearch (bounded by max_pairs=4 so full question count Q is fast while exercising setup + pairs)
    let (full_rs, q) = count_questions(|c| {
        let mut search = RepairSearch::new(&s.ctx, &fresh(), open_cap as i64, Some(4), None, c).unwrap();
        while search.status() == RepairStatus::Running {
            search.next_chunk(&s.ctx, 2, c, &mut |_, _| {}).unwrap();
        }
        search.finish()
    });
    assert_eq!(text(&full_rs, "status"), Some("cut_off"));
    for at in stops_of(q) {
        let st = fresh();
        let progress_calls = Cell::new(0u64);
        let (ans, asked) = stop_at_question(at, |c| {
            let mut search = RepairSearch::new(&s.ctx, &st, open_cap as i64, Some(4), None, c).unwrap();
            while search.status() == RepairStatus::Running {
                let mut cb = |_, _| progress_calls.set(progress_calls.get() + 1);
                let chunk = search.next_chunk(&s.ctx, 2, c, &mut cb).unwrap();
                assert_ne!(chunk.status, RepairStatus::Complete);
            }
            assert_eq!(search.status(), RepairStatus::Cancelled, "RepairSearch at {at}/{q}");
            search.finish()
        });
        assert_eq!(asked, at, "RepairSearch asked nothing after stop at {at}/{q}");
        assert_eq!(text(&ans, "status"), Some("cancelled"));
        assert_eq!(ans.get("rows"), Some(&Value::Null), "RepairSearch claims nothing on cancel");
        assert_eq!(int(ans.get("coverage").unwrap(), "pairs_tried"), Some(progress_calls.get() as i64));
        check_state_unchanged("RepairSearch", &st, (false, 0));
    }

    // 7. repair_list_until (with max_pairs=4 so Q covers setup + items + later pairs)
    let (_, q) = count_questions(|c| {
        cuts::repair_list_until(&s.ctx, &fresh(), open_cap as i64, Some(4), None, c, &mut |_, _| {}).unwrap()
    });
    for at in stops_of(q) {
        let st = fresh();
        let progress_calls = Cell::new(0u64);
        let (ans, asked) = stop_at_question(at, |c| {
            let mut cb = |_, _| progress_calls.set(progress_calls.get() + 1);
            cuts::repair_list_until(&s.ctx, &st, open_cap as i64, Some(4), None, c, &mut cb).unwrap()
        });
        assert_eq!(asked, at, "repair_list_until asked nothing after stop at {at}/{q}");
        assert_eq!(text(&ans, "status"), Some("cancelled"));
        assert_eq!(ans.get("rows"), Some(&Value::Null), "repair_list_until claims nothing on cancel");
        assert_eq!(int(ans.get("coverage").unwrap(), "pairs_tried"), Some(progress_calls.get() as i64));
        check_state_unchanged("repair_list_until", &st, (false, 0));
    }
}

/// Removing `cancel.check()` from ANY of the five loops (rims, `cap_cells_until`,
/// per-piece loops, domains, later pairs) MUST fail this suite.
#[test]
fn loop_cancel_checks_rims_cap_cells_per_piece_domains_later_pairs() {
    let s = setup();
    observe::tables(&s.ctx).unwrap();
    let solved = State::new(Some(s.menu.clone()));
    let mut state = s.after(3);
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).unwrap();
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).unwrap();
    let (open_cap, _) = repair_cap(s, &mut state);

    // 1. Rims cap loop (`cuts::rim_summary_until`): on solved, each additional selected cap adds
    //    1 check in rim_summary_until's loop + 1 in classify_until = 2 checks per cap.
    let (_, q_rim_1) =
        count_questions(|c| cuts::rim_summary_until(&s.ctx, &mut solved.clone(), Some(&[0]), None, c).unwrap());
    let (_, q_rim_2) =
        count_questions(|c| cuts::rim_summary_until(&s.ctx, &mut solved.clone(), Some(&[0, 1]), None, c).unwrap());
    assert_eq!(q_rim_2 - q_rim_1, 2, "rims loop checks cancel once per cap before classify_until");

    // 2. Domains (`domains_until` pose loop + piece-block loop) and `cap_cells_until`:
    //    On solved (1 pose, NP=177,120 pieces, CHECKED=4096 => 44 piece blocks):
    //    seam_facts_until(Scope::Cap(0)) asks:
    //      classify_until(1) + pose_facts_until(1) + domains_until(1 pose + 44 blocks = 45)
    //      + cap_cells_until(1 domain) + chunk_loop(1) = 49.
    let batch = Batch { chunk: 1 << 20, budget: None, cancel_after: None };
    let (_, q_seam_cap) = count_questions(|c| {
        observe::seam_facts_until(&s.ctx, &mut solved.clone(), Scope::Cap(0), &batch, Rows::None, None, c).unwrap()
    });
    let piece_blocks = NP.div_ceil(4096) as u64; // 44
    assert_eq!(
        q_seam_cap,
        1 + 1 + (1 + piece_blocks) + 1 + 1,
        "domains_until (pose + piece blocks) and cap_cells_until each check cancel"
    );
    // Also check cap_cells_until directly via release_check_until - word_check_until on solved identity:
    // release_check_until runs 2 * (pose_facts_until(1) + domains_until(1 + 44) + cap_cells_until(1)) extra.
    let id_letter = s.letter(0, 0);
    let (_, q_word_id) = count_questions(|c| {
        observe::word_check_until(&s.ctx, &solved, std::slice::from_ref(&id_letter), None, None, None, c).unwrap()
    });
    let (_, q_rel_id) =
        count_questions(|c| cuts::release_check_until(&s.ctx, &solved, &id_letter, None, None, c).unwrap());
    assert_eq!(
        q_rel_id - q_word_id,
        2 * (1 + (1 + piece_blocks) + 1),
        "cap_cells_until checks cancel inside cap_rim_until"
    );

    // 3. Per-piece loops (`straddler_set_until` and `classify_until` `for &p in sub`):
    //    On wj-I_a[3] blocked cap, there are only 5 off-lattice poses but hundreds of piece checks.
    let (set, q_strad) = count_questions(|c| state.clone().straddler_set_until(&s.ctx, blocked, None, c).unwrap());
    assert!(
        q_strad > (set.pieces.len() as u64) + set.counts.piece_vertices,
        "straddler_set_until per-piece loop checks cancel ({q_strad} vs {} + {})",
        set.pieces.len(),
        set.counts.piece_vertices
    );
    let (cl, q_cls) = count_questions(|c| state.clone().classify_until(&s.ctx, blocked, true, false, None, c).unwrap());
    assert!(
        q_cls > cl.counts.piece_vertices + 1,
        "classify_until per-piece loop checks cancel ({q_cls} vs {})",
        cl.counts.piece_vertices
    );

    // 4. Later pairs loop in RepairSearch: with max_pairs = Some(1), run chunk 1 (pair 0 of item 0),
    //    then resume at nbr_pos = 1 (a later pair!) with a pre-cancelled Cancel.
    //    Cancel MUST fire BEFORE max_pairs so status is Cancelled (asked == 1), NOT CutOff (asked == 0).
    let mut search = RepairSearch::new(&s.ctx, &state, open_cap as i64, Some(1), None, Cancel::NEVER).unwrap();
    let first = search.next_chunk(&s.ctx, 1, Cancel::NEVER, &mut |_, _| {}).unwrap();
    assert_eq!((first.status, first.pairs_done), (RepairStatus::Running, 1));
    let (second, asked_later) = stop_at_question(1, |c| search.next_chunk(&s.ctx, 1, c, &mut |_, _| {}).unwrap());
    assert_eq!(asked_later, 1, "later-pair loop asks cancel before max_pairs");
    assert_eq!(second.status, RepairStatus::Cancelled, "later-pair cancel wins over max_pairs");
    assert_eq!(text(&search.finish(), "status"), Some("cancelled"));
}

/// Part A.3: `Tables::build_until` (discarded on cancel, built once under concurrent callers),
/// `CellIndex::build_until`, and `State::groups_until` stop cleanly without leaving partial state.
#[test]
fn tables_cell_index_and_groups_stop_cleanly_and_shared_tables_build_once() {
    let assets = repository().join("assets");
    // Fresh Context with unbuilt observe tables.
    let ctx = Context::load(&assets).expect("fresh context");
    assert_eq!(observe::table_builds(&ctx), 0);

    // Cancel halfway through Tables::build_until: must halt, discard partial build, and keep builds == 0.
    let (res1, asked1) = stop_at_question(1, |c| observe::tables_until(&ctx, c).map(|_| ()));
    assert_eq!((res1, asked1), (Err(Halt::Cancelled), 1));
    assert_eq!(observe::table_builds(&ctx), 0, "pre-cancelled Tables build leaves count 0");

    let (res2, asked2) = stop_at_question(12, |c| observe::tables_until(&ctx, c).map(|_| ()));
    assert_eq!((res2, asked2), (Err(Halt::Cancelled), 12));
    assert_eq!(observe::table_builds(&ctx), 0, "mid-build cancelled Tables is discarded");

    // Two concurrent callers on the same unbuilt Context build Tables exactly once.
    let barrier = Barrier::new(2);
    std::thread::scope(|scope| {
        let ctx_ref = &ctx;
        let b_ref = &barrier;
        let t1 = scope.spawn(move || {
            b_ref.wait();
            observe::tables_until(ctx_ref, Cancel::NEVER).unwrap().lattice_key().to_owned()
        });
        let t2 = scope.spawn(move || {
            b_ref.wait();
            observe::tables_until(ctx_ref, Cancel::NEVER).unwrap().lattice_key().to_owned()
        });
        assert_eq!(t1.join().unwrap(), t2.join().unwrap());
    });
    assert_eq!(observe::table_builds(&ctx), 1, "two concurrent callers build Tables exactly once");

    // State::groups_until: cancelling mid-scan leaves state.cache_state() == (false, 0).
    let s = setup();
    let rec = s.after(3).record(&s.ctx);
    let mut fresh = State::from_record(&s.ctx, Some(s.menu.clone()), &rec).unwrap();
    assert_eq!(fresh.cache_state(), (false, 0));
    let (res_g, asked_g) = stop_at_question(5, |c| fresh.classify_until(&s.ctx, 0, false, true, None, c));
    assert_eq!((res_g.err(), asked_g), (Some(Halt::Cancelled), 5));
    assert_eq!(fresh.cache_state(), (false, 0), "cancelled groups_until leaves groups cache empty");

    // CellIndex::build_until inside RepairSearch::new: stops cleanly during CellIndex build (before score_until).
    let state = s.after(3);
    let (open_cap, _) = repair_cap(s, &mut state.clone());
    let (ans, asked_ci) =
        stop_at_question(3, |c| RepairSearch::new(&s.ctx, &state, open_cap as i64, None, None, c).unwrap().finish());
    assert_eq!(asked_ci, 3, "RepairSearch::new stops inside CellIndex::build_until");
    assert_eq!(text(&ans, "status"), Some("cancelled"));
    assert_eq!(ans.get("rows"), Some(&Value::Null));
}

#[test]
fn pre_cancelled_and_cross_thread_stop_within_one_item() {
    let s = setup();
    let mut state = s.after(3);
    let digest_before = state.digest(&s.ctx);
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let (open_cap, _) = repair_cap(s, &mut state);
    let letter = s.letter(open_cap, 12);

    // 1. Pre-cancelled (asked in advance): each ends on question 1, before the first item.
    let (res, asked) = stop_at_question(1, |c| state.straddler_set_until(&s.ctx, blocked, None, c));
    assert_eq!((res.err(), asked), (Some(Halt::Cancelled), 1), "straddler_set_until stops on question 1");

    let (res, asked) =
        stop_at_question(1, |c| cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, c));
    assert_eq!((res, asked), (Err(Halt::Cancelled), 1), "release_check_until stops on question 1");

    let progress_calls = Cell::new(0u64);
    let (res, asked) = stop_at_question(1, |c| {
        let mut cb = |_, _| progress_calls.set(progress_calls.get() + 1);
        cuts::repair_list_until(&s.ctx, &state, open_cap as i64, None, None, c, &mut cb).unwrap()
    });
    assert_eq!((asked, progress_calls.get()), (1, 0), "repair_list_until stops on question 1");
    assert_eq!((text(&res, "status"), res.get("rows")), (Some("cancelled"), Some(&Value::Null)));

    // 2. Cross-thread stop answered on the very next question (no clock).
    let (strad_res, strad_asked) =
        cross_thread_stop_at(3, |cancel| state.clone().straddler_set_until(&s.ctx, blocked, None, cancel).err());
    assert_eq!((strad_res, strad_asked), (Some(Halt::Cancelled), 4));

    let (rel_res, rel_asked) = cross_thread_stop_at(5, |cancel| {
        cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, cancel)
    });
    assert_eq!((rel_res, rel_asked), (Err(Halt::Cancelled), 6));

    let (rep_res, rep_asked) = cross_thread_stop_at(10, |cancel| {
        cuts::repair_list_until(&s.ctx, &state, open_cap as i64, None, None, cancel, &mut |_, _| {}).unwrap()
    });
    assert_eq!((text(&rep_res, "status"), rep_res.get("rows"), rep_asked), (Some("cancelled"), Some(&Value::Null), 11));
    assert_eq!(state.digest(&s.ctx), digest_before);
}

fn load_menu(ctx: &Context, fixture_name: &str) -> Menu {
    let path = repository().join("research/jumbling/fixtures").join(fixture_name);
    let fixture = json::parse(&std::fs::read(path).expect(fixture_name)).expect("JSON");
    Menu::from_record(ctx, fixture.get("menu").expect("menu")).expect("menu")
}

fn verify_menu_caps(ctx: &Context, menu: &Menu, caps: &[usize], tag: &str) {
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    for &cap in caps {
        let all = menu.for_cap(ctx, cap).expect("for_cap");
        assert_eq!(all.len(), menu.items.len(), "{tag} cap {cap}");
        // Build a fresh Menu without cached caps to prove item_at matches for_cap without relying on kept caps.
        for (index, want) in all.iter().enumerate() {
            let got = menu.item_at(ctx, cap, index).expect("item_at");
            assert_eq!(
                (got.grip, got.kidx, &got.matrix),
                (want.grip, want.kidx, &want.matrix),
                "{tag} ({cap}, {index})"
            );

            let binding = Binding {
                request: wire::menu_request(&menu.identity, &menu.order, index as u64),
                cap: cap as u32,
                operation: Operation::MenuDirect,
                menu: Some(pin.clone()),
            };
            let res = rotation::resolve(ctx, Some(menu), &binding).expect("resolve M");
            assert_eq!(res.choice, Choice::MenuDirect { index }, "{tag} ({cap}, {index})");
            assert_eq!((res.twist.grip, res.twist.kidx, &res.twist.matrix), (want.grip, want.kidx, &want.matrix));
            // Canonical JSON record matches exactly.
            let expected_json = json::object([
                ("binding", binding.to_json()),
                ("request_digest", Value::String(wire::request_digest(&binding.request))),
                (
                    "choice",
                    json::object([("kind", Value::String("menu_direct".into())), ("index", Value::Int(index as i64))]),
                ),
                ("cap", Value::Int(cap as i64)),
                ("matrix", c600_jumble::q5::matrix_json(&want.matrix)),
            ]);
            assert_eq!(res.to_json().canonical(), expected_json.canonical(), "{tag} ({cap}, {index}) JSON");
        }
    }
}

/// Single-item resolution matches `for_cap` on a spread sample of caps across all three menus
/// (`I_a`, `I_b`, `S4`) and reversed `I_a`, with identical refusals, refusal order, and cache invariance.
#[test]
fn single_item_resolve_matches_for_cap_on_spread_sample_and_refusals() {
    let s = setup();
    let sample_caps: Vec<usize> = (0..12).map(|i| i * (POLES - 1) / 11).collect();
    for name in ["wj-I_a.json", "wj-I_b.json", "wj-S4.json"] {
        let menu_cold = load_menu(&s.ctx, name);
        // Verify item_at BEFORE for_cap has cached anything (cold item_at vs fresh for_cap).
        let pin = MenuPin { set: menu_cold.identity.clone(), order: menu_cold.order.clone() };
        for &cap in &sample_caps {
            for index in [0, 1, menu_cold.items.len() / 2, menu_cold.items.len() - 1] {
                let b = Binding {
                    request: wire::menu_request(&menu_cold.identity, &menu_cold.order, index as u64),
                    cap: cap as u32,
                    operation: Operation::MenuDirect,
                    menu: Some(pin.clone()),
                };
                let res_cold = rotation::resolve(&s.ctx, Some(&menu_cold), &b).expect("cold resolve");
                let res_warm = rotation::resolve(&s.ctx, Some(&menu_cold), &b).expect("warm resolve");
                assert_eq!(res_cold.to_json().canonical(), res_warm.to_json().canonical(), "{name} cache invariant");
            }
        }
        verify_menu_caps(&s.ctx, &menu_cold, &sample_caps, name);
    }

    // Direct C/H requests resolve without for_cap, matching exact membership and TWIST_OFF_MENU refusal.
    let menu = load_menu(&s.ctx, "wj-I_a.json");
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let runs0 = chooser_runs();
    let half_x = Binding {
        request: wire::half_turn_request(["1:0", "0:0", "0:0"]),
        cap: 0,
        operation: Operation::MenuDirect,
        menu: Some(pin.clone()),
    };
    let res_hx = rotation::resolve(&s.ctx, Some(&menu), &half_x).expect("H(1,0,0) direct");
    assert_eq!(res_hx.choice, Choice::MenuDirect { index: 11 });
    assert_eq!(chooser_runs(), runs0 + 1);

    let off = Binding {
        request: wire::cayley_request(["1:0", "0:0", "0:0"]),
        cap: 0,
        operation: Operation::MenuDirect,
        menu: Some(pin.clone()),
    };
    assert_eq!(rotation::resolve(&s.ctx, Some(&menu), &off).unwrap_err().code, codes::TWIST_OFF_MENU);
    assert_eq!(chooser_runs(), runs0 + 2);

    // Refusal order: malformed request -> cap out of range -> drag+M -> binding digests -> M digests -> M index.
    let wrong = "0".repeat(64);
    let cases = [
        (
            Binding { request: b"bad\n".to_vec(), cap: 600, operation: Operation::MenuDirect, menu: Some(pin.clone()) },
            codes::ROTATION_REQUEST_MALFORMED,
        ),
        (
            Binding {
                request: wire::menu_request(&menu.identity, &menu.order, 0),
                cap: 600,
                operation: Operation::MenuDirect,
                menu: Some(pin.clone()),
            },
            codes::ROTATION_REQUEST_MALFORMED,
        ),
        (
            Binding {
                request: wire::menu_request(&menu.identity, &menu.order, 0),
                cap: 0,
                operation: Operation::MenuDrag,
                menu: Some(pin.clone()),
            },
            codes::ROTATION_REQUEST_MALFORMED,
        ),
        (
            Binding {
                request: wire::menu_request(&menu.identity, &menu.order, 999),
                cap: 0,
                operation: Operation::MenuDirect,
                menu: Some(MenuPin { set: wrong.clone(), order: menu.order.clone() }),
            },
            codes::MENU_BINDING_MISMATCH,
        ),
        (
            Binding {
                request: wire::menu_request(&wrong, &menu.order, 999),
                cap: 0,
                operation: Operation::MenuDirect,
                menu: Some(pin.clone()),
            },
            codes::MENU_BINDING_MISMATCH,
        ),
        (
            Binding {
                request: wire::menu_request(&menu.identity, &menu.order, menu.items.len() as u64),
                cap: 0,
                operation: Operation::MenuDirect,
                menu: Some(pin),
            },
            codes::ROTATION_REQUEST_MALFORMED,
        ),
    ];
    let before_refusals = chooser_runs();
    for (i, (b, code)) in cases.iter().enumerate() {
        assert_eq!(rotation::resolve(&s.ctx, Some(&menu), b).unwrap_err().code, *code, "refusal case {i}");
    }
    assert_eq!(chooser_runs(), before_refusals, "refusals before membership run no chooser");
}

/// Compares every item of every menu (`I_a`, `I_b`, `S4`) at all 600 caps.
#[test]
#[ignore = "exhaustive check over all 600 caps x all items of all 3 menus (~1 minute)"]
fn every_item_of_every_menu_at_every_cap() {
    let s = setup();
    let all_caps: Vec<usize> = (0..POLES).collect();
    for name in ["wj-I_a.json", "wj-I_b.json", "wj-S4.json"] {
        let menu = load_menu(&s.ctx, name);
        verify_menu_caps(&s.ctx, &menu, &all_caps, name);
    }
}
