//! Another share at a limit, across the process boundary (KN7.7, KN7.10; OV-11; owner, 31 December 2026). The child asks at
//! the step limit through the parent, which asks the host; at the safety stop the parent holds the child and asks itself.
//! Either way the run goes on with all that it has, and only after a yes. Source and synthetic evidence only.

mod support;

use std::time::{Duration, Instant};

use c600_run::interp::{Host, Limit, Request, RowTariff, Run, Sink};
use c600_run::meter::code::{NOT_GRANTED, STEPS};
use c600_run::meter::{Amounts, Outcome};
use c600_run::value::Value;
use c600_runtime::{run_in_process, Config, Ended, FaultKind, Job, JobOptions, Runtime, FAULT_VARIABLE};
use support::{assert_same_end, header, job, runtime, WIDE};

/// Says yes to the first `steps` questions at the step limit and to the first `time` ones at the safety stop, each after
/// `thinks`.
#[derive(Default)]
struct Solver {
    steps: u64,
    time: u64,
    thinks: Duration,
    asked: Vec<(Limit, u64)>,
    reads: usize,
}

impl Host for Solver {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Ok(RowTariff { kernel_cost: 1, result_bound: 64 })
    }
    fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
        self.reads += 1;
        Ok(Value::int(self.reads as i64))
    }
    fn sink(
        &mut self,
        _: &Sink,
        _: &Value,
        _: &[u8],
        _: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        Err(NOT_GRANTED)
    }
    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.asked.push((limit, given));
        std::thread::sleep(self.thinks);
        given < if limit == Limit::Steps { self.steps } else { self.time }
    }
}

/// Counts to `turns`, reads twice on the way and adds up.
fn count(turns: u32, limits: Amounts) -> Job {
    let source = format!(
        "{}export fn f() -> Nat effects [snapshot] {{\n    let a = read_snapshot<Nat>(\"pieces\");\n    let n = \
         repeat({turns}, a, fn(s: Nat) -> Nat {{ return exact_add(s, 1); }});\n    return exact_add(n, \
         read_snapshot<Nat>(\"pieces\"));\n}}\n",
        header("")
    );
    job(&source, "f", vec![], JobOptions { record: false, ..JobOptions::new(limits) })
}

fn ran(end: Ended) -> Run {
    match end {
        Ended::Ran(run) => run,
        Ended::Refused(refused) => panic!("{refused:?}"),
    }
}

fn steps(limit: u128) -> Amounts {
    Amounts { steps: limit, ..WIDE }
}

fn used(job: &Job) -> u128 {
    ran(run_in_process(job, &mut Solver::default(), None)).summary.used.steps
}

/// The child asks as the run in process does, and both end the same; the job's own shares are taken without a question.
#[test]
fn the_child_asks_at_the_step_limit() {
    let limit = used(&count(100, WIDE)) / 3 + 1;
    let mut runtime = runtime();
    for (yes, asked) in [(0, 1), (1, 2), (2, 2)] {
        let job = count(100, steps(limit));
        let (mut here, mut there) =
            (Solver { steps: yes, ..Default::default() }, Solver { steps: yes, ..Default::default() });
        let a = run_in_process(&job, &mut here, None);
        let b = runtime.run(&job, &mut there, None).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
        assert_same_end(&a, &b);
        let questions: Vec<_> = (0..asked).map(|given| (Limit::Steps, given)).collect();
        assert_eq!((&here.asked, &there.asked), (&questions, &questions));
        let run = ran(b);
        assert_eq!(run.summary.shares, yes);
        let end = if yes == 2 { (Outcome::Completed, None) } else { (Outcome::CutOff, Some(STEPS)) };
        assert_eq!((run.summary.outcome, run.summary.code), end);
        assert_eq!(there.reads, if yes == 2 { 2 } else { 1 }, "nothing is read again");

        let again = Job { options: JobOptions { shares: yes, ..job.options.clone() }, ..job };
        let mut solver = Solver::default();
        assert_same_end(&a, &runtime.run(&again, &mut solver, None).expect("the repeat"));
        assert_eq!(solver.asked.len(), usize::from(yes < 2), "a question only where the first run ended");
    }
}

