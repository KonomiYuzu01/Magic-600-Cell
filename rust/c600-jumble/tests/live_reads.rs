//! Live kernel reads for K2 P7-04 and P7-06: the complete cancellable straddler set, the distinct off-lattice piece
//! set, the cancellable non-mutating release check, and the resumable/cancellable chunked repair search with progress.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

use c600_jumble::eval::{pullback, Class, Evaluator};
use c600_jumble::model::{NP, POLES};
use c600_jumble::observe::cuts::{self, RepairSearch};
use c600_jumble::observe::{self};
use c600_jumble::q5::identity4;
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};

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
        let twists = self.menu.for_cap(&self.ctx, grip).expect("the menu's twists");
        ([grip as i64, item as i64], twists[item].clone())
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
        let entry = states
            .iter()
            .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
            .expect("the named start");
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

/// Independent exact straddler count over every piece 0..177,120 using per-piece exact vertices directly,
/// without anchor supersets or lattice shortcuts.
fn independent_straddlers(ctx: &Context, state: &State, cap: usize) -> Vec<u32> {
    let pole = &ctx.model.poles[cap];
    let evaluators: Vec<Evaluator> = (0..state.poses().len())
        .map(|pid| Evaluator::new(&pullback(state.pose_matrix(ctx, pid as u32), pole)))
        .collect();
    let mut found = Vec::new();
    for p in 0..NP {
        let pid = state.pose_ids()[p] as usize;
        let vform = ctx.regions.vform(p, &ctx.kplus, &ctx.model);
        if matches!(evaluators[pid].classify(&vform, None), Class::Straddle { .. }) {
            found.push(p as u32);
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

/// Runs `read` with a stop that asks another thread to raise the stop flag at question `trigger_at`, returning
/// `(answer, questions_asked)`. Deterministic without any clock or sleep.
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

#[test]
fn point_1_existing_functions_match_until_variants_byte_for_byte() {
    let s = setup();
    let mut state = s.after(3);
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let (c, _) = repair_cap(s, &mut state);

    let old_set = state.straddler_set(&s.ctx, blocked, None).expect("straddler_set");
    let new_set = state.straddler_set_until(&s.ctx, blocked, None, Cancel::NEVER).expect("straddler_set_until");
    assert_eq!(old_set.pieces, new_set.pieces);
    assert_eq!(old_set.certificates, new_set.certificates);
    assert_eq!(old_set.status(), new_set.status());

    let letter = s.letter(c, 12);
    let old_rel = cuts::release_check(&s.ctx, &state, &letter, Some(blocked as i64), None).expect("release_check");
    let new_rel = cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, Cancel::NEVER)
        .expect("release_check_until");
    assert_eq!(old_rel.canonical(), new_rel.canonical());

    let old_cov = cuts::covers(&s.ctx, &mut state, c as i64, None).expect("covers");
    let new_cov = cuts::covers_until(&s.ctx, &mut state, c as i64, None, Cancel::NEVER).expect("covers_until");
    assert_eq!(old_cov.canonical(), new_cov.canonical());

    let old_rep = cuts::repair_list(&s.ctx, &state, c as i64, None, None, None).expect("repair_list");
    let new_rep = cuts::repair_list_until(&s.ctx, &state, c as i64, None, None, Cancel::NEVER, &mut |_, _| {})
        .expect("repair_list_until");
    assert_eq!(old_rep.canonical(), new_rep.canonical());
}

#[test]
fn point_2_straddlers_complete_ascending_exact_across_five_depths_including_height_8() {
    let s = setup();
    let deep = ej8().clone();
    let deep_heights = observe::heights(&s.ctx, &deep).expect("heights of EJ8");
    assert_eq!(int(&deep_heights, "max_left_height"), Some(8), "EJ8 has height 8");

    let states: [(&str, State); 5] = [
        ("depth-0-solved", State::new(Some(s.menu.clone()))),
        ("depth-1", s.after(1)),
        ("depth-3", s.after(3)),
        ("depth-8", s.after(8)),
        ("depth-1227-height-8", deep),
    ];
    let grips: Vec<usize> = (0..POLES).collect();

    for (label, mut state) in states {
        let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
        let open = statuses.iter().position(|&st| st == Status::Admissible).expect("admissible cap");
        let open_set = state.straddler_set_until(&s.ctx, open, None, Cancel::NEVER).expect("open straddlers");
        assert!(open_set.is_complete(), "{label}: open cap is complete");
        assert_eq!(open_set.status(), "admissible", "{label}: open cap says admissible");
        assert!(open_set.pieces.is_empty() && open_set.certificates.is_empty(), "{label}: open cap is empty");
        assert_eq!(independent_straddlers(&s.ctx, &state, open), Vec::<u32>::new(), "{label}: open independent");

        if let Some(blocked) = statuses.iter().position(|&st| st == Status::Blocked) {
            let set = state.straddler_set_until(&s.ctx, blocked, None, Cancel::NEVER).expect("blocked straddlers");
            assert!(set.is_complete(), "{label}: blocked cap is complete");
            assert_eq!(set.status(), "blocked", "{label}: blocked cap says blocked");
            assert!(!set.pieces.is_empty(), "{label}: blocked cap has straddlers");
            assert!(set.pieces.windows(2).all(|w| w[0] < w[1]), "{label}: strictly ascending without duplicates");
            let cert_pieces: Vec<u32> = set.certificates.iter().map(|c| c.piece).collect();
            assert_eq!(cert_pieces, set.pieces, "{label}: one certificate per piece in order");
            for cert in &set.certificates {
                assert_eq!(cert.grip, blocked, "{label}: cert grip");
                assert!(cert.h_below.sign() < 0 && cert.h_above.sign() > 0, "{label}: cert signs");
                assert!(
                    state.check_certificate(&s.ctx, blocked, cert.piece as usize, &cert.point_below, &cert.point_above),
                    "{label}: cert exact point check for piece {}",
                    cert.piece
                );
            }
            let expected = independent_straddlers(&s.ctx, &state, blocked);
            assert_eq!(set.pieces, expected, "{label}: matches independent count over all 177,120 pieces");

            // Caller can tell complete from budget-uncertain and from stopped.
            let budget_stopped = state.straddler_set_until(&s.ctx, blocked, Some(0), Cancel::NEVER).expect("budget 0");
            assert!(!budget_stopped.is_complete() && budget_stopped.status() == "uncertain", "{label}: uncertain");
            let cancelled = state.straddler_set_until(&s.ctx, blocked, None, Cancel(Some(&|| true)));
            assert_eq!(cancelled.err(), Some(Halt::Cancelled), "{label}: cancelled");
        } else {
            assert_eq!(label, "depth-0-solved", "only solved has no blocked caps");
        }
    }
}

#[test]
fn point_3_off_lattice_pieces_distinct_from_straddlers() {
    let s = setup();
    let solved = State::new(Some(s.menu.clone()));
    assert!(solved.off_lattice_pieces().is_empty());

    let mut state = s.after(3);
    let off = state.off_lattice_pieces();
    assert_eq!(off.len(), state.off_lattice_count());
    assert!(!off.is_empty());
    assert!(off.windows(2).all(|w| w[0] < w[1]), "off_lattice_pieces is strictly ascending");
    let off_set: BTreeSet<u32> = off.iter().copied().collect();
    for p in 0..NP {
        assert_eq!(off_set.contains(&(p as u32)), !state.is_lattice_piece(p), "piece {p}");
    }

    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let open = statuses.iter().position(|&st| st == Status::Admissible).expect("open cap");
    let open_strad = state.straddler_set_until(&s.ctx, open, None, Cancel::NEVER).expect("open");
    assert!(open_strad.pieces.is_empty() && !off.is_empty(), "off_lattice non-empty while open straddlers empty");

    // On a blocked cap, straddlers are a strict non-empty subset of off_lattice (lattice pieces lie in chambers
    // and never straddle any cut), and two blocked caps differ in both set-difference directions.
    let blocked_caps: Vec<usize> =
        statuses.iter().enumerate().filter_map(|(c, &st)| (st == Status::Blocked).then_some(c)).collect();
    let s1: BTreeSet<u32> = state
        .straddler_set_until(&s.ctx, blocked_caps[0], None, Cancel::NEVER)
        .expect("b1")
        .pieces
        .into_iter()
        .collect();
    assert!(!s1.is_empty() && s1.is_subset(&off_set) && s1.len() < off_set.len(), "strict subset of off_lattice");

    let mut found_both_dirs = false;
    for &b2 in blocked_caps.iter().skip(1) {
        let s2: BTreeSet<u32> = state
            .straddler_set_until(&s.ctx, b2, None, Cancel::NEVER)
            .expect("b2")
            .pieces
            .into_iter()
            .collect();
        if s1.difference(&s2).next().is_some() && s2.difference(&s1).next().is_some() {
            found_both_dirs = true;
            break;
        }
    }
    assert!(found_both_dirs, "two blocked caps differ in both directions");
}

#[test]
fn point_4_release_check_all_59_turns_and_twelve_quick_releases_preserve_state() {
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

    // Twelve quick releases (one seat's 12 turns): the first 11 are superseded at increasing question points,
    // the 12th completes; state digest is identical before and after every stop and completion.
    for (k, &item) in turns[11..23].iter().enumerate() {
        let letter = ([open_cap as i64, item as i64], twists[item].clone());
        if k < 11 {
            let asked = Cell::new(0u64);
            let stop_at = (k as u64) + 1;
            let stop = || {
                asked.set(asked.get() + 1);
                asked.get() >= stop_at
            };
            let res = cuts::release_check_until(
                &s.ctx,
                &state,
                &letter,
                Some(blocked as i64),
                None,
                Cancel(Some(&stop)),
            );
            assert_eq!(res, Err(Halt::Cancelled), "quick release {k} stopped");
            assert_eq!(asked.get(), stop_at, "quick release {k} asked nothing after stop");
        } else {
            let res = cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, Cancel::NEVER)
                .expect("12th release completed");
            assert_eq!(res.get("admissible"), Some(&Value::Bool(true)));
        }
        assert_eq!(state.digest(&s.ctx), digest_before, "digest unchanged after quick release {k}");
    }
    // A blocked cap's release check (which skips cap_rim) must also honour cancel inside word_check.
    let blocked_letter = s.letter(blocked, 1);
    assert_eq!(
        cuts::release_check_until(&s.ctx, &state, &blocked_letter, None, None, Cancel(Some(&|| true))),
        Err(Halt::Cancelled),
        "blocked release check honours cancel"
    );
    assert_eq!(state.record(&s.ctx), record_before);
}

#[test]
fn point_5_repair_search_live_stop_progress_and_chunks_1_and_8() {
    let s = setup();
    let mut state = s.after(3);
    let digest_before = state.digest(&s.ctx);
    let (c, meeting) = repair_cap(s, &mut state);
    let expected = cuts::repair_list(&s.ctx, &state, c as i64, None, None, None).expect("baseline repair_list");
    let expected_outcomes = expected.get("outcomes").and_then(Value::as_array).expect("outcomes");
    let expected_rows = expected.get("rows").and_then(Value::as_array).expect("rows");
    let total = 59 * meeting.len() as u64;
    assert_eq!(expected_outcomes.len() as u64, total);

    // Whole run with progress callback matches repair_list byte-for-byte.
    let mut seen_progress = Vec::new();
    let whole = cuts::repair_list_until(&s.ctx, &state, c as i64, None, None, Cancel::NEVER, &mut |done, all| {
        seen_progress.push((done, all));
    })
    .expect("repair_list_until");
    assert_eq!(whole.canonical(), expected.canonical());
    let want_progress: Vec<(u64, u64)> = (1..=total).map(|d| (d, total)).collect();
    assert_eq!(seen_progress, want_progress);

    // Chunks of 1 and chunks of 8 combine to the exact same outcomes, rows, order and totals.
    for chunk_size in [1usize, 8usize] {
        let mut search = RepairSearch::new(&s.ctx, &state, c as i64, None, None, Cancel::NEVER).expect("start");
        assert_eq!(search.total_pairs(), total);
        let mut joined_outcomes = Vec::new();
        let mut joined_rows = Vec::new();
        let mut chunk_progress = Vec::new();
        while !search.is_finished() {
            let chunk = search
                .next_chunk(&s.ctx, chunk_size, Cancel::NEVER, &mut |done, all| chunk_progress.push((done, all)))
                .expect("chunk");
            assert!(chunk.outcomes.len() <= chunk_size, "chunk_size {chunk_size}");
            joined_outcomes.extend(chunk.outcomes);
            joined_rows.extend(chunk.rows);
        }
        assert_eq!(joined_outcomes.as_slice(), expected_outcomes, "chunk {chunk_size} outcomes");
        assert_eq!(joined_rows.as_slice(), expected_rows, "chunk {chunk_size} rows");
        assert_eq!(chunk_progress, want_progress, "chunk {chunk_size} progress");
        let finished = search.finish();
        assert_eq!(finished.canonical(), expected.canonical(), "chunk {chunk_size} final JSON");
    }

    // Stopped after item 0 (between items), mid-item (before pair k+1), and inside exact classification:
    // answers "cancelled" with exact coverage and rows: null (no negative claim).
    let k = meeting.len() as u64;
    for stop_pairs in [k, k + 1] {
        let stop_flag = Cell::new(false);
        let progress_log = RefCell::new(Vec::new());
        let stop = || stop_flag.get();
        let mut on_progress = |done: u64, all: u64| {
            progress_log.borrow_mut().push((done, all));
            if done >= stop_pairs {
                stop_flag.set(true);
            }
        };
        let stopped = cuts::repair_list_until(
            &s.ctx,
            &state,
            c as i64,
            None,
            None,
            Cancel(Some(&stop)),
            &mut on_progress,
        )
        .expect("cancelled repair_list_until");
        assert_eq!(text(&stopped, "status"), Some("cancelled"), "stop at {stop_pairs}");
        assert_eq!(stopped.get("rows"), Some(&Value::Null), "no negative claim on cancel");
        let got_outcomes = stopped.get("outcomes").and_then(Value::as_array).expect("outcomes");
        assert_eq!(got_outcomes, &expected_outcomes[..stop_pairs as usize], "coverage matches prefix");
        let cov = stopped.get("coverage").expect("coverage");
        assert_eq!(int(cov, "pairs_tried"), Some(stop_pairs as i64));
        assert_eq!(progress_log.borrow().last().copied(), Some((stop_pairs, total)));
    }

    // Stop inside exact classification: count questions for 1 pair, then stop strictly inside pair 2's classification.
    let asked_for_1 = {
        let asked = Cell::new(0u64);
        let done_one = Cell::new(false);
        let stop = || {
            asked.set(asked.get() + 1);
            done_one.get()
        };
        let mut on_progress = |done: u64, _| {
            if done >= 1 {
                done_one.set(true);
            }
        };
        let _ = cuts::repair_list_until(&s.ctx, &state, c as i64, None, None, Cancel(Some(&stop)), &mut on_progress)
            .unwrap();
        asked.get()
    };
    let asked_for_2 = {
        let asked = Cell::new(0u64);
        let done_two = Cell::new(false);
        let stop = || {
            asked.set(asked.get() + 1);
            done_two.get()
        };
        let mut on_progress = |done: u64, _| {
            if done >= 2 {
                done_two.set(true);
            }
        };
        let _ = cuts::repair_list_until(&s.ctx, &state, c as i64, None, None, Cancel(Some(&stop)), &mut on_progress)
            .unwrap();
        asked.get()
    };
    assert!(asked_for_2 > asked_for_1 + 2, "pair 2 asks cancel inside classification ({asked_for_1} -> {asked_for_2})");
    let mid_question = asked_for_1 + 2;
    let asked = Cell::new(0u64);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() >= mid_question
    };
    let mid = cuts::repair_list_until(&s.ctx, &state, c as i64, None, None, Cancel(Some(&stop)), &mut |_, _| {})
        .expect("mid-classification stop");
    assert_eq!(asked.get(), mid_question, "stopped immediately inside classification");
    assert_eq!(text(&mid, "status"), Some("cancelled"));
    assert_eq!(mid.get("rows"), Some(&Value::Null));
    assert_eq!(int(mid.get("coverage").unwrap(), "pairs_tried"), Some(1));
    assert_eq!(state.digest(&s.ctx), digest_before);
}

