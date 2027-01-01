//! M5 and M11. Four facts of these tasks have rows of their own (`located`, `counted`, `help`, `density`; the README has their fields). In a
//! stream without such a row its lines are `Unprovable`.
use super::*;
use c600_kernel::{Derivation, LayerMembers, Snapshot};
use m1::{
    by_press, by_solver, is, launch,
    library::{get, list, verdict, Proof},
    n, one, opening, s, Check,
    Outcome::{self, *},
    Picture,
};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What the host told in each opening of the solve, by its epoch and in the order of the record.
type Openings = Vec<(Value, Rc<Vec<Value>>)>;

/// The brief's "cell 1" is the cell that the window names C1.
const CELL_ONE: u64 = 0;
const SECOND: u64 = 2;

const M5_OPEN: [&str; 6] = [
    "no row tells in which views an object was located",
    "the states of the turns do not follow from the kernel's model",
    "no row tells the places and counts that the filter had",
    "the record does not say what was counted after the load",
    "", // It says itself what is missing.
    "a command and its actions do not join",
];
const M11_OPEN: [&str; 4] = [
    "no row tells whose help was open",
    "no row tells which density a layout step brought",
    "the launch that showed an earlier state is not proven whole",
    "the move history at the start or at the end is not in the replay",
];

/// The verdict by line, and in plain words what each line without one is missing.
pub struct Found {
    pub outcome: Outcome,
    pub lines: Vec<Outcome>,
    pub open: Vec<String>,
    /// M5: the kernel's place of Q at the end, and whether the layer has it. The statement has to say both.
    pub end: Option<(u64, bool)>,
}

impl Found {
    fn of(lines: Vec<Check<Outcome>>, open: &[&str]) -> Found {
        let lines: Vec<_> = lines.into_iter().map(|line| line.unwrap_or_else(|other| other)).collect();
        let unproven = lines.iter().zip(open).enumerate().filter(|(_, (line, _))| **line == Unprovable);
        let open = unproven.map(|(i, (_, why))| format!("line {}: {why}", i + 1)).collect();
        Found { outcome: worst(&lines), lines, open, end: None }
    }
}

fn worst(lines: &[Outcome]) -> Outcome {
    [Contradiction, Failed, Unprovable].into_iter().find(|bad| lines.contains(bad)).unwrap_or(Passed)
}

/// What one action wrote about a filter. The report of the replay leaves the content of such a record out.
#[derive(Clone, Debug)]
pub struct Filter {
    pub order: u64,
    pub definition: Value,
}

/// The definitions that `filter.apply`, `filter.save` and `filter.load` wrote. The replay has read the folder before.
pub fn filters(folder: &Path) -> Result<Vec<Filter>> {
    let mut journal = BufReader::new(File::open(folder.join("journal"))?);
    let mut found = Vec::new();
    while let Some(frame) = input::frame(&mut journal)? {
        let Some(tx) = frame.value.get("transaction") else { continue };
        if !matches!(string(tx, "row")?, "filter.apply" | "filter.save" | "filter.load") { continue }
        for write in history::writes(tx) {
            let name = string(field(write, "value")?, "object")?;
            ensure(digest(name), "the name of an object")?;
            let bytes = fs::read(folder.join("objects").join(name))?;
            ensure(sha256_hex(&bytes) == name, "an object with another content")?;
            let content = json::parse(&bytes).map_err(|_| bad("an object that does not read"))?;
            let payload = field(&content, "payload")?;
            let definition = payload.get("definition").unwrap_or(payload).clone();
            found.push(Filter { order: nat(tx, "order")?, definition });
        }
    }
    Ok(found)
}

/// The text of a filter that is one rule and nothing else.
fn text_of(definition: &Value) -> Option<&str> {
    let [rule] = definition.get("rules")?.as_array()? else { return None };
    let whole = is_text(definition, "kind", "query") && is_text(rule, "scope", "work");
    if whole { rule.get("text")?.as_str() } else { None }
}

fn layer(definition: &Value) -> Option<(u64, u64)> {
    let text = text_of(definition)?.replace(' ', "");
    let (cell, layer) = text.strip_prefix("layer(C")?.strip_suffix(')')?.split_once(",L")?;
    Some((cell.parse::<u64>().ok()?.checked_sub(1)?, layer.parse().ok()?))
}

