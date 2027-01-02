//! Another share at the step limit (KN7.7, KN7.10; OV-11; owner, 31 December 2026): a run that reaches its step budget
//! stands there with all that it has, and each yes of the host gives it as many steps again. No yes, no share; the number of
//! shares is in the run's summary, and a repeat that takes as many ends the same.

mod conformance;

use std::collections::VecDeque;

use c600_run::interp::{Host, Limit, NoHost, Options, Request, RowTariff, Run, Sink};
use c600_run::meter::code::{KERNEL_COST, MEMORY, NOT_GRANTED, STEPS};
use c600_run::meter::{Amounts, Outcome, Summary};
use c600_run::value::{equal, Value};
use conformance::{build, m, WIDE};

/// Answers each question from `answers`, and no once they are used up.
#[derive(Default)]
struct Solver {
    answers: VecDeque<bool>,
    asked: Vec<(Limit, u64)>,
    published: Vec<Vec<u8>>,
}

impl Solver {
    fn saying(answers: &[bool]) -> Solver {
        Solver { answers: answers.iter().copied().collect(), ..Solver::default() }
    }
}

impl Host for Solver {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Err(NOT_GRANTED)
    }
    fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
        Err(NOT_GRANTED)
    }
    fn sink(
        &mut self,
        _: &Sink,
        _: &Value,
        bytes: &[u8],
        _: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        self.published.push(bytes.to_vec());
        Ok(())
    }
    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.asked.push((limit, given));
        self.answers.pop_front().unwrap_or(false)
    }
}

const COUNT: &str =
    "export fn f() -> Nat effects [] {\n    return repeat(50, 0, fn(s: Nat) -> Nat { return exact_add(s, 1); });\n}\n";

fn run(declarations: &str, options: &Options, host: &mut dyn Host) -> Run {
    let (_, loaded) = build(&[&m(declarations)]);
    loaded.run("m", "f", vec![], host, options).expect("a run")
}

fn steps(limit: u128) -> Options<'static> {
    Options::new(Amounts { steps: limit, ..WIDE })
}

fn same(a: &Run, b: &Run) {
    assert_eq!(a.summary, b.summary);
    assert_eq!(a.output, b.output);
    match (&a.value, &b.value) {
        (Some(a), Some(b)) => assert!(equal(a, b)),
        (a, b) => assert!(a.is_none() && b.is_none(), "{a:?} / {b:?}"),
    }
}

/// How many steps `declarations` takes, and a limit that it reaches exactly `times` times.
fn limit(declarations: &str, times: u128) -> (Run, u128) {
    let whole = run(declarations, &steps(WIDE.steps), &mut NoHost);
    assert_eq!(whole.summary.outcome, Outcome::Completed, "{:?}", whole.summary.stop);
    let used = whole.summary.used.steps;
    let limit = used.div_ceil(times + 1);
    assert!(limit * times < used, "{used} steps under {limit}");
    (whole, limit)
}

/// The run goes on at the operation where it stood: what it did stays, nothing is done or charged twice, and its end is the
/// one of a run whose budget was that large from the start.
#[test]
fn a_run_goes_on_with_what_it_has() {
    let (whole, limit) = limit(COUNT, 3);
    let mut solver = Solver::saying(&[true, true, true]);
    let shared = run(COUNT, &steps(limit), &mut solver);
    assert_eq!(solver.asked, [(Limit::Steps, 0), (Limit::Steps, 1), (Limit::Steps, 2)], "one question at each limit");
    assert_eq!(shared.summary.shares, 3);
    same(&shared, &Run { summary: Summary { shares: 3, ..whole.summary }, ..whole });
}

