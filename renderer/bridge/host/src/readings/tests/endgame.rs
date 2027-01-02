//! What the window reads of the last buffer (`endgame.*`). The constructions have their own tests in the command layer.

use super::*;

fn asked<const N: usize>(read: &str, fields: [(&str, Value); N]) -> Value {
    let Value::Object(mut request) = json::object(fields) else { panic!("a request is an object") };
    request.insert("read".into(), text(read));
    Value::Object(request)
}

/// The elements at a position, the turns of a construction in pages and the kept values, as the module says. What is
/// wrong is refused, and nothing that is read changes the solve.
#[test]
fn the_window_reads_the_last_buffer() {
    let mut solve = Solve::new();
    let family = || ("family", text("transfer"));
    let (position, orbits) = (4242i64, solve.layer.kernel().position_orbits());
    let orbit = orbits[position as usize];
    let choices = solve.value(&asked("endgame.choices", [family(), ("position", number(4242))]));
    assert_eq!(get(&choices, "value.orbit").as_i64(), Some(orbit.into()));
    let q = rows(&choices, "value.elements").last().unwrap().clone();
    let parameters = json::object([("q", q), ("x", Value::Int(position))]);

    let word = |after: i64| {
        asked(
            "endgame.word",
            [family(), ("parameters", parameters.clone()), ("limit", number(50)), ("after", Value::Int(after))],
        )
    };
    let (mut after, mut turns) = (Some(0), 0);
    while let Some(from) = after {
        let page = solve.value(&word(from));
        turns += rows(&page, "value.letters").len() as i64;
        assert_eq!(get(&page, "value.next").as_i64().unwrap_or(turns), turns);
        after = get(&page, "value.next").as_i64();
        if after.is_none() {
            assert_eq!(get(&page, "value.turns").as_i64(), Some(turns));
        }
    }

    let values = bare("endgame.values");
    assert_eq!(rows(&solve.value(&values), "value.values"), []);
    let own = json::object([family(), ("parameters", parameters.clone())]);
    solve.run("endgame.configure", own.clone());
    let before = stood(&solve);
    assert_eq!(rows(&solve.value(&values), "value.values"), [own]);
    solve.refused(&word(turns), code::ARGUMENT_FORM);
    solve.refused(&asked("endgame.choices", [family(), ("position", Value::Int(-1))]), code::NAMED_OBJECT_INVALID);
    assert_eq!(stood(&solve), before, "a reading changed something");
}