fn is_text(v: &Value, key: &str, wanted: &str) -> bool {
    v.get(key).and_then(Value::as_str) == Some(wanted)
}

/// One action of the solver's part, with the command that made it. `own` are the rows of the opening in which it stands.
struct Step<'a> {
    entry: &'a Value,
    number: u64,
    route: Value,
    at: u64,
    own: Rc<Vec<Value>>,
}

impl Step<'_> {
    fn row(&self, name: &str) -> bool {
        is_text(self.entry, "row", name)
    }
    fn after(&self) -> Option<&Value> {
        self.entry.get("after")
    }
    fn pressed(&self, driver: &[Value]) -> Check<bool> {
        by_solver(&self.route, &self.own, driver)
    }
}

/// A practice copy beside the solve has epochs of its own.
fn openings(entries: &[Value], rows: &[Value]) -> Check<Openings> {
    let epochs: BTreeSet<_> = entries.iter().filter_map(|e| Some(e.get("epoch")?.canonical())).collect();
    let mine = |r: &&Value| is(r, "opening") && r.get("epoch").is_some_and(|epoch| epochs.contains(&epoch.canonical()));
    rows.iter().filter(mine).map(|r| Ok((get(r, "epoch")?.clone(), Rc::new(within(rows, get(r, "epoch")?)?)))).collect()
}

fn within(rows: &[Value], epoch: &Value) -> Check<Vec<Value>> {
    let opened = one(rows.iter().filter(|r| is(r, "opening") && r.get("epoch") == Some(epoch)))?;
    let host: Vec<_> = launch(rows, n(opened, "launch")?).into_iter().filter(|r| s(r, "from") == Ok("host")).collect();
    let closed = one(host.iter().filter(|r| is(r, "closing") && r.get("opening") == opened.get("opening")))?;
    let span = n(opened, "seq")?..=n(closed, "seq")?;
    Ok(host.into_iter().filter(|r| n(r, "seq").is_ok_and(|seq| span.contains(&seq))).collect())
}

/// The dispatch of the command that did `work`: itself, or the one from which the job went on.
fn route<'a>(own: &'a [Value], work: &Value) -> Check<&'a Value> {
    let begun = |kind: &'static str, key: &'static str, value: &Value| {
        one(own.iter().filter(|r| is(r, "begin") && s(r, "work") == Ok(kind) && r.get(key) == Some(value)))
    };
    let mut id = get(work, "id")?;
    if s(work, "work")? == "job" {
        id = get(begun("dispatch", "command", get(begun("job", "id", id)?, "command")?)?, "id")?;
    }
    one(own.iter().filter(|r| is(r, "dispatch") && r.get("id") == Some(id)))
}

fn steps<'a>(entries: &'a [Value], openings: &Openings, prepared: u64) -> Check<Vec<Step<'a>>> {
    let mut found = Vec::new();
    for entry in entries.iter().filter(|e| n(e, "number").is_ok_and(|number| number > prepared)) {
        let number = n(entry, "number")?;
        let own = openings.iter().find(|(epoch, _)| Some(epoch) == entry.get("epoch")).ok_or(Unprovable)?.1.clone();
        let action = one(own.iter().filter(|r| is(r, "action") && n(r, "order") == Ok(number)))?;
        let route = route(&own, action)?.clone();
        if s(&route, "row")? != sha256_hex(s(entry, "row")?.as_bytes()) || action.get("state") != entry.get("after") {
            return Err(Contradiction);
        }
        found.push(Step { entry, number, route, at: n(action, "seq")?, own });
    }
    Ok(found)
}

/// Whether one of them holds. One of which nobody knows leaves it open only where no other holds.
fn any(mut all: impl Iterator<Item = Check<bool>>) -> Check<bool> {
    let mut open = Ok(false);
    match all.find_map(|one| match one { Ok(false) => None, Err(why) => { open = Err(why); None } sure => Some(sure) }) {
        Some(sure) => sure,
        None => open,
    }
}

