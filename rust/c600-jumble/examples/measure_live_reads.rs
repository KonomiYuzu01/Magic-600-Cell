//! Release-build timing of the live kernel reads (K2 P7-04 and P7-06) on the crate's test state
//! (`wj-I_a.json`, 3 records) and on the visible height-8 start (`EJ8`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use c600_jumble::model::POLES;
use c600_jumble::observe::{self, cuts};
use c600_jumble::state::{Cancel, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn load_setup() -> (Context, Arc<Menu>, Vec<Value>) {
    let ctx = Context::load(&repository().join("assets")).expect("the jumbling model loads");
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
    let fixture = json::parse(&fixture).expect("JSON");
    let menu = Arc::new(Menu::from_record(&ctx, fixture.get("menu").expect("menu")).expect("I_a menu"));
    let records =
        fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records").to_vec();
    (ctx, menu, records)
}

fn after_records(ctx: &Context, menu: &Arc<Menu>, records: &[Value], n: usize) -> State {
    let mut state = State::new(Some(menu.clone()));
    for record in &records[..n] {
        let twist = Twist::from_record(ctx, record).expect("record twist");
        let outcome = state.apply(ctx, &twist, None, &[]).expect("apply");
        assert_eq!(outcome.status, Status::Admissible);
    }
    state
}

fn load_ej8(ctx: &Context, menu: &Arc<Menu>) -> State {
    let ej = json::parse(&std::fs::read(repository().join("renderer/shell/k2_reference/ej_words.json")).expect("ej"))
        .expect("JSON");
    let entry = ej
        .get("states")
        .and_then(Value::as_array)
        .expect("states")
        .iter()
        .find(|s| s.get("name").and_then(Value::as_str) == Some("EJ8"))
        .expect("EJ8");
    let mut state = State::new(Some(menu.clone()));
    for pair in entry.get("word").and_then(Value::as_array).expect("word") {
        let pair = pair.as_array().expect("pair");
        let (g, x) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
        let twists = menu.for_cap(ctx, g).expect("twists");
        let outcome = state.apply(ctx, &twists[x], None, &[]).expect("apply");
        assert_eq!(outcome.status, Status::Admissible);
    }
    assert_eq!(state.digest(ctx), entry.get("state_digest").and_then(Value::as_str).unwrap());
    state
}

/// A time in whole microseconds, written in milliseconds: this crate has no floating-point type (CT-KN2-05).
struct Micros(u128);

impl std::fmt::Display for Micros {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}.{:03}", self.0 / 1000, self.0 % 1000)
    }
}

fn summarize(mut samples: Vec<u128>) -> (Micros, Micros) {
    samples.sort_unstable();
    let n = samples.len();
    let median = if n % 2 == 1 { samples[n / 2] } else { (samples[n / 2 - 1] + samples[n / 2]) / 2 };
    (Micros(median), Micros(samples[n - 1]))
}

fn time_runs(runs: usize, mut work: impl FnMut()) -> (Micros, Micros) {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        work();
        samples.push(t0.elapsed().as_micros());
    }
    summarize(samples)
}

/// Measures wall-clock milliseconds from another thread setting the stop flag to the read returning.
fn measure_stop_to_end(runs: usize, run: impl Fn(Cancel) + Sync) -> (Micros, Micros) {
    let mut samples = Vec::with_capacity(runs);
    for i in 0..runs {
        let trigger_at = 3 + (i as u64);
        let asked = AtomicU64::new(0);
        let flag = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        let elapsed = std::thread::scope(|scope| {
            let asked_ref = &asked;
            let flag_ref = &flag;
            let run_ref = &run;
            let worker = scope.spawn(move || {
                let stop = || {
                    let n = asked_ref.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == trigger_at {
                        let _ = tx.try_send(());
                    }
                    flag_ref.load(Ordering::Acquire)
                };
                run_ref(Cancel(Some(&stop)));
                Instant::now()
            });
            let set = if rx.recv().is_ok() {
                let t = Instant::now();
                flag.store(true, Ordering::Release);
                t
            } else {
                let t = Instant::now();
                flag.store(true, Ordering::Release);
                t
            };
            let ended = worker.join().expect("worker joined");
            ended.saturating_duration_since(set).as_micros()
        });
        samples.push(elapsed);
    }
    summarize(samples)
}

