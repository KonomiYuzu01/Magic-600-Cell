//! A value nested far deeper than the native stack reaches is asked, printed and compared like any other. A solver's
//! program makes one in a few lines, by a function that calls itself with what it was given inside a list, so a walk over a
//! value that used the native stack would end the whole process.

mod conformance;

use c600_ir::{EndTest, EndTestOutcome};
use c600_run::interp::{NoHost, Options, Run};
use c600_run::meter::{Amounts, Outcome};
use c600_run::tower::SumTy;
use c600_run::value::Value;
use conformance::{build, m, WIDE};

const DEPTH: usize = 100_000;

fn named() -> SumTy {
    SumTy::Named { module: "m".into(), name: "Way".into() }
}

/// `inner` inside `DEPTH` containers, which take turns.
fn around(inner: Value) -> Value {
    (0..DEPTH).fold(inner, |v, i| match i % 4 {
        0 => Value::list(vec![Value::int(1), v]),
        1 => Value::record(vec![("x", v), ("y", Value::Unit)]),
        2 => Value::set(vec![v]),
        _ => Value::map(vec![(Value::int(1), v)]),
    })
}

fn sums(inner: Value) -> Value {
    (0..DEPTH).fold(inner, |v, _| Value::sum(named(), "By", vec![v]))
}

#[test]
fn a_deep_value_says_what_it_holds() {
    let verdict = Value::EndTest(EndTest::RetainedCheckpoint, EndTestOutcome::Holds);
    let plain = around(Value::int(1));
    assert!(!plain.holds_end_test() && !plain.holds_unequal());
    let held = around(verdict.clone());
    assert!(held.holds_end_test() && !held.holds_unequal());
    let unequal = around(Value::sum(named(), "None", vec![]));
    assert!(!unequal.holds_end_test() && unequal.holds_unequal());
    let (empty, full) = (sums(Value::int(1)), sums(verdict));
    assert!(!empty.holds_end_test() && empty.holds_unequal());
    assert!(full.holds_end_test() && full.holds_unequal());
}

#[test]
fn a_deep_value_is_printed() {
    for value in [around(Value::int(1)), sums(Value::int(1)), Value::receipt(vec![("x", around(Value::Unit))])] {
        let text = format!("{value:?}");
        assert!(text.len() < 1 << 20, "{} bytes", text.len());
    }
    assert_eq!(format!("{:?}", Value::list(vec![Value::Unit])), "List(List { items: [Unit], size: 4, bound: 7 })");
}

fn run(body: &str) -> Run {
    let source = format!(
        "fn inside<T>(x: T, n: Nat) -> Bool effects [] {{\n    \
         return match exact_eq(n, {DEPTH}) {{\n        true => {body};\n        _ => inside(list<T>(x), exact_add(n, 1));\n    }};\n}}\n\n\
         export fn f() -> Bool effects [] {{\n    return inside(1, 0);\n}}\n"
    );
    let (_, loaded) = build(&[&m(&source)]);
    let wide = Amounts { steps: 1 << 40, kernel_cost: 1 << 60, memory: 1 << 60, ..WIDE };
    let options = Options { record: false, ..Options::new(wide) };
    loaded.run("m", "f", vec![], &mut NoHost, &options).expect("a run")
}

/// An equality of deep values behind a type variable, where the checker cannot see whether they have one.
#[test]
fn a_program_compares_a_deep_value() {
    for body in [
        "exact_eq(x, x)",
        "exact_eq(list<T>(x, x), list<T>(x, x))",
        "exact_eq(record { a = x }, record { a = x })",
    ] {
        let run = run(body);
        assert_eq!(run.summary.outcome, Outcome::Completed, "{body}: {:?} {:?}", run.summary.code, run.summary.stop);
        assert!(matches!(run.value, Some(Value::Bool(true))), "{body}");
    }
}