/// Where `piece` is in each state of the solve, by the kernel's own model from the solved state on.
fn places(kernel: &Kernel, entries: &[Value], piece: u64) -> Check<BTreeMap<String, u64>> {
    let place = |state: &Snapshot| {
        let found = kernel.positions(state, &[piece as i64]).ok().and_then(|rows| rows.first()?.position);
        found.map(|place| place as u64).ok_or(Unprovable)
    };
    let free = kernel.protected_set(&[]).map_err(|_| Unprovable)?;
    let solved = kernel.solved();
    let mut found = BTreeMap::from([(solved.digest().to_owned(), place(&solved)?)]);
    let mut states = BTreeMap::from([(solved.digest().to_owned(), solved)]);
    for entry in entries.iter().filter(|e| e.get("number").is_some()) {
        let after = s(entry, "after")?;
        if states.contains_key(after) { continue }
        let letters = list(entry, "steps")?.iter().map(|m| m.as_i64().ok_or(Unprovable)).collect::<Check<Vec<_>>>()?;
        let word = kernel.word(&letters).map_err(|_| Unprovable)?;
        let before = states.get(s(entry, "before")?).ok_or(Unprovable)?;
        let Ok(Derivation::Derived(derived)) = kernel.derive(before, &word, &free) else { return Err(Unprovable) };
        if derived.state.digest() != after { return Err(Unprovable) }
        found.insert(after.to_owned(), place(&derived.state)?);
        states.insert(after.to_owned(), derived.state);
    }
    Ok(found)
}

/// Whether the solver made the commit behind `route`. The code editor takes the key of its own commit, so that row names no press.
fn commits(route: &Value, rows: &[Value], driver: &[Value]) -> Check<bool> {
    if by_press(route) { return by_solver(route, rows, driver) }
    if s(route, "row")? != sha256_hex(b"operation.execute") { return Ok(false) }
    let (id, at) = (n(route, "launch")?, n(route, "at")?);
    let times = |rows: &[Value], kind| launch(rows, id).iter().filter(|r| is(r, kind)).map(|r| n(r, "at")).collect::<Check<Vec<_>>>();
    let looked = times(driver, "look")?.into_iter().filter(|&look| look <= at).max().unwrap_or(0);
    let presses = launch(driver, id);
    match m1::taken(presses.iter().filter(|r| is(r, "press")), presses.iter().filter(|r| is(r, "pressed")), &times(rows, "press")?, looked, at) {
        Err(Failed) => Ok(false),
        found => found.map(|_| true),
    }
}

struct M5<'a> {
    rows: &'a [Value],
    driver: &'a [Value],
    kernel: Kernel,
    entries: &'a [Value],
    openings: Openings,
    steps: Vec<Step<'a>>,
    filters: &'a [Filter],
    piece: u64,
    places: Check<BTreeMap<String, u64>>,
}

/// `named` are the operands of the start, `finished` whether the solver ended the unit, and `statement` what `statements.py` read there.
#[allow(clippy::too_many_arguments)]
pub fn m5(
    report: &Value, rows: &[Value], driver: &[Value], filters: &[Filter], prepared: u64, named: &Value, finished: bool, statement: &Value,
) -> Found {
    let read = || -> Check<M5> {
        let kernel = Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).map_err(|_| Unprovable)?;
        let (entries, piece) = (list(report, "entries")?, n(named, "Q")?);
        let (places, openings) = (places(&kernel, entries, piece), openings(entries, rows)?);
        Ok(M5 { rows, driver, steps: steps(entries, &openings, prepared)?, kernel, entries, openings, filters, piece, places })
    };
    let unit = match read() {
        Ok(unit) => unit,
        Err(why) => {
            let open = ["the start names no piece Q, or the record of the unit does not join with its solve"; 6];
            return Found::of(vec![Err(why); 6], &open);
        }
    };
    let (told, open) = unit.told(finished, statement);
    let mut why = M5_OPEN;
    why[4] = &open;
    let lines = vec![unit.located(), unit.moved(), unit.counts(), unit.again(), told, unit.written()];
    Found { end: unit.end().ok().map(|(_, place, inside)| (place, inside)), ..Found::of(lines, &why) }
}

