//! What a practice copy of a solve with many macros and scripts costs the window's thread (wiring round 2, W4). What must
//! never happen: that thread reads or hashes a file of the solver's for it, be it at the request, while the worker makes the
//! copy, when the copy gets its place, or when the window goes there.
//!
//! The test looks at no clock. It counts the bytes that the calling thread reads from files, as Linux counts them, and holds
//! a solve with many things against one with few. `measured` writes the times beside that, for 600 macros and 200 scripts:
//!
//! ```text
//! cargo test --release --config profile.release.debug-assertions=true -p c600-shell-host --test lifecycle \
//!     -- --ignored --nocapture openings::frame::measured
//! ```

use super::customised::count;
use super::practice::{back, copy};
use super::*;
use std::time::{Duration, Instant};

/// The bytes of one script, far more than what the program reads beside the things.
const SIZE: usize = 4_000;

/// The bytes that this thread read so far, from whatever file.
fn read_so_far() -> u64 {
    let told = fs::read_to_string("/proc/thread-self/io").unwrap_or_default();
    told.lines().find_map(|line| line.strip_prefix("rchar: ")?.parse().ok()).unwrap_or(0)
}

/// What one part of the work cost the thread that asked for it.
#[derive(Clone, Copy, Debug)]
struct Cost {
    read: u64,
    took: Duration,
}

fn cost<T>(part: impl FnOnce() -> T) -> (T, Cost) {
    let (read, start) = (read_so_far(), Instant::now());
    let made = part();
    let took = start.elapsed();
    (made, Cost { read: read_so_far() - read, took })
}

/// A start with the customisations in `user`, and the solve in `folder` with so many macros and scripts.
fn with_many(tmp: &Temp, macros: usize, scripts: usize) -> Run {
    let (user, tools) = (tmp.0.join("user"), tmp.0.join("tools"));
    fs::create_dir_all(&user).unwrap();
    fs::create_dir_all(&tools).unwrap();
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    run.key();
    for n in 0..macros {
        run.save_macro(&format!("m{n}"), &[3, 4, 5, 6]);
    }
    run.open_folder(&tools);
    for n in 0..scripts {
        let (file, line) = (format!("s{n}.6cs"), format!("// the script {n}\n"));
        fs::write(tools.join(&file), line.repeat(SIZE / line.len())).unwrap();
        let id = run.open_script(&format!("tools/{file}"));
        run.finished("file.document.close", json::object([("document", text(&id))]));
    }
    run
}

/// The parts of one copy as the window asks for it, each with what it cost its thread; the answer, and how long the worker had.
fn copied(run: &Run, asked: &Value) -> ([(&'static str, Cost); 5], Value, Duration) {
    let start = Instant::now();
    let (job, request) = cost(|| run.opens(asked));
    let ((), made) = cost(|| run.stands());
    let (code, asks) = cost(|| run.take(job));
    assert_eq!((code, run.error().starts_with(LANE_FULL)), (M6H_E_SESSION, true));
    let ((), placed) = cost(|| run.stands());
    let worker = start.elapsed();
    let (code, taken) = cost(|| run.take(job));
    run.ok(code);
    let parts =
        [("asked for", request), ("made", made), ("told to stand", asks), ("placed", placed), ("taken over", taken)];
    (parts, run.answer(), worker)
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "only Linux tells what a thread reads")]
fn a_copy_with_many_things_reads_no_more_on_the_windows_thread() {
    let [few, many] = [(2, 2), (40, 40)].map(|(macros, scripts)| {
        let tmp = Temp::new(&format!("frame-{macros}"));
        let run = with_many(&tmp, macros, scripts);
        let costs = [true, false].map(|beside| {
            let (parts, answer, _) = copied(&run, &copy(&tmp.0.join(format!("copy {beside}")), beside));
            let came = ["macro", "script"].map(|kind| count(&answer, "came", kind));
            assert_eq!(came, [macros as i64, scripts as i64], "{}", answer.canonical());
            parts
        });
        run.request(back(&run.status()));
        run.close();
        costs
    });
    for (few, many) in few.iter().flatten().zip(many.iter().flatten()) {
        println!("{}: {} bytes with few things, {} with many", few.0, few.1.read, many.1.read);
        assert!(many.1.read <= few.1.read + SIZE as u64, "{} reads the things: {few:?}, {many:?}", few.0);
    }
}

/// Not a check: the times of a copy of a solve with 600 macros and 200 scripts, beside the solve and as the window's own.
#[test]
#[ignore = "a measurement"]
fn measured() {
    for (macros, scripts) in [(0, 0), (600, 200)] {
        let tmp = Temp::new(&format!("frame-measured-{macros}"));
        let run = with_many(&tmp, macros, scripts);
        for beside in [true, false] {
            for round in 0..3 {
                let folder = tmp.0.join(format!("copy {beside} {round}"));
                let (parts, answer, worker) = copied(&run, &copy(&folder, beside));
                let came = ["macro", "script"].map(|kind| count(&answer, "came", kind));
                println!("{came:?} beside {beside}, {round}: the worker had {worker:?}");
                for (part, Cost { read, took }) in parts.iter().filter(|(part, _)| !["made", "placed"].contains(part)) {
                    println!("  {part:14} {:8.2} ms, {read} bytes read", took.as_secs_f64() * 1e3);
                }
                if !beside {
                    run.request(back(&run.status()));
                }
            }
        }
        run.close();
    }
}
