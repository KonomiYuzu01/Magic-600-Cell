//! The ledger of the changes from one orbit to the next: one line for each change, with what line 4 counted for it and between which
//! places. It decides nothing.
use super::*;

/// What names an orbit beside the work orbit: the records of the Target and of the two buffers, and the field with the piece whose orbit
/// it is. A position has the number of the piece that is at home there.
const PLACES: [(&str, &str); 3] = [("solving/target", "piece"), ("solving/buffer/a", "position"), ("solving/buffer/b", "position")];

const FIELDS: [&str; 11] = ["begun_before", "decisions", "finished_by", "inputs", "locks", "missing", "named_by", "next", "orbit", "preview", "rows_lost"];

fn by(entry: &Value) -> Value {
    object(["number", "row"].map(|key| (key, entry.get(key).cloned().unwrap_or(Value::Null))))
}

fn of(orbit: usize) -> Value {
    int(orbit as u64)
}

fn known(number: Option<u64>) -> Value {
    number.map_or(Value::Null, int)
}

/// The last action that the stream has before a preview that came after the action `from`.
fn before<'a>(unit: &Unit<'a>, record: &Record, from: &'a Value, preview: &Preview) -> &'a Value {
    let later = unit.entries().skip_while(|e| e.get("number") != from.get("number"));
    let placed = later.filter_map(|e| record.action(e).ok().and_then(|(launch, action, _)| Some((e, (launch, n(action, "at").ok()?)))));
    placed.take_while(|(_, place)| *place < (preview.launch, preview.at)).last().map_or(from, |(e, _)| e)
}

/// The first of the `open` orbits that the solver had named when the action `until` was done, and the action that named it: the work orbit,
/// or else that of the Target or of a buffer.
fn named<'a>(unit: &Unit<'a>, model: &Model, until: &Value, open: &[usize]) -> Option<(usize, &'a Value)> {
    let mut stand: [Option<(i64, &Value)>; 4] = [None; 4];
    for e in unit.entries() {
        // A new solve begins without a name. An undo back into the one before it gives the program its names again, and here none.
        let origin = e.get("origin").and_then(|origin| s(origin, "kind").ok());
        if is(e, "reset") || matches!(origin, Some("scramble" | "import")) { stand = [None; 4] }
        if let Some(orbit) = e.get("work_orbit") { stand[0] = orbit.as_i64().map(|orbit| (orbit, e)) }
        for (at, (name, key)) in (1..).zip(PLACES) {
            let Some(written) = e.get("records").and_then(|records| records.get(name)) else { continue };
            stand[at] = written.get("value").and_then(|value| value.get(key)?.as_i64()).map(|piece| (piece, e));
        }
        if e.get("number") == until.get("number") { break }
    }
    let orbit = |(at, stands): (usize, Option<(i64, &'a Value)>)| {
        let (number, entry) = stands?;
        Some((if at == 0 { usize::try_from(number).ok()? } else { model.orbit(number)? }, entry))
    };
    stand.into_iter().enumerate().filter_map(orbit).find(|(orbit, _)| open.contains(orbit))
}

/// The orbits of the bar in the order in which they were finished, and one line for each change from one of them to the next. A change
/// that did not happen has its reason under `missing`.
pub(super) fn lines(unit: &Unit, model: &Model, record: &Record, commits: &[Commit], walk: Option<&Walk>, ends: &BTreeMap<usize, u64>, passed: &[Passage]) -> Value {
    let mut order: Vec<(u64, usize)> = ends.iter().map(|(&orbit, &end)| (end, orbit)).collect();
    order.sort_unstable();
    let finished = order.iter().filter(|(end, _)| *end != u64::MAX).count();
    let rows = order.windows(2).zip(1..).map(|(pair, change)| {
        let [(end, orbit), (after, next)] = *pair else { unreachable!() };
        let mut line = object(FIELDS.map(|field| (field, Value::Null)));
        let mut set = |field: &str, value: Value| { if let Value::Object(line) = &mut line { line.insert(field.to_owned(), value); } };
        set("change", int(change));
        let missing = (|| {
            if end == u64::MAX { return Some(format!("only {finished} of {} orbits were finished", order.len())) }
            set("orbit", of(orbit));
            if end <= unit.prepared { return Some("the orbit was right before the solver's first action".to_owned()) }
            let Some(entry) = unit.entries().find(|e| n(e, "number") == Ok(end)) else { return Some(format!("nothing is known of action {end}")) };
            set("finished_by", by(entry));
            set("locks", entry.get("orbits").cloned().unwrap_or(Value::Null));
            if after == end {
                set("next", of(next));
                return Some(format!("action {end} finished the next orbit too"));
            }
            let Some(passage) = passed.iter().find(|passage| passage.commit.number == end) else {
                return Some(format!("action {end} is no commit, so nobody counted the inputs behind it"));
            };
            set("begun_before", Value::Bool(passage.begun));
            let Some(preview) = &passage.preview else { return Some(format!("no preview is known after commit {end}")) };
            let last = before(unit, record, entry, preview);
            // The commit that took this preview. A practice copy has its own ones.
            let took = commits.iter().find(|commit| {
                commit.act.as_ref().is_ok_and(|act| record.preview(act).is_ok_and(|row| std::ptr::eq(row, preview.row)))
            });
            set("preview", object([
                ("commit", known(took.map(|commit| commit.number))),
                ("id", preview.row.get("id").cloned().unwrap_or(Value::Null)),
                ("input", known(preview.input)),
                ("launch", preview.row.get("launch").cloned().unwrap_or(Value::Null)),
                ("locks", last.get("orbits").cloned().unwrap_or(Value::Null)),
            ]));
            set("rows_lost", Value::Bool(passage.hidden));
            set("decisions", known(passage.effort.map(|effort| effort[0])));
            set("inputs", known(passage.effort.map(|effort| effort[1])));
            let open: Vec<usize> = order.iter().filter(|(other, _)| *other > end).map(|&(_, orbit)| orbit).collect();
            let work = || {
                let (commit, work) = took.and_then(|commit| Some((commit, walk?.work(commit.number)?)))?;
                let factor = open.iter().find(|orbit| work.factors.iter().any(|step| step.contains(orbit)));
                let home = || open.iter().find(|orbit| work.home.get(orbit).is_some_and(|&home| home > CHANCE));
                Some((*factor.or_else(home)?, commit.entry))
            };
            let Some((next, entry)) = named(unit, model, last, &open).or_else(work) else {
                return Some("nothing names the orbit of the next preview".to_owned());
            };
            set("next", of(next));
            set("named_by", by(entry));
            None
        })();
        if let Some(why) = missing { set("missing", text(&why)) }
        line
    });
    Value::Array(rows.collect())
}