/// The name of a place as the program writes it, for the table that the statement is read with. No verdict rests on it.
pub fn name(place: u64) -> Option<String> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let (kernel, exact) = (Kernel::load(&assets).ok()?, c600_jumble::Context::load(&assets).ok()?);
    let names = c600_names::Names::new(kernel.into(), exact.into()).ok()?;
    names.typed(c600_names::Object::Position(usize::try_from(place).ok()?))
}

impl M5<'_> {
    fn places(&self) -> Check<&BTreeMap<String, u64>> {
        self.places.as_ref().map_err(|why| *why)
    }

    fn told_rows(&self, kind: &'static str) -> Check<Vec<&Value>> {
        let found: Vec<_> = self.openings.iter().flat_map(|(_, own)| own.iter()).filter(|r| is(r, kind)).collect();
        if found.is_empty() { Err(Unprovable) } else { Ok(found) }
    }

    /// Whether the views in which the solver saw the piece at its place, in `state` or in any state, are those that are `wanted`. Bit 0
    /// of `look` is Global and bit 1 is Local.
    fn views(&self, state: Option<&str>, wanted: impl Fn(u64) -> bool) -> Check<bool> {
        let (mut views, mut open) = (0, Ok(false));
        for row in self.told_rows("located")? {
            let at = s(row, "state")?;
            let right = n(row, "id")? == self.piece && self.places()?.get(at) == Some(&n(row, "order")?);
            if !right || state.is_some_and(|state| state != at) { continue }
            match by_solver(row, self.rows, self.driver) {
                Ok(true) => views |= n(row, "look")? & 3,
                Ok(false) => (),
                Err(why) => open = Err(why),
            }
        }
        if wanted(views) { Ok(true) } else { open }
    }

    fn located(&self) -> Check<Outcome> {
        self.views(None, |views| views == 3).map(verdict)
    }

    /// Whether the solver turned one cell, once. The letters 2c + 1 and 2c + 2 turn the cell c, and every word of the two is one of its turns.
    fn turn(&self, step: &Step) -> Check<bool> {
        if !is(step.entry, "turn") && !is(step.entry, "word") { return Ok(false) }
        let letters = list(step.entry, "steps")?;
        let cells: BTreeSet<_> = letters.iter().filter_map(|m| Some((m.as_i64()?.unsigned_abs().checked_sub(1)?) / 2)).collect();
        let changed = step.entry.get("before") != step.after();
        Ok(changed && cells.len() == 1 && commits(&step.route, self.rows, self.driver)?)
    }

    fn moves(&self, step: &Step) -> Check<bool> {
        // A state that nobody can place is no other place than one that is known.
        let at = |key: &str| self.places()?.get(s(step.entry, key)?).ok_or(Unprovable);
        Ok(self.turn(step)? && at("before")? != at("after")?)
    }

    fn moved(&self) -> Check<Outcome> {
        for step in &self.steps {
            if self.moves(step)? { return Ok(Passed) }
        }
        Ok(Failed)
    }

    fn definition(&self, step: &Step, row: &str) -> Option<&Value> {
        self.filters.iter().find(|f| step.row(row) && f.order == step.number).map(|f| &f.definition)
    }

    fn applied(&self) -> impl Iterator<Item = &Value> {
        self.steps.iter().filter_map(|step| self.definition(step, "filter.apply"))
    }

    fn layer(&self) -> Check<LayerMembers> {
        self.kernel.layer_members(CELL_ONE as i64, SECOND as i64).map_err(|_| Unprovable)
    }

    fn counts(&self) -> Check<Outcome> {
        let right = self.applied().filter(|filter| layer(filter) == Some((CELL_ONE, SECOND)));
        let asked: BTreeSet<_> = right.map(|filter| sha256_hex(filter.canonical().as_bytes())).collect();
        if asked.is_empty() {
            // Another text can stand for the same places.
            let other = |filter: &Value| layer(filter).is_none() && text_of(filter) != Some("all");
            return if self.applied().any(other) { Err(Unprovable) } else { Ok(Failed) };
        }
        let own = self.layer()?;
        let places = Value::Array(own.pieces.iter().map(|&place| int(place as u64)).collect());
        let mut told = false;
        for row in self.told_rows("counted")? {
            if !asked.contains(s(row, "row")?) { continue }
            let same = n(row, "rows")? == own.pieces.len() as u64 && n(row, "events")? == own.slots.len() as u64;
            if !same || s(row, "last")? != sha256_hex(places.canonical().as_bytes()) { return Ok(Failed) }
            told = true;
        }
        if told { Ok(Passed) } else { Err(Unprovable) }
    }

    fn again(&self) -> Check<Outcome> {
        let mut turns = Vec::new();
        for step in &self.steps {
            if self.turn(step)? { turns.push(step) }
        }
        // Without a turn that moved the piece, the line still stands for the turn that there was.
        if turns.iter().any(|step| self.moves(step) == Ok(true)) { turns.retain(|step| self.moves(step) == Ok(true)) }
        let mut found = Ok(Failed);
        for load in &self.steps {
            let Some(filter) = self.definition(load, "filter.load") else { continue };
            let saved = |step: &&Step| self.definition(step, "filter.save") == Some(filter) && step.after() != load.after();
            let before = |save: &&Step| turns.iter().any(|t| save.number < t.number && t.number < load.number);
            let kept = any(self.steps.iter().filter(saved).filter(before).map(|save| save.pressed(self.driver)));
            match kept.and_then(|kept| Ok(kept && load.pressed(self.driver)?)) {
                Ok(true) => (),
                Ok(false) => continue,
                Err(why) => { found = Err(why); continue }
            }
            match self.counted(load, filter) {
                Ok(Passed) => return Ok(Passed),
                Ok(_) => (),
                Err(why) => found = Err(why),
            }
        }
        found
    }

    /// Whether the loaded filter was counted in the state in which it was loaded, also after the solve was closed and opened again there.
    /// The window counts it by itself right after the load, and `filter.apply` takes only a filter whose count is of the present state.
    fn counted(&self, load: &Step, filter: &Value) -> Check<Outcome> {
        let stands = |step: &&Step| step.after() == load.after();
        let mut later = self.steps.iter().filter(|step| step.number > load.number).take_while(stands);
        if later.any(|step| self.definition(step, "filter.apply") == Some(filter)) { return Ok(Passed) }
        let opened = self.openings.iter().skip_while(|(_, own)| !Rc::ptr_eq(own, &load.own)).flat_map(|(_, own)| own.iter());
        let after = opened.skip_while(|r| !is(r, "action") || n(r, "seq") != Ok(load.at)).skip(1);
        let rest: Vec<_> = after.take_while(|r| !is(r, "action") || r.get("state") == load.after()).collect();
        let digest = sha256_hex(filter.canonical().as_bytes());
        if rest.iter().any(|r| is(r, "counted") && s(r, "row") == Ok(&digest) && r.get("state") == load.after()) { return Ok(Passed) }
        let preview = sha256_hex(b"filter.preview");
        let sent: Vec<_> = rest.iter().filter(|r| is(r, "dispatch")).collect();
        let own = sent.first().filter(|r| s(r, "row") == Ok(&preview) && !by_press(r) && load.own.iter().any(|own| std::ptr::eq(own, ***r)));
        if let Some(sent) = own {
            let end = ended(&load.own, sent)?;
            if s(end, "fate")? == "completed" && rest.iter().any(|r| std::ptr::eq(*r, end)) { return Ok(Passed) }
        }
        // Another count can be of this filter or of another one.
        let other = sent.iter().skip(usize::from(own.is_some())).any(|r| s(r, "row") == Ok(&preview));
        if other { Err(Unprovable) } else { Ok(Failed) }
    }

    /// The state at the end, the place of Q there, and whether the layer has that place.
    fn end(&self) -> Check<(&str, u64, bool)> {
        let end = s(self.entries.last().ok_or(Unprovable)?, "after")?;
        let place = *self.places()?.get(end).ok_or(Unprovable)?;
        Ok((end, place, self.layer()?.pieces.contains(&(place as usize))))
    }

    /// The finish statement, and what is missing if nobody can tell. An answer counts only if the screen had shown the place before.
    fn told(&self, finished: bool, statement: &Value) -> (Check<Outcome>, String) {
        if !finished { return (Ok(Failed), String::new()) }
        let (end, place, inside) = match self.end() {
            Ok(truth) => truth,
            Err(why) => return (Err(why), "nobody can say where the piece is".into()),
        };
        let items = [format!("place {place}"), format!("in the layer: {}", if inside { "yes" } else { "no" })];
        let shown = self.views(Some(end), |views| views != 0).map(verdict);
        let mut lines: Vec<_> = items.iter().map(|item| said(statement, item)).collect();
        let mut open = Vec::new();
        if lines.contains(&Unprovable) { open.push(format!("the statement was not read for \"{}\" and \"{}\"", items[0], items[1])) }
        if shown == Err(Unprovable) { open.push("no row tells that a view had shown the place before".into()) }
        lines.push(shown.unwrap_or_else(|why| why));
        (Ok(worst(&lines)), open.join(", and "))
    }

    /// Line 6. What only changes the picture writes no entry, and each command that writes makes one.
    fn written(&self) -> Check<Outcome> {
        let table = json::parse(include_bytes!("../../../docs/progress/1.0/command-table.json")).map_err(|_| Unprovable)?;
        let of = |key: &'static str, wanted: [&'static str; 2]| -> Check<BTreeSet<String>> {
            let rows = list(&table, "commands")?.iter().filter(|row| wanted.iter().any(|kind| is_text(row, key, kind)));
            rows.map(|row| Ok(sha256_hex(s(row, "id")?.as_bytes()))).collect()
        };
        let (display, writes) = (of("kind", ["view", "query"])?, of("undo", ["workspace", "layout"])?);
        let mut used = BTreeSet::new();
        for step in &self.steps {
            // A rollback is one command of many steps.
            let rollback = !matches!(step.entry.get("rollback"), None | Some(Value::Null));
            let first = used.insert((n(&step.route, "launch")?, n(&step.route, "id")?)) || rollback;
            if display.contains(s(&step.route, "row")?) || !first { return Ok(Failed) }
        }
        let made: BTreeSet<_> = self.steps.iter().filter_map(|step| s(&step.route, "row").ok()).collect();
        let written = |r: &&Value| is(r, "dispatch") && s(r, "row").is_ok_and(|row| writes.contains(row) || made.contains(row));
        for (_, own) in &self.openings {
            for route in own.iter().filter(written) {
                let done = matches!(s(ended(own, route)?, "fate")?, "completed" | "committed");
                if done && !used.contains(&(n(route, "launch")?, n(route, "id")?)) { return Ok(Failed) }
            }
        }
        if self.openings.is_empty() { Err(Unprovable) } else { Ok(Passed) }
    }
}