/// Without a yes the run ends at its limit as it always did, and a no after a yes ends it at the limit that it has then.
#[test]
fn without_a_yes_there_is_no_share() {
    let (_, limit) = limit(COUNT, 3);
    let before = run(COUNT, &steps(limit), &mut NoHost);
    assert_eq!((before.summary.outcome, before.summary.code), (Outcome::CutOff, Some(STEPS)));
    assert_eq!((before.summary.used.steps, before.summary.shares), (limit, 0));

    let mut no = Solver::saying(&[false, true]);
    same(&run(COUNT, &steps(limit), &mut no), &before);
    assert_eq!(no.asked.len(), 1, "a no is not asked again");

    let mut once = Solver::saying(&[true, false, true]);
    let shared = run(COUNT, &steps(limit), &mut once);
    assert_eq!((shared.summary.outcome, shared.summary.code), (Outcome::CutOff, Some(STEPS)));
    assert_eq!((shared.summary.used.steps, shared.summary.shares), (2 * limit, 1));
    assert_eq!(once.asked.len(), 2);
    assert!(shared.value.is_none() && shared.output.is_none());
}

/// The same number of shares gives the same run, with no question before its limit; also when the run reads its own budget,
/// where a larger budget from the start gives another run.
#[test]
fn a_repeat_with_the_same_number_of_shares_is_the_same_run() {
    let reads = "export fn f() -> Nat effects [view, budget] {\n    let n = repeat(50, 0, fn(s: Nat) -> Nat { return \
                 exact_add(s, 1); });\n    let v = publish_view(record { left = unused_steps() });\n    return n;\n}\n";
    for declarations in [COUNT, reads] {
        let whole = run(declarations, &steps(WIDE.steps), &mut Solver::default());
        let limit = whole.summary.used.steps / 3;
        for answers in [&[true, true, true, true][..], &[true][..]] {
            let mut solver = Solver::saying(answers);
            let first = run(declarations, &steps(limit), &mut solver);
            let mut asked = Solver::default();
            let options = Options { shares: first.summary.shares, ..steps(limit) };
            same(&run(declarations, &options, &mut asked), &first);
            let cut = first.summary.outcome == Outcome::CutOff;
            assert_eq!(asked.asked.len(), usize::from(cut), "{answers:?}");
            assert_eq!(asked.published, solver.published);
        }
    }
    // The run needs one share and reads what is left while it has two parts; with four parts from the start it reads more.
    let whole = run(reads, &steps(WIDE.steps), &mut Solver::default());
    let limit = whole.summary.used.steps.div_ceil(2) + 5;
    let (mut two, mut four) = (Solver::saying(&[true]), Solver::default());
    assert_eq!(run(reads, &steps(limit), &mut two).summary.shares, 1);
    run(reads, &steps(4 * limit), &mut four);
    assert_ne!(two.published, four.published);
}

/// Kernel cost, memory and output have no share: a run ends there as it always did.
#[test]
fn no_other_dimension_is_asked_about() {
    let long = "export fn f() -> List<Nat> effects [] {\n    return repeat(50, list<Nat>(), fn(s: List<Nat>) -> List<Nat> { return push(s, 7); \
                });\n}\n";
    for (limits, code) in [
        (Amounts { kernel_cost: 20, ..WIDE }, KERNEL_COST),
        (Amounts { memory: 200, ..WIDE }, MEMORY),
        (Amounts { output: 20, ..WIDE }, "KN7:budget.output"),
    ] {
        let mut solver = Solver::saying(&[true]);
        let ended = run(long, &Options::new(limits), &mut solver);
        assert_eq!((ended.summary.outcome, ended.summary.code), (Outcome::CutOff, Some(code)));
        assert!(solver.asked.is_empty(), "{code}");
        assert_eq!(ended.summary.shares, 0);
    }
}

fn child(caps: &str, turns: u32) -> String {
    format!(
        "export fn f() -> Nat effects [budget] {{\n    return child(record {{ {caps} }}, fn() -> Nat {{ return \
         repeat({turns}, 0, fn(s: Nat) -> Nat {{ return exact_add(s, 1); }}); }}, fn(s: Status) -> Nat {{ return 1000; \
         }});\n}}\n"
    )
}

/// A part of the run that has a smaller cap of its own ends at that cap, and nobody is asked: the cap is the script's.
#[test]
fn a_child_keeps_its_own_cap() {
    let mut solver = Solver::saying(&[true]);
    let ended = run(&child("steps = 20", 50), &steps(WIDE.steps), &mut solver);
    assert!(equal(ended.value.as_ref().expect("a value"), &Value::int(1000)));
    assert_eq!(ended.summary.children[0].code, Some(STEPS));
    assert!(solver.asked.is_empty());
}

