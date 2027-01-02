//! An inspection of a value nested far deeper than the native stack reaches names its type and shows it (EV2.2). The run
//! itself holds such a value without trouble, so the debugger that looks at it must too.

use c600_debug::inspect::{shown, type_name};
use c600_run::tower::SumTy;
use c600_run::value::Value;

const DEPTH: usize = 200_000;

#[test]
fn a_deep_value_is_named_and_shown() {
    let mut value = Value::Fn(0);
    for _ in 0..DEPTH {
        value = Value::list(vec![value]);
    }
    let name = type_name(&value);
    assert!(name.starts_with("List<List<") && name.contains("<Fn>") && name.ends_with(">>"));
    assert_eq!(name.len(), DEPTH * 6 + 2);
    assert!(shown(&value).truncated);
}

#[test]
fn the_name_of_a_container_names_its_parts() {
    let named = SumTy::Named { module: "m".into(), name: "Way".into() };
    let record = Value::record(vec![
        ("a", Value::list(vec![Value::int(1), Value::int(2)])),
        ("b", Value::list(vec![])),
        ("c", Value::set(vec![Value::text("x")])),
        ("d", Value::record(vec![])),
        ("e", Value::map(vec![(Value::int(1), Value::Unit)])),
        ("f", Value::sum(SumTy::Partial, "total", vec![Value::record(vec![("g", Value::Bool(true))])])),
        ("h", Value::sum(named, "By", vec![Value::int(1)])),
    ]);
    assert_eq!(
        type_name(&record),
        "record { a: List<Int>, b: List<_>, c: Set<Text>, d: record {  }, e: Map, f: Partial<record { g: Bool }>, h: m.Way }"
    );
}