/// The end of a dispatch, or of the job that went on from it.
fn ended<'a>(own: &'a [Value], route: &Value) -> Check<&'a Value> {
    let find = |kind: &'static str, work: &'static str, key: &'static str, value: &Value| {
        one(own.iter().filter(|r| is(r, kind) && s(r, "work") == Ok(work) && r.get(key) == Some(value)))
    };
    let id = get(route, "id")?;
    let end = find("end", "dispatch", "id", id)?;
    if s(end, "fate")? != "running" { return Ok(end) }
    let job = find("begin", "job", "command", get(find("begin", "dispatch", "id", id)?, "command")?)?;
    find("end", "job", "id", get(job, "id")?)
}

/// What the reader of the statement says of one item. The name of the item holds the fact, so a table made for another fact proves nothing.
fn said(statement: &Value, item: &str) -> Outcome {
    let mut found = statement.as_array().into_iter().flatten().filter(|r| is_text(r, "item", item));
    match (found.next().and_then(|r| r.get("verdict")?.as_str()), found.next()) {
        (Some("said"), None) => Passed,
        (Some("said otherwise" | "not said"), None) => Failed,
        _ => Unprovable,
    }
}

pub fn m11(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture], prepared: u64, named: &Value) -> Found {
    let Ok(entries) = list(report, "entries") else { return Found::of(vec![Err(Unprovable); 4], &M11_OPEN) };
    let lines = vec![
        helped(rows, driver, named),
        denser(entries, rows, driver, prepared),
        beside(report, entries, rows, driver, pictures, prepared),
        unchanged(entries, prepared),
    ];
    Found::of(lines, &M11_OPEN)
}