/// A child without a cap, or with one above what the run had left, ran into the run's limit and gets its part of each
/// share, up to its own cap; its record says what it had in the end.
#[test]
fn a_share_reaches_the_children_that_are_open() {
    for caps in ["", "steps = 100000"] {
        let source = child(caps, 50);
        let (whole, limit) = limit(&source, 2);
        let mut solver = Solver::saying(&[true, true]);
        let shared = run(&source, &steps(limit), &mut solver);
        assert_eq!(solver.asked.len(), 2, "{caps}");
        assert!(equal(shared.value.as_ref().expect("a value"), &Value::int(50)), "{caps}");
        assert_eq!(shared.summary.used, whole.summary.used);
        let larger = run(&source, &steps(3 * limit), &mut NoHost);
        assert_eq!(shared.summary.children, larger.summary.children, "{caps}");
    }
    // The cap lies between the first limit and the second: the share ends at it, and the child with it.
    let source = child("steps = 150", 50);
    let mut solver = Solver::saying(&[true, true]);
    let shared = run(&source, &steps(100), &mut solver);
    assert!(equal(shared.value.as_ref().expect("a value"), &Value::int(1000)));
    let larger = run(&source, &steps(200), &mut NoHost);
    assert_eq!(shared.summary.children, larger.summary.children);
    assert_eq!(shared.summary.children[0].effective.steps, 150);
    assert_eq!(solver.asked.len(), 1);
}

/// A run with no budget at all has nothing to get again.
#[test]
fn a_share_of_nothing_is_not_asked_for() {
    let mut solver = Solver::saying(&[true, true]);
    let ended = run(COUNT, &steps(0), &mut solver);
    assert_eq!((ended.summary.code, ended.summary.shares), (Some(STEPS), 0));
    assert!(solver.asked.is_empty());
}

/// A run that reads its steps reads them after the share that it gets at that very step: what is left and what is used make
/// up the budget that it has then, wherever the limit falls. That budget may take a byte more than the one before.
#[test]
fn the_steps_are_read_after_the_share_of_their_own_step() {
    let reads = "export fn f() -> Nat effects [view, budget] {\n    let n = repeat(40, 0, fn(s: Nat) -> Nat { return \
                 exact_add(s, 1); });\n    let v = publish_view(record { used = used_steps() });\n    \
                 let w = publish_view(record { left = unused_steps() });\n    return n;\n}\n";
    let read = |solver: &Solver| -> Vec<u128> {
        let number = |bytes: &Vec<u8>| {
            let digits: String = String::from_utf8_lossy(bytes).chars().filter(char::is_ascii_digit).collect();
            digits.parse().expect("a number")
        };
        solver.published.iter().map(number).collect()
    };
    let mut alone = Solver::default();
    let whole = run(reads, &steps(WIDE.steps), &mut alone);
    let [used, left] = read(&alone)[..] else { panic!("two views") };
    let (at_used, at_left) = (used, WIDE.steps - left);
    assert!(at_used < at_left && at_left > 129, "{at_left}: a limit from 129 to 255 is one byte long, and its double two");
    for limit in 1..=whole.summary.used.steps {
        let mut solver = Solver::saying(&[true; 2_000]);
        let shared = run(reads, &steps(limit), &mut solver);
        assert_eq!(shared.summary.outcome, Outcome::Completed, "{limit}: {:?}", shared.summary.stop);
        let budget = at_left.div_ceil(limit) * limit;
        assert_eq!(read(&solver), [at_used, budget - at_left], "a limit of {limit}");
        // A repeat that takes as many shares is the same run, its rows included.
        let mut again = Solver::default();
        let options = Options { shares: shared.summary.shares, ..steps(limit) };
        same(&run(reads, &options, &mut again), &shared);
        assert_eq!(again.published, solver.published);
    }
}
