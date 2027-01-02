//! What the window reads of the solver's reference (`reference.word`). The row that keeps it has its tests in the command layer.

use super::*;

/// The reading has the word as a row takes it, tells none from the identity, and takes no argument.
#[test]
fn the_window_reads_the_reference() {
    let mut solve = Solve::new();
    let kept = bare("reference.word");
    assert_eq!(get(&solve.value(&kept), "value.reference"), &Value::Null);
    let none = json::object([("recipe", Value::Array(Vec::new()))]);
    for word in [json::object([("text", text("word[+7, -9]"))]), none.clone()] {
        solve.run("reference.set", json::object([("word", word)]));
        let before = stood(&solve);
        let told = get(&solve.value(&kept), "value.reference").clone();
        assert_eq!(get(&told, "refusal"), &Value::Null);
        assert_eq!(stood(&solve), before, "a reading changed something");
        // What is read is what the row takes.
        solve.run("reference.set", json::object([("word", get(&told, "word").clone())]));
        assert_eq!(get(&solve.value(&kept), "value.reference"), &told);
    }
    assert_eq!(get(&solve.value(&kept), "value.reference.word"), &none);
    let more = json::object([("limit", number(1)), ("read", text("reference.word"))]).canonical();
    assert!(answer(&mut solve.layer, beside(&solve.effects, &solve.names), &more).is_err());
}