fn helped(rows: &[Value], driver: &[Value], named: &Value) -> Check<Outcome> {
    let control = sha256_hex(s(named, "control")?.as_bytes());
    let mut told = rows.iter().filter(|r| is(r, "help")).peekable();
    told.peek().ok_or(Unprovable)?;
    any(told.filter(|r| s(r, "row") == Ok(&control)).map(|r| by_solver(r, rows, driver))).map(verdict)
}

/// The density at the end against the one at the start. 0 is the densest. Every change of it is stored as a change of
/// the layout, which is a step of the layout history in an older journal and stands in none in a new one.
fn denser(entries: &[Value], rows: &[Value], driver: &[Value], prepared: u64) -> Check<Outcome> {
    let mut own = entries.iter().filter(|e| n(e, "number").is_ok_and(|number| number > prepared));
    if !own.any(|e| is_text(e, "history", "layout") || is_text(e, "kind", "layout_change")) {
        return Ok(Failed);
    }
    let openings = openings(entries, rows)?;
    let told: Vec<_> = openings.iter().flat_map(|(_, own)| own.iter()).filter(|r| is(r, "density")).collect();
    let (first, last) = (told.first().ok_or(Unprovable)?, told.last().ok_or(Unprovable)?);
    if n(last, "now")? >= n(first, "was")? { return Ok(Failed) }
    let own = told.iter().map(|r| by_solver(r, rows, driver)).collect::<Vec<_>>();
    if own.contains(&Ok(false)) { return Ok(Failed) }
    own.into_iter().collect::<Check<Vec<_>>>().map(|_| Passed)
}

