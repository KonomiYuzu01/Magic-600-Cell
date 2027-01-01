//! What the window reads of the layers of locks (`solve.locks`). The rows and the judge have their own tests in the command
//! layer.

use super::*;

fn asked<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let Value::Object(mut request) = json::object(fields) else { panic!("a request is an object") };
    request.insert("read".into(), text("solve.locks"));
    Value::Object(request)
}

/// The answer has the form that the module says, with the layers in the order of their numbers and then the orbits that
/// are locked by themselves, and a refusal and a preview name the same layer. A reading changes nothing.
#[test]
fn the_window_reads_the_layers_of_locks() {
    let mut solve = Solve::new();
    solve.protect(&[30, 5]);
    let holds = |places: &[i64]| {
        json::object([
            ("places", letters(places)),
            ("pieces", letters(&[])),
            ("groups", letters(&[])),
            ("orbits", letters(&[])),
        ])
    };
    let every: Vec<i64> = (0..4096).collect();
    for (name, places, on) in [("Cross", &every[..], true), ("Later", &[812], false)] {
        let args = [("name", text(name)), ("holds", holds(places)), ("on", Value::Bool(on))];
        solve.run("protection.layer.save", json::object(args));
    }
    let before = solve.layer.revision().clone();
    let answer = solve.value(&asked([]));
    let names: Vec<&str> =
        rows(&answer, "value.layers").iter().map(|layer| get(layer, "name").as_str().unwrap()).collect();
    assert_eq!(names, ["Cross", "Later", "O05", "O30"]);
    let first = &rows(&answer, "value.layers")[0];
    assert_eq!((get(first, "places"), get(first, "unjudged")), (&number(4096), &Value::Null));
    let reference = json::object([("record", text("lock/1")), ("version", number(1))]);
    assert_eq!(get(first, "layer"), &reference);

    let one = solve.value(&asked([("layer", reference.clone()), ("slots", Value::Bool(true))]));
    let slots: Vec<i64> = rows(&one, "value.slots").iter().map(|slot| slot.as_i64().unwrap()).collect();
    assert_eq!((get(&one, "value.holds"), get(first, "slots")), (&holds(&every), &number(slots.len() as u64)));
    assert!(slots.windows(2).all(|pair| pair[0] < pair[1]));
    let bare = solve.value(&asked([("layer", reference.clone())]));
    assert_eq!(get(&bare, "value.slots"), &Value::Null);

    let old = json::object([("record", text("lock/1")), ("version", number(2))]);
    solve.refused(&asked([("layer", old)]), c600_command::code::REVISION_GONE);
    for bad in [("layer", text("lock/1")), ("slots", Value::Bool(true)), ("more", number(1))] {
        solve.refused(&asked([bad]), c600_command::code::ARGUMENT_FORM);
    }
    assert_eq!(solve.layer.revision(), &before);

    let turn =
        solve.shell.invoke(&mut solve.layer, "operation.preview", json::object([("draft", recipe(&[1]))])).unwrap();
    let Status::Running(id) = turn.status else { panic!("no preview") };
    solve.layer.run_jobs();
    solve.frames.present(&mut solve.shell, &mut solve.layer, id).unwrap();
    let effect = solve.layer.preview().unwrap().effect_json();
    let refused = solve.shell.invoke(&mut solve.layer, "operation.execute", json::object([("preview", number(id))]));
    let told = refused.unwrap().to_json();
    assert_eq!(rows(&told, "status.error.touched"), rows(&effect, "touched"));
    assert_eq!(get(&rows(&effect, "touched")[0], "layer"), &reference);
}