fn measure_state(label: &str, ctx: &Context, menu: &Arc<Menu>, state: &State) {
    let heights = observe::heights(ctx, state).expect("heights");
    let max_h = heights.get("max_left_height").and_then(Value::as_i64).unwrap_or(0);
    let mut work = state.clone();
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = work.survey(ctx, &grips, None).expect("survey");

    // Largest straddler set across all blocked caps.
    let mut max_cap = None;
    let mut max_u = 0usize;
    for (c, &st) in statuses.iter().enumerate() {
        if st == Status::Blocked {
            let set = work.straddler_set(ctx, c, None).expect("straddler_set");
            if max_cap.is_none() || set.pieces.len() > max_u {
                max_cap = Some(c);
                max_u = set.pieces.len();
            }
        }
    }
    let max_cap = max_cap.expect("at least one blocked cap");

    // Find a misaligned admissible cap with at least one admissible misaligned meeting cap (or any misaligned open cap).
    let summary = cuts::rim_summary(ctx, &mut work, None, None).expect("rim_summary");
    let rows = summary.get("rows").and_then(Value::as_array).expect("rows");
    let is_open_misaligned = |c: usize| rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|n| n > 0);
    let mut chosen_open = None;
    let mut chosen_meeting = 0usize;
    for c in (0..POLES).filter(|&c| is_open_misaligned(c)) {
        let cov = cuts::covers(ctx, &mut work, c as i64, Some(0)).expect("covers domain");
        let m = cov
            .get("domain")
            .and_then(Value::as_array)
            .expect("domain")
            .iter()
            .filter_map(Value::as_i64)
            .filter(|&d| is_open_misaligned(d as usize))
            .count();
        if m > 0 {
            chosen_open = Some(c);
            chosen_meeting = m;
            break;
        }
        if chosen_open.is_none() {
            chosen_open = Some(c);
        }
    }
    let open_cap = chosen_open.expect("a misaligned admissible cap");
    let twists = menu.for_cap(ctx, open_cap).expect("twists");
    let letter = ([open_cap as i64, 12], twists[12].clone());

    println!(
        "=== {label} (poses={}, off={}, max_height={max_h}, max_straddler_cap={max_cap} u={max_u} points={}, open_cap={open_cap} meeting={chosen_meeting}) ===",
        state.poses().len(),
        state.off_lattice_count(),
        2 * max_u,
    );

    let (med, worst) = time_runs(20, || {
        let mut s = state.clone();
        let set = s.straddler_set_until(ctx, max_cap, None, Cancel::NEVER).expect("straddler_set");
        assert_eq!(set.pieces.len(), max_u);
    });
    println!("  largest_straddler_set (20 runs): median={med} ms  worst={worst} ms");

    let (med, worst) = time_runs(20, || {
        let ans = cuts::release_check_until(ctx, state, &letter, Some(open_cap as i64), None, Cancel::NEVER)
            .expect("release_check");
        assert_eq!(ans.get("admissible"), Some(&Value::Bool(true)));
    });
    println!("  release_check         (20 runs): median={med} ms  worst={worst} ms");

    let (med, worst) = time_runs(20, || {
        let mut s = state.clone();
        let ans = cuts::covers_until(ctx, &mut s, open_cap as i64, None, Cancel::NEVER).expect("covers");
        assert_eq!(ans.get("status").and_then(Value::as_str), Some("completed"));
    });
    println!("  covers                (20 runs): median={med} ms  worst={worst} ms");

    let mut repair_pairs = 0i64;
    let mut repair_rows = 0usize;
    let (med, worst) = time_runs(3, || {
        let ans = cuts::repair_list_until(ctx, state, open_cap as i64, None, None, Cancel::NEVER, &mut |_, _| {})
            .expect("repair_list");
        assert_eq!(ans.get("status").and_then(Value::as_str), Some("completed"));
        repair_pairs = ans.get("coverage").and_then(|c| c.get("pairs_tried")).and_then(Value::as_i64).unwrap_or(0);
        repair_rows = ans.get("rows").and_then(Value::as_array).map_or(0, <[Value]>::len);
    });
    println!(
        "  repair_list_whole     ( 3 runs): median={med} ms  worst={worst} ms  (pairs={repair_pairs}, rows={repair_rows})"
    );

    let (med, worst) = measure_stop_to_end(20, |cancel| {
        let _ = cuts::repair_list_until(ctx, state, open_cap as i64, None, None, cancel, &mut |_, _| {});
    });
    println!("  stop_to_end_repair    (20 runs): median={med} ms  worst={worst} ms");

    let (med, worst) = measure_stop_to_end(20, |cancel| {
        let _ = cuts::release_check_until(ctx, state, &letter, Some(open_cap as i64), None, cancel);
    });
    println!("  stop_to_end_release   (20 runs): median={med} ms  worst={worst} ms");

    let (med, worst) = measure_stop_to_end(20, |cancel| {
        let mut s = state.clone();
        let _ = s.straddler_set_until(ctx, max_cap, None, cancel);
    });
    println!("  stop_to_end_straddler (20 runs): median={med} ms  worst={worst} ms");
}

fn main() {
    println!("note: timings taken on a busy computer (concurrent builds running); warm tables");
    let (ctx, menu, records) = load_setup();
    observe::tables(&ctx).expect("tables");

    let test_state = after_records(&ctx, &menu, &records, 3);
    measure_state("wj-I_a[3]", &ctx, &menu, &test_state);

    let ej8 = load_ej8(&ctx, &menu);
    measure_state("EJ8", &ctx, &menu, &ej8);
    println!("measure_live_reads: ok");
}
