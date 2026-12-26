//! Release-build timing of the live kernel reads on the crate's test state
//! (`wj-I_a.json`, 3 records), on the visible height-8 start (`EJ8`), and of `rotation::resolve`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use c600_jumble::model::POLES;
use c600_jumble::observe::{self, cuts};
use c600_jumble::rotation;
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn load_setup() -> (Context, Value, Arc<Menu>, Vec<Value>) {
    let ctx = Context::load(&repository().join("assets")).expect("the jumbling model loads");
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
    let fixture = json::parse(&fixture).expect("JSON");
    let menu_record = fixture.get("menu").expect("menu").clone();
    let menu = Arc::new(Menu::from_record(&ctx, &menu_record).expect("I_a menu"));
    let records =
        fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records").to_vec();
    (ctx, menu_record, menu, records)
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

fn load_ej_word(name: &str) -> (Vec<(usize, usize)>, String) {
    let ej = json::parse(&std::fs::read(repository().join("renderer/shell/k2_reference/ej_words.json")).expect("ej"))
        .expect("JSON");
    let entry = ej
        .get("states")
        .and_then(Value::as_array)
        .expect("states")
        .iter()
        .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
        .expect("named EJ state");
    let word = entry
        .get("word")
        .and_then(Value::as_array)
        .expect("word")
        .iter()
        .map(|pair| {
            let pair = pair.as_array().expect("pair");
            (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize)
        })
        .collect();
    let digest = entry.get("state_digest").and_then(Value::as_str).unwrap().to_owned();
    (word, digest)
}

fn load_ej8(ctx: &Context, menu: &Arc<Menu>) -> State {
    let (word, expected_digest) = load_ej_word("EJ8");
    let mut state = State::new(Some(menu.clone()));
    for (g, x) in word {
        let twist = menu.item_at(ctx, g, x).expect("item_at");
        let outcome = state.apply(ctx, &twist, None, &[]).expect("apply");
        assert_eq!(outcome.status, Status::Admissible);
    }
    assert_eq!(state.digest(ctx), expected_digest);
    state
}

/// A time in whole microseconds, written in milliseconds: this crate has no floating-point type (CT-KN2-05).
#[derive(Clone, Copy)]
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

struct StopSpread {
    total_q: u64,
    last_trigger: u64,
    stopped: usize,
    median: Micros,
    worst: Micros,
    places: Vec<u128>,
}

/// Counts the read's questions first, then spreads `runs` stops evenly over the whole read (the last near its end)
/// and measures wall-clock milliseconds from another thread setting the stop flag to the read returning.
fn measure_stop_to_end(runs: usize, run: impl Fn(Cancel) -> bool + Sync) -> StopSpread {
    let total = AtomicU64::new(0);
    let count_stop = || {
        total.fetch_add(1, Ordering::Relaxed);
        false
    };
    let completed_cancelled = run(Cancel(Some(&count_stop)));
    assert!(!completed_cancelled, "counting pass must complete without cancellation");
    let total_q = total.load(Ordering::Relaxed);
    assert!(total_q >= 2, "read must ask at least 2 questions (got {total_q})");
    let last_trigger = if total_q > 20 { total_q - (total_q / 20).max(1) } else { total_q.saturating_sub(1).max(1) };

    let mut places = Vec::with_capacity(runs);
    let mut stopped = 0usize;
    for i in 0..runs {
        let trigger_at = if runs <= 1 { 1 } else { 1 + (last_trigger - 1) * (i as u64) / ((runs - 1) as u64) };
        let asked = AtomicU64::new(0);
        let flag = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        let (elapsed, did_stop) = std::thread::scope(|scope| {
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
                let cancelled = run_ref(Cancel(Some(&stop)));
                (Instant::now(), cancelled)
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
            let (ended, cancelled) = worker.join().expect("worker joined");
            (ended.saturating_duration_since(set).as_micros(), cancelled)
        });
        if did_stop {
            stopped += 1;
        }
        places.push(elapsed);
    }
    let (median, worst) = summarize(places.clone());
    StopSpread { total_q, last_trigger, stopped, median, worst, places }
}

fn print_stop_spread(name: &str, s: &StopSpread) {
    let places: Vec<String> = s.places.iter().map(|&t| Micros(t).to_string()).collect();
    println!(
        "  {name:<21} (20 places 1..={} of Q={}, stopped={}/20): median={} ms  worst={} ms",
        s.last_trigger, s.total_q, s.stopped, s.median, s.worst
    );
    println!("    places_ms=[{}]", places.join(", "));
    let _ = std::io::stdout().flush();
}

fn measure_state(label: &str, ctx: &Context, menu: &Arc<Menu>, state: &State) {
    let heights = observe::heights(ctx, state).expect("heights");
    let max_h = heights.get("max_left_height").and_then(Value::as_i64).unwrap_or(0);
    let mut work = state.clone();
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = work.survey(ctx, &grips, None).expect("survey");

    // Smallest and largest straddler sets across all blocked caps.
    let mut min_cap = None;
    let mut min_u = usize::MAX;
    let mut max_cap = None;
    let mut max_u = 0usize;
    for (c, &st) in statuses.iter().enumerate() {
        if st == Status::Blocked {
            let set = work.straddler_set(ctx, c, None).expect("straddler_set");
            if min_cap.is_none() || set.pieces.len() < min_u {
                min_cap = Some(c);
                min_u = set.pieces.len();
            }
            if max_cap.is_none() || set.pieces.len() > max_u {
                max_cap = Some(c);
                max_u = set.pieces.len();
            }
        }
    }
    let min_cap = min_cap.expect("at least one blocked cap");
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
    let letter = ([open_cap as i64, 12], menu.item_at(ctx, open_cap, 12).expect("item_at"));

    println!(
        "=== {label} (poses={}, off={}, max_height={max_h}, min_straddler_cap={min_cap} u={min_u}, max_straddler_cap={max_cap} u={max_u} points={}, open_cap={open_cap} meeting={chosen_meeting}) ===",
        state.poses().len(),
        state.off_lattice_count(),
        2 * max_u,
    );
    let _ = std::io::stdout().flush();

    let (med, worst) = time_runs(20, || {
        let mut s = state.clone();
        let set = s.straddler_set_until(ctx, max_cap, None, Cancel::NEVER).expect("straddler_set");
        assert_eq!(set.pieces.len(), max_u);
    });
    println!("  largest_straddler_set (20 runs): median={med} ms  worst={worst} ms");
    let _ = std::io::stdout().flush();

    let (med, worst) = time_runs(20, || {
        let ans = cuts::release_check_until(ctx, state, &letter, Some(open_cap as i64), None, Cancel::NEVER)
            .expect("release_check");
        assert_eq!(ans.get("admissible"), Some(&Value::Bool(true)));
    });
    println!("  release_check         (20 runs): median={med} ms  worst={worst} ms");
    let _ = std::io::stdout().flush();

    let (med, worst) = time_runs(20, || {
        let mut s = state.clone();
        let ans = cuts::covers_until(ctx, &mut s, open_cap as i64, None, Cancel::NEVER).expect("covers");
        assert_eq!(ans.get("status").and_then(Value::as_str), Some("completed"));
    });
    println!("  covers                (20 runs): median={med} ms  worst={worst} ms");
    let _ = std::io::stdout().flush();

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
    let _ = std::io::stdout().flush();

    let spread = measure_stop_to_end(20, |cancel| {
        let ans = cuts::repair_list_until(ctx, state, open_cap as i64, None, None, cancel, &mut |_, _| {})
            .expect("repair_list_until");
        ans.get("status").and_then(Value::as_str) == Some("cancelled")
    });
    print_stop_spread("stop_to_end_repair", &spread);

    let spread = measure_stop_to_end(20, |cancel| {
        matches!(
            cuts::release_check_until(ctx, state, &letter, Some(open_cap as i64), None, cancel),
            Err(Halt::Cancelled)
        )
    });
    print_stop_spread("stop_to_end_release", &spread);

    let spread = measure_stop_to_end(20, |cancel| {
        let mut s = state.clone();
        matches!(s.straddler_set_until(ctx, max_cap, None, cancel), Err(Halt::Cancelled))
    });
    print_stop_spread("stop_to_end_straddler", &spread);

    let spread = measure_stop_to_end(20, |cancel| {
        let mut s = state.clone();
        matches!(cuts::covers_until(ctx, &mut s, open_cap as i64, None, cancel), Err(Halt::Cancelled))
    });
    print_stop_spread("stop_to_end_covers", &spread);
}

fn menu_pin(menu: &Menu) -> MenuPin {
    MenuPin { set: menu.identity.clone(), order: menu.order.clone() }
}

fn direct_m_binding(menu: &Menu, cap: usize, index: usize) -> Binding {
    Binding {
        operation: Operation::MenuDirect,
        cap: cap as u32,
        menu: Some(menu_pin(menu)),
        request: wire::menu_request(&menu.identity, &menu.order, index as u64),
    }
}

fn measure_rotation_resolve(menu_record: &Value) {
    println!("=== rotation::resolve (single-item build + 256-item cache) ===");
    let cold_ctx = Context::load(&repository().join("assets")).expect("cold context");

    // 1. Cold new caps (20 disjoint fresh caps each for M and H; neither frame nor item cache is warm).
    let mut cold_m = Vec::with_capacity(20);
    let mut cold_h = Vec::with_capacity(20);
    let fresh_menu = Menu::from_record(&cold_ctx, menu_record).expect("fresh menu");
    let fresh_menu_h = Menu::from_record(&cold_ctx, menu_record).expect("fresh menu");
    for i in 0..20 {
        let cap_m = i;
        let idx = (i * 3 + 5) % 60;
        let b_m = direct_m_binding(&fresh_menu, cap_m, idx);
        let t0 = Instant::now();
        let _ = rotation::resolve(&cold_ctx, Some(&fresh_menu), &b_m).expect("resolve M");
        cold_m.push(t0.elapsed().as_micros());

        let cap_c = 20 + i;
        let b_c = Binding {
            operation: Operation::MenuDirect,
            cap: cap_c as u32,
            menu: Some(menu_pin(&fresh_menu_h)),
            request: wire::cayley_request(["0:0", "0:0", "0:0"]),
        };
        let t1 = Instant::now();
        let _ = rotation::resolve(&cold_ctx, Some(&fresh_menu_h), &b_c).expect("resolve C");
        cold_h.push(t1.elapsed().as_micros());
    }
    let (m_med, m_worst) = summarize(cold_m);
    let (c_med, c_worst) = summarize(cold_h);
    println!("  cold_new_cap_M (20 fresh caps): median={m_med} ms  worst={m_worst} ms");
    println!("  cold_new_cap_C (20 fresh caps): median={c_med} ms  worst={c_worst} ms");

    // 2. 500-letter word over 500 distinct cold caps (caps 100..600; 100% cold frames and cold item cache).
    let fresh_menu_500 = Menu::from_record(&cold_ctx, menu_record).expect("fresh menu");
    let mut per_letter_500_new = Vec::with_capacity(500);
    let t_start = Instant::now();
    for cap in 100..600 {
        let idx = (cap * 7 + 1) % 60;
        let b = direct_m_binding(&fresh_menu_500, cap, idx);
        let t0 = Instant::now();
        let _ = rotation::resolve(&cold_ctx, Some(&fresh_menu_500), &b).expect("resolve M");
        per_letter_500_new.push(t0.elapsed().as_micros());
    }
    let total_500_new = Micros(t_start.elapsed().as_micros());
    let (med_500_new, worst_500_new) = summarize(per_letter_500_new);
    println!(
        "  word_500_distinct_caps (500 cold caps): total={total_500_new} ms  avg={} ms/letter  median={med_500_new} ms  worst={worst_500_new} ms",
        Micros(total_500_new.0 / 500)
    );

    // 3. 500-letter word from EJ4 (repeated to 500 letters, fresh Context + Menu).
    let (ej4, _) = load_ej_word("EJ4");
    let ej_ctx = Context::load(&repository().join("assets")).expect("ej context");
    let fresh_menu_ej = Menu::from_record(&ej_ctx, menu_record).expect("fresh menu");
    let mut per_letter_ej = Vec::with_capacity(500);
    let t_start = Instant::now();
    for i in 0..500 {
        let (g, x) = ej4[i % ej4.len()];
        let b = direct_m_binding(&fresh_menu_ej, g, x);
        let t0 = Instant::now();
        let _ = rotation::resolve(&ej_ctx, Some(&fresh_menu_ej), &b).expect("resolve M");
        per_letter_ej.push(t0.elapsed().as_micros());
    }
    let total_ej = Micros(t_start.elapsed().as_micros());
    let (med_ej, worst_ej) = summarize(per_letter_ej);
    println!(
        "  word_500_ej4          (500 letters)   : total={total_ej} ms  avg={} ms/letter  median={med_ej} ms  worst={worst_ej} ms",
        Micros(total_ej.0 / 500)
    );
    let _ = std::io::stdout().flush();
}

fn main() {
    println!("note: timings taken on a busy computer; warm tables for live reads");
    let (ctx, menu_record, menu, records) = load_setup();
    observe::tables(&ctx).expect("tables");

    measure_rotation_resolve(&menu_record);

    let test_state = after_records(&ctx, &menu, &records, 3);
    measure_state("wj-I_a[3]", &ctx, &menu, &test_state);

    let ej8 = load_ej8(&ctx, &menu);
    measure_state("EJ8", &ctx, &menu, &ej8);
    println!("measure_live_reads: ok");
}
