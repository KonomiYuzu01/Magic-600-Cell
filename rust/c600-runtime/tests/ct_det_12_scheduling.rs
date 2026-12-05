//! CT-DET-12's runtime-process half (DET.8, DET.26, DET.43; the harness is an LP2 draft until the IR freeze, PHS.49):
//! one fixed program runs in the runtime's child process alone, then again while child runs of other programs go on
//! beside it, each in a child of its own, in rounds that vary how many others run, in which order the threads start,
//! where the fixed run starts among them, and what ran on the fixed run's own child before it (a run refused by its
//! host, a cancelled one, one stopped by its wall-clock deadline, which kills that child). The fixed run reads a
//! snapshot and draws from a seeded generator, once with wide limits and once cut off by its kernel cost, and keeps
//! its payload bytes, value, outcome, charges, rows and stop, and the host calls it makes, in every round. Source and
//! synthetic evidence only: no timing is measured, and the deadlines are what stops the other runs, not measurements.
//!
//! The interpreter's half, concurrent runs in one process sharing one loaded program, is
//! `c600-run/tests/conformance_det.rs`; the session's jobs varied around a fixed run and the atomic admission of a
//! one-job lane are `c600-session/tests/jobs.rs`.

mod support;

use std::thread;
use std::time::Duration;

use c600_ir::Capability;
use c600_run::meter::code::{CANCELLED_BY_USER, KERNEL_COST, STEPS};
use c600_run::meter::{Amounts, Interruption, Outcome};
use c600_run::value::Value;
use c600_runtime::{Ended, FaultKind, Job, JobOptions, Runtime};
use support::{assert_same_end, header, job, ran, runtime, Session, WIDE};

/// The fixed program: a snapshot read, then two draws of the run's generator.
const FIXED: &str = "fn probe() -> Nat effects [snapshot] {\n    return read_snapshot<Nat>(\"pieces\");\n}\n\n\
    export fn fixed() -> record { a: Nat, b: Nat, n: Nat } effects [snapshot, random] {\n    \
    let n = probe();\n    return record { a = random_draw(), b = random_draw(), n = exact_add(n, 1) };\n}\n";

/// A recursion without end, cut off by its steps.
const DEEP: &str = "export fn down(n: Nat) -> Nat effects [] {\n    return down(exact_add(n, 1));\n}\n";

/// A long pure job with no host call: only a cancel or the deadline ends it.
const SPIN: &str = "fn spin(n: Nat, top: Nat) -> Nat effects [] {\n    \
    return match exact_less(n, top) {\n        \
    true => exact_add(spin(exact_add(n, 1), top), spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\n\
    export fn forever() -> Nat effects [] {\n    return spin(0, 64);\n}\n";

/// A snapshot read that its host refuses.
const READ: &str = "export fn read() -> Nat effects [snapshot] {\n    \
    return exact_add(read_snapshot<Nat>(\"pieces\"), 2);\n}\n";

/// Draws of another generator.
const DRAWN: &str = "export fn two() -> record { a: Nat, b: Nat } effects [random] {\n    \
    return record { a = random_draw(), b = random_draw() };\n}\n";

const REFUSAL: &str = "TEST:host.refused_by_the_session";

/// The other programs, one kind per run.
#[derive(Clone, Copy, Debug)]
enum Other {
    Deep,
    Deadline,
    Cancelled,
    Refused,
    Drawn,
}

const KINDS: [Other; 5] = [Other::Deep, Other::Deadline, Other::Cancelled, Other::Refused, Other::Drawn];

fn seeded(seed: u8, path: &str, limits: Amounts) -> JobOptions {
    JobOptions {
        seed: Some((vec![seed; 32], vec!["ct-det-12".into(), path.into()])),
        grant: vec![Capability::Randomness],
        ..JobOptions::new(limits)
    }
}

/// The fixed jobs: wide limits, and a kernel cost below the snapshot read's tariff of 5.
fn fixed_jobs() -> [Job; 2] {
    let source = format!("{}{FIXED}", header("random"));
    [
        job(&source, "fixed", vec![], seeded(7, "fixed", WIDE)),
        job(&source, "fixed", vec![], seeded(7, "fixed", Amounts { kernel_cost: 4, ..WIDE })),
    ]
}

/// One fixed run on `rt` against a fresh session: its end and the host calls it made.
fn fixed_run(rt: &mut Runtime, fixed: &Job) -> (Ended, Vec<String>) {
    let mut session = Session::default();
    let end =
        rt.run(fixed, &mut session, Some(Duration::from_secs(60))).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
    (end, session.log)
}

