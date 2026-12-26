//! The ways to a place that the solver names (ADR-D01.68; K2, draft): the row `setup.search`, and the reading of its list.
//! The solver starts every search and picks the way; the program chooses, ranks, marks and leaves out none.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "setup.rows", "for"}` | `{"rows": [{"row", "word", "letters"}], "position", "count", "table"}` or `{"why"}` |
//!
//! - `for` is `target` or `wanted`, as in the row. The list is there only after the solver pressed `setup.search` for it,
//!   and only while the same place is named: `why` is a sentence that says what is missing, or to press again.
//! - `row` is what `setup.row.use` takes. `word` has the letters of the way, which become Cleanup, and `letters` is their
//!   number; Prepare is the way undone. The rows are all that the table has for the position, `count` of them, in the
//!   table's own order, which is not one of merit.
//! - `table` is what the list covers (J-7): `{"family", "orbit", "base", "buffers", "longest", "covers"}`, the table that
//!   was read, the position and the two buffers that the macro in Core must cycle for these ways, how many turns a way of
//!   the table has at most, and a sentence that says it. No answer says "shortest".
//!
//! The search and the reading ask the kernel at once ([`CommandLayer::setup_ways`]); nothing is loaded and nothing waits.

use c600_command::{code, CommandLayer, Error, Receipt, Status, Store};
use c600_kernel::json::{self, Value};

use crate::turns::Turns;

const SEARCH: &str = "setup.search";

/// The turns of the longest way in the table, over all orbits.
const LONGEST: i64 = 20;

/// What the session keeps of its searches: the last one that the solver pressed.
#[derive(Clone, Default)]
pub(crate) struct Setups(Option<Search>);

#[derive(Clone)]
struct Search {
    named: String,
    /// The position, and the two buffers that its ways keep.
    place: (i64, [i64; 2]),
    base: i64,
}

/// Carries out a row of this file. None leaves the row to the layer.
///
/// The layer takes a search only with the place that is named at this press, so that no press counts whose list nobody
/// shows. A press for no place goes on as it came, and the layer refuses it with the reason.
pub(crate) fn invoke(turns: &mut Turns, row: &str, args: &Value) -> Option<Result<Receipt, String>> {
    if row != SEARCH {
        return None;
    }
    // The place is found here and nowhere else: one that came with the press is not taken.
    let Some(named) = args.get("for").and_then(Value::as_str) else {
        return Some(turns.invoke(row, json::object([("for", Value::Null)])));
    };
    let found = match turns.layer() {
        Ok(layer) => layer.setup_place(named).and_then(|place| Ok((place, layer.setup_base(&place)?))),
        Err(error) => return Some(Err(error)),
    };
    let Ok((place, base)) = found else { return Some(turns.invoke(row, args.clone())) };
    let asked = [("named", Value::String(named.to_owned())), ("position", Value::Int(place.position))];
    let receipt = turns.invoke(row, json::object([("for", json::object(asked))]));
    if receipt.as_ref().is_ok_and(|receipt| matches!(receipt.status, Status::Completed(_))) {
        let place = (place.position, place.buffers);
        turns.services().setups = Setups(Some(Search { named: named.to_owned(), place, base }));
    }
    Some(receipt)
}

pub(crate) fn rows<S: Store>(kept: &Setups, layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let named = asked.as_object().filter(|fields| fields.len() == 1).and_then(|fields| fields.get("for")?.as_str());
    let named = named.filter(|named| matches!(*named, "target" | "wanted"));
    let named = named.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "the ways are for `target` or for `wanted`"))?;
    let why = |words: String| Ok(json::object([("why", Value::String(words))]));
    let place = match layer.setup_place(named) {
        Ok(place) => place,
        Err(error) => return why(error.detail),
    };
    let search = match kept.0.as_ref().filter(|search| search.named == named) {
        Some(search) if search.place == (place.position, place.buffers) => search,
        Some(_) => return why("you name another place or other buffers now, so press the search again".to_owned()),
        None => return why("press the search to see the ways".to_owned()),
    };
    let int = |n: usize| Value::Int(n as i64);
    let list = |numbers: &[i64]| Value::Array(numbers.iter().copied().map(Value::Int).collect());
    let ways = layer.setup_ways(&place)?.into_iter().map(|way| {
        let row = [
            ("for", Value::String(named.to_owned())),
            ("node", Value::Int(way.node)),
            ("orbit", Value::Int(place.orbit)),
            ("position", Value::Int(place.position)),
        ];
        json::object([("row", json::object(row)), ("letters", int(way.word.len())), ("word", list(&way.word))])
    });
    let ways: Vec<Value> = ways.collect();
    let covers = format!(
        "every way to this position in the program's table for orbit {}: up to {LONGEST} turns, none of which moves a \
         buffer, in the table's order. Other words exist, and some may be shorter.",
        place.orbit
    );
    let table = [
        ("family", Value::String("execution_tree".to_owned())),
        ("orbit", Value::Int(place.orbit)),
        ("base", Value::Int(search.base)),
        ("buffers", list(&place.buffers)),
        ("longest", Value::Int(LONGEST)),
        ("covers", Value::String(covers)),
    ];
    Ok(json::object([
        ("count", int(ways.len())),
        ("position", Value::Int(place.position)),
        ("rows", Value::Array(ways)),
        ("table", json::object(table)),
    ]))
}
