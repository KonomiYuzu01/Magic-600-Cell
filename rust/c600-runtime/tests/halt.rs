//! The end of a runtime from outside: a [`c600_runtime::Halter`] ends a child at any point, also one that never announced
//! itself, and for good; and a runtime whose starts are its caller's starts no child inside a run. A program that reads
//! its input and says nothing (`sort`, on every platform) stands in for a child that hangs before its `hello`.

mod support;

use std::time::{Duration, Instant};

use c600_runtime::{Config, FaultKind, Job, JobOptions, Runtime};
use support::{header, job, output, runtime, Session, WIDE};

/// Far below the start timeout of 60 s, and far above what a kill takes on a busy machine.
const SOON: Duration = Duration::from_secs(20);

fn small() -> Job {
    let source = format!("{}export fn work() -> Nat effects [] {{\n    return exact_add(41, 1);\n}}\n", header(""));
    job(&source, "work", Vec::new(), JobOptions::new(WIDE))
}

#[test]
fn a_halt_ends_a_start_and_no_child_starts_after_it() {
    let mut silent = Runtime::new(Config::new("sort"));
    let halter = silent.halter();
    let began = Instant::now();
    let start = std::thread::spawn(move || {
        let fault = silent.start().expect_err("the child says nothing");
        (fault, silent)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(!start.is_finished(), "the start waits for the child's hello");
    halter.halt();
    let (fault, mut silent) = start.join().unwrap();
    assert!(began.elapsed() < SOON, "the start ended {:?} after it began", began.elapsed());
    assert_eq!((fault.kind, &*fault.detail), (FaultKind::Spawn, "the runtime was halted"));
    assert!(silent.child_id().is_none());

    assert_eq!(silent.start().expect_err("halted for good").detail, "the runtime was halted");
    assert_eq!(silent.spawns(), 1, "no other child started");

    // A runtime halted before its first child starts none.
    let mut early = runtime();
    early.halter().halt();
    assert_eq!(early.start().expect_err("halted").detail, "the runtime was halted");
    assert_eq!(early.run(&small(), &mut Session::default(), None).expect_err("halted").kind, FaultKind::Spawn);
    assert_eq!(early.spawns(), 0);
}

#[test]
fn a_halt_ends_a_run() {
    let mut rt = runtime();
    rt.start().unwrap();
    let halter = rt.halter();
    let mut session = Session::default();
    let source = format!(
        "{}export fn work() -> Nat effects [snapshot] {{\n    return exact_add(1, read_snapshot<Nat>(\"pieces\"));\n}}\n",
        header("")
    );
    session.on_perform = Some(Box::new(move || halter.halt()));
    let looks = job(&source, "work", Vec::new(), JobOptions::new(WIDE));
    let fault = rt.run(&looks, &mut session, Some(SOON)).expect_err("the child is gone");
    assert_eq!(fault.kind, FaultKind::Lost, "{fault}");
    assert_eq!(rt.run(&small(), &mut Session::default(), None).expect_err("halted").kind, FaultKind::Spawn);
}

#[test]
fn a_run_starts_no_child_when_only_its_caller_does() {
    let mut rt = runtime();
    rt.start_only_by_hand();
    let run = |rt: &mut Runtime| rt.run(&small(), &mut Session::default(), None);
    let fault = run(&mut rt).expect_err("no child");
    assert_eq!((fault.kind, rt.spawns()), (FaultKind::Lost, 0), "{fault}");
    rt.start().unwrap();
    assert_eq!(output(&run(&mut rt).unwrap()), "{\"int\":\"42\"}\n");
    assert_eq!(output(&run(&mut rt).unwrap()), "{\"int\":\"42\"}\n");
    // A child that died between two runs is not replaced by the second.
    rt.killer().unwrap().kill();
    let fault = run(&mut rt).expect_err("the child is gone");
    assert_eq!((fault.kind, rt.spawns()), (FaultKind::Lost, 1), "{fault}");
    rt.start().unwrap();
    assert_eq!(output(&run(&mut rt).unwrap()), "{\"int\":\"42\"}\n");
    assert_eq!(rt.spawns(), 2);
}