/// One run of another program on `rt`, held to what that program does.
fn other_run(rt: &mut Runtime, kind: Other) {
    let quiet = |limits: Amounts| JobOptions { record: false, ..JobOptions::new(limits) };
    let mut session = Session::default();
    match kind {
        Other::Deep => {
            let j = job(
                &format!("{}{DEEP}", header("")),
                "down",
                vec![Value::int(0)],
                quiet(Amounts { steps: 200_000, ..WIDE }),
            );
            let end = rt.run(&j, &mut session, Some(Duration::from_secs(60))).expect("no fault");
            let summary = &ran(&end).summary;
            assert_eq!((summary.outcome, summary.code), (Outcome::CutOff, Some(STEPS)));
        }
        Other::Deadline => {
            let j = job(&format!("{}{SPIN}", header("")), "forever", vec![], quiet(WIDE));
            let fault = rt.run(&j, &mut session, Some(Duration::from_millis(40))).expect_err("the deadline passes");
            assert_eq!(fault.kind, FaultKind::Deadline);
        }
        Other::Cancelled => {
            let j = job(&format!("{}{SPIN}", header("")), "forever", vec![], quiet(WIDE));
            rt.start().expect("a child");
            let canceller = rt.canceller().expect("a live child");
            let raise = thread::spawn(move || {
                while !canceller.cancel(Interruption::ByUser) {
                    thread::yield_now();
                }
            });
            let end = rt.run(&j, &mut session, Some(Duration::from_secs(60))).expect("no fault");
            raise.join().expect("the cancelling thread");
            let summary = &ran(&end).summary;
            assert_eq!((summary.outcome, summary.code), (Outcome::Cancelled, Some(CANCELLED_BY_USER)));
        }
        Other::Refused => {
            let j = job(&format!("{}{READ}", header("")), "read", vec![], JobOptions::new(WIDE));
            session.refuse = Some(REFUSAL);
            let end = rt.run(&j, &mut session, Some(Duration::from_secs(60))).expect("no fault");
            let summary = &ran(&end).summary;
            assert_eq!((summary.outcome, summary.code), (Outcome::Error, Some(REFUSAL)));
        }
        Other::Drawn => {
            let j = job(&format!("{}{DRAWN}", header("random")), "two", vec![], seeded(9, "other", WIDE));
            let end = rt.run(&j, &mut session, Some(Duration::from_secs(60))).expect("no fault");
            assert_eq!(ran(&end).summary.outcome, Outcome::Completed);
        }
    }
}

/// CT-DET-12 (part: the runtime process's scheduling beside other runs; not run: child completion order, which waits
/// for the freeze card's reading of DET.60). A fixed run keeps its exact payload and budget coverage in the runtime's
/// child process whatever other child runs are scheduled beside it: in six rounds, one to four other runs of other
/// programs start before, around or after it, each twice on a child of its own, cut off by steps, stopped by a
/// deadline, cancelled, refused by their host or completed; and before it, on its own child, a run of another program
/// went first in two rounds out of three, a deadline among them killing that child.
#[test]
fn ct_det_12_a_fixed_child_run_keeps_its_payload_beside_other_runs() {
    let fixed = fixed_jobs();
    let alone: Vec<(Ended, Vec<String>)> = fixed.iter().map(|j| fixed_run(&mut runtime(), j)).collect();
    let summaries: Vec<_> = alone.iter().map(|(end, _)| &ran(end).summary).collect();
    assert_eq!((summaries[0].outcome, summaries[0].code), (Outcome::Completed, None));
    assert_eq!((summaries[1].outcome, summaries[1].code), (Outcome::CutOff, Some(KERNEL_COST)));
    assert!(ran(&alone[0].0).output.as_ref().is_some_and(|bytes| !bytes.is_empty()), "a payload");

    let mut pool: Vec<Runtime> = (0..4).map(|_| runtime()).collect();
    let mut mine = runtime();
    for round in 0..6usize {
        let count = 1 + round % 4;
        let others: Vec<Other> = (0..count).map(|i| KINDS[(round + 2 * i) % KINDS.len()]).collect();
        // The fixed run's place in the start order, what its own child ran first, and which fixed job goes first.
        let at = (round * 3) % (count + 1);
        let before = (round % 3 != 0).then(|| KINDS[(round + 1) % KINDS.len()]);
        let order: [usize; 2] = if round % 2 == 0 { [0, 1] } else { [1, 0] };
        for rt in pool.iter_mut().chain([&mut mine]) {
            rt.start().expect("a child");
        }
        let ends: Vec<(usize, Ended, Vec<String>)> = thread::scope(|s| {
            let mut fixed_rt = Some(&mut mine);
            let mut rts = pool.iter_mut();
            let mut fixed_handle = None;
            let mut handles = Vec::new();
            for slot in 0..=count {
                if slot == at {
                    let (rt, fixed) = (fixed_rt.take().expect("one fixed thread"), &fixed);
                    fixed_handle = Some(s.spawn(move || {
                        if let Some(kind) = before {
                            other_run(rt, kind);
                        }
                        order
                            .into_iter()
                            .map(|i| {
                                let (end, log) = fixed_run(rt, &fixed[i]);
                                (i, end, log)
                            })
                            .collect::<Vec<_>>()
                    }));
                }
                if slot < count {
                    let (rt, kind) = (rts.next().expect("a runtime of the pool"), others[slot]);
                    handles.push(s.spawn(move || {
                        other_run(rt, kind);
                        other_run(rt, kind);
                    }));
                }
            }
            for handle in handles.into_iter().rev() {
                handle.join().expect("another run's thread");
            }
            fixed_handle.expect("the fixed thread").join().expect("the fixed thread")
        });
        for (i, end, log) in ends {
            let (want, want_log) = &alone[i];
            assert_same_end(want, &end);
            assert_eq!(ran(&end).output, ran(want).output, "round {round}, job {i}: the payload bytes");
            assert_eq!(&log, want_log, "round {round}, job {i}: the host calls");
        }
    }
}