fn beside(report: &Value, entries: &[Value], rows: &[Value], driver: &[Value], pictures: &[Picture], prepared: u64) -> Check<Outcome> {
    // The host tells each earlier state that a pane of a frame shows, and nothing is lost from the stream here.
    if !rows.iter().any(|r| is(r, "past")) { return Ok(Failed) }
    let mut proof = Proof { prepared, start_order: prepared, histories: true, ..Proof::default() };
    let mut whole = Passed;
    for entry in entries {
        if let Ok(number) = n(entry, "number") { proof.prepared = number }
        if !is(entry, "epoch") || proof.prepared < prepared { continue }
        proof.epoch = n(entry, "epoch")?;
        let id = n(one(rows.iter().filter(|r| is(r, "opening") && r.get("epoch") == entry.get("epoch")))?, "launch")?;
        let found = opening(report, &launch(rows, id), &launch(driver, id), pictures, Ok(get(entry, "after")?), true, &mut [], Some(&mut proof));
        whole = worst(&[whole, found]);
    }
    let numbered = |number: u64| entries.iter().find(|e| n(e, "number") == Ok(number));
    let both = |(pane, handed, latest, live): &(Value, u64, u64, bool)| {
        let earlier = n(pane, "order").ok().and_then(numbered)?;
        let (now, last) = (numbered(*handed)?.get("after")?, numbered(*latest)?.get("after")?);
        let moved = s(earlier, "history") == Ok("moves") && earlier.get("after") == pane.get("state");
        Some(*live && moved && now == last && pane.get("state") != Some(now) && n(earlier, "number").is_ok_and(|number| number < *handed))
    };
    let views: Vec<_> = proof.views.iter().map(both).collect();
    match whole {
        Passed if views.contains(&Some(true)) => Ok(Passed),
        Passed if !views.is_empty() && !views.contains(&None) => Ok(Failed),
        Contradiction => Err(Contradiction),
        _ => Err(Unprovable),
    }
}

fn unchanged(entries: &[Value], prepared: u64) -> Check<Outcome> {
    let own = |e: &&Value| n(e, "number").is_ok_and(|number| number > prepared);
    for entry in entries.iter().filter(own) {
        if s(entry, "history")? == "moves" { return Ok(Failed) }
    }
    let start = entries.iter().take_while(|e| !own(e)).last().ok_or(Unprovable)?;
    let end = entries.last().ok_or(Unprovable)?;
    for key in ["moves", "head", "after"] {
        if get(start, key)? != get(end, key)? { return Ok(Failed) }
    }
    Ok(Passed)
}