/// KI.5: a question whose answer was lost comes again, and is answered from the record: one yes, one share.
#[cfg(debug_assertions)]
#[test]
fn a_repeated_question_is_no_second_share() {
    let limit = used(&count(100, WIDE)) / 3 + 1;
    let mut config = Config::new(env!("CARGO_BIN_EXE_c600-runtime"));
    config.env.push((FAULT_VARIABLE.into(), "duplicate@0".into()));
    let mut solver = Solver { steps: 1, ..Default::default() };
    let mut runtime = Runtime::new(config);
    let run = ran(runtime.run(&count(100, steps(limit)), &mut solver, None).expect("a run"));
    assert!(runtime.repeats() > 0);
    assert_eq!(solver.asked, [(Limit::Steps, 0), (Limit::Steps, 1)]);
    assert_eq!((run.summary.code, run.summary.shares), (Some(STEPS), 1));
}

/// A job that takes the child a while, and how long.
fn long(runtime: &mut Runtime) -> (Job, Ended, Duration) {
    let mut turns = 20_000;
    loop {
        let job = count(turns, WIDE);
        let start = Instant::now();
        let end = runtime.run(&job, &mut Solver::default(), None).expect("a run");
        let took = start.elapsed();
        if took > Duration::from_millis(1200) {
            return (job, end, took);
        }
        turns *= 2;
    }
}

/// At the safety stop the run is asked about too: a yes gives it as much time again and nothing else, so its end is the one
/// it has without a deadline. Without a yes it ends as it always did.
#[test]
fn the_parent_asks_at_the_safety_stop() {
    let mut runtime = runtime();
    let (job, whole, took) = long(&mut runtime);
    let deadline = Some(took / 4);
    let mut solver = Solver { time: u64::MAX, ..Default::default() };
    let end = runtime.run(&job, &mut solver, deadline).unwrap_or_else(|f| panic!("{f}"));
    assert_same_end(&whole, &end);
    assert!(!solver.asked.is_empty());
    let questions: Vec<_> = (0..solver.asked.len() as u64).map(|given| (Limit::Time, given)).collect();
    assert_eq!(solver.asked, questions, "one question for each share");
    let run = ran(end);
    assert_eq!(run.summary.shares, 0, "time is no budget");

    let mut once = Solver { time: 1, ..Default::default() };
    let fault = runtime.run(&job, &mut once, Some(took / 8)).expect_err("a passed deadline");
    assert_eq!(fault.kind, FaultKind::Deadline);
    assert_eq!(once.asked, [(Limit::Time, 0), (Limit::Time, 1)]);
}

/// The run does no work while it stands at the safety stop: with the answer after a long while it still needs its time.
#[test]
fn a_held_run_does_not_go_on() {
    let mut runtime = runtime();
    let (job, whole, took) = long(&mut runtime);
    let mut solver = Solver { time: u64::MAX, thinks: took * 2, ..Default::default() };
    let start = Instant::now();
    let end = runtime.run(&job, &mut solver, Some(took / 3)).unwrap_or_else(|f| panic!("{f}"));
    assert_same_end(&whole, &end);
    let worked = start.elapsed().saturating_sub(took * 2 * solver.asked.len() as u32);
    assert!(worked > took / 3 + took / 10, "{worked:?} of work in {took:?}, {} questions", solver.asked.len());
}

/// The time that a run stands is not its own: a share of steps starts the clock again, and after a no the run ends at its
/// step limit, however long the answer took.
#[test]
fn standing_takes_none_of_the_runs_time() {
    let limit = used(&count(100, WIDE)) / 2 + 1;
    let mut runtime = runtime();
    let thinks = Duration::from_millis(700);
    let deadline = Some(Duration::from_millis(600));
    let mut yes = Solver { steps: 1, thinks, ..Default::default() };
    let run = ran(runtime.run(&count(100, steps(limit)), &mut yes, deadline).unwrap_or_else(|f| panic!("{f}")));
    assert_eq!((run.summary.outcome, run.summary.shares), (Outcome::Completed, 1));
    assert_eq!(yes.asked, [(Limit::Steps, 0)]);
    let mut no = Solver { time: u64::MAX, thinks, ..Default::default() };
    let run = ran(runtime.run(&count(100, steps(limit)), &mut no, deadline).unwrap_or_else(|f| panic!("{f}")));
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::CutOff, Some(STEPS)));
    assert_eq!(no.asked, [(Limit::Steps, 0)], "after a no there is no other question");
}