#[test]
fn point_6_pre_cancelled_and_cross_thread_stop_within_one_item() {
    let s = setup();
    let mut state = s.after(3);
    let digest_before = state.digest(&s.ctx);
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("survey");
    let blocked = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let (open_cap, _) = repair_cap(s, &mut state);
    let letter = s.letter(open_cap, 12);

    // 1. Pre-cancelled (asked in advance): each of the three ends on question 1, before the first item.
    {
        let asked = Cell::new(0u64);
        let stop = || {
            asked.set(asked.get() + 1);
            true
        };
        assert_eq!(state.straddler_set_until(&s.ctx, blocked, None, Cancel(Some(&stop))).err(), Some(Halt::Cancelled));
        assert_eq!(asked.get(), 1, "straddler_set_until stops on question 1");
    }
    {
        let asked = Cell::new(0u64);
        let stop = || {
            asked.set(asked.get() + 1);
            true
        };
        assert_eq!(
            cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, Cancel(Some(&stop))),
            Err(Halt::Cancelled)
        );
        assert_eq!(asked.get(), 1, "release_check_until stops on question 1");
    }
    {
        let asked = Cell::new(0u64);
        let progress_calls = Cell::new(0u64);
        let stop = || {
            asked.set(asked.get() + 1);
            true
        };
        let mut on_progress = |_, _| progress_calls.set(progress_calls.get() + 1);
        let res = cuts::repair_list_until(
            &s.ctx,
            &state,
            open_cap as i64,
            None,
            None,
            Cancel(Some(&stop)),
            &mut on_progress,
        )
        .expect("pre-cancelled repair");
        assert_eq!(asked.get(), 1, "repair_list_until stops on question 1");
        assert_eq!(progress_calls.get(), 0, "no pair completed before pre-cancelled stop");
        assert_eq!(text(&res, "status"), Some("cancelled"));
        assert_eq!(res.get("rows"), Some(&Value::Null));
        assert_eq!(int(res.get("coverage").unwrap(), "pairs_tried"), Some(0));
    }

    // 2. Cross-thread stop answered within one item (measured by question counter, not clock).
    let (strad_res, strad_asked) = cross_thread_stop_at(3, |cancel| {
        let mut copy = state.clone();
        copy.straddler_set_until(&s.ctx, blocked, None, cancel).err()
    });
    assert_eq!(strad_res, Some(Halt::Cancelled));
    assert_eq!(strad_asked, 4, "straddler_set_until answered cross-thread stop on the next question");

    let (rel_res, rel_asked) = cross_thread_stop_at(5, |cancel| {
        cuts::release_check_until(&s.ctx, &state, &letter, Some(blocked as i64), None, cancel)
    });
    assert_eq!(rel_res, Err(Halt::Cancelled));
    assert_eq!(rel_asked, 6, "release_check_until answered cross-thread stop on the next question");

    let (rep_res, rep_asked) = cross_thread_stop_at(10, |cancel| {
        cuts::repair_list_until(&s.ctx, &state, open_cap as i64, None, None, cancel, &mut |_, _| {})
            .expect("cross-thread repair")
    });
    assert_eq!(text(&rep_res, "status"), Some("cancelled"));
    assert_eq!(rep_res.get("rows"), Some(&Value::Null));
    assert_eq!(rep_asked, 11, "repair_list_until answered cross-thread stop on the next question");
    assert_eq!(state.digest(&s.ctx), digest_before);
}
