//! Whole-unit judge: joins driver evidence, start facts, private record, matched pictures, replay and task judge.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The program closed over unsaved text, as `driver.py` names it.
pub(crate) const UNSAVED_EXIT: u64 = 4;
const UNSAVED: &str = "closed over unsaved text";

/// The call was wrong and nothing was judged. 0, 2 and 4 are verdicts, and the README reserves 1 and 3.
pub const USAGE: u8 = 64;

/// What the solver or the product ended, as `driver.py` names it (REASONS). Only `finish` is the end of a whole unit.
const SHORT: [(&str, &str); 8] = [
    ("decisions used up", "solver"), ("actions used up", "solver"), ("minutes used up", "solver"),
    ("two replies without a call", "solver"), ("the solver closed the program", "solver"), (UNSAVED, "solver"),
    ("crash", "product"), ("no answer from the program", "product"),
];

/// The longest private file of a short unit, whose judge holds every row of it.
const SHORT_BYTES: u64 = 256 << 20;

pub struct UnitOptions<'a> {
    pub handoff: Option<&'a Path>,
    pub world: Option<&'a Path>,
    pub record: Option<&'a Path>,
}

struct Verdict {
    unit: Option<String>,
    task: Option<String>,
    channel: Option<String>,
    end: Option<String>,
    verdict: &'static str,
    general: &'static str,
    task_judge: &'static str,
    lines: Vec<Value>,
    reasons: Vec<String>,
    missing: Vec<String>,
    statement: Value,
    /// What the judge of a long unit hands out beside its lines.
    facts: Value,
    /// The launches whose end nobody saw, as the record names them. Whoever reads the answer sees by it what the judge took without a last row.
    unseen: BTreeSet<u64>,
}

impl Verdict {
    fn exit(&self) -> u8 {
        match self.verdict { "Passed" => 0, "Failed" => 2, _ => 4 }
    }
    fn to_json(&self) -> Value {
        let mut said = object([
            ("format", text("c600-k2-unit-1")),
            ("unit", self.unit.as_deref().map_or(Value::Null, text)),
            ("task", self.task.as_deref().map_or(Value::Null, text)),
            ("channel", self.channel.as_deref().map_or(Value::Null, text)),
            ("end", self.end.as_deref().map_or(Value::Null, text)),
            ("verdict", text(self.verdict)),
            ("general", text(self.general)),
            ("task_judge", text(self.task_judge)),
            ("lines", Value::Array(self.lines.clone())),
            ("reasons", Value::Array(self.reasons.iter().map(|s| text(s)).collect())),
            ("missing", Value::Array(self.missing.iter().map(|s| text(s)).collect())),
            ("statement", self.statement.clone()),
        ]);
        if let Value::Object(said) = &mut said {
            if self.facts != Value::Null { said.insert("facts".into(), self.facts.clone()); }
            if !self.unseen.is_empty() { said.insert("unseen".into(), Value::Array(self.unseen.iter().map(|&launch| int(launch)).collect())); }
        }
        said
    }
}

fn label(o: m1::Outcome) -> &'static str {
    match o { m1::Outcome::Passed => "Passed", m1::Outcome::Unprovable => "Unprovable", _ => "Failed" }
}

/// M2 by its second text, which run 2 plays.
const ARRANGED: &str = "M2 with panels arranged by hand";

/// The version of the driver's task file and its digest, as this judge was built with it.
fn task_file() -> Option<(i64, String)> {
    let file = include_bytes!("../../../renderer/shell/k2_reference/tasks.json");
    Some((json::parse(file).ok()?.get("version")?.as_i64()?, sha256_hex(file)))
}

/// The version of the tasks by whose text M2 was played: the first asks for a step of the layout, and the second for panels arranged by
/// hand, which are no step. Run 1 was played by the first, and no other unit is, whatever its driver says. The second one holds where the
/// driver's first row names it (`tasks` of its `pins`) with the digest (`tasks_digest`) of the file that this judge knows, `own`. Of any
/// other unit nobody knows it, nor where the driver was started again with another one.
fn m2_text(log: &[Value], run: &str, own: Option<(i64, String)>) -> Option<i64> {
    let mut told = log.iter().filter(|r| is(r, "began")).map(|r| r.get("pins").map(|pins| ["tasks", "tasks_digest"].map(|key| pins.get(key))));
    let first = told.next()?;
    if !told.all(|other| other == first) { return None }
    let [version, digest] = first?;
    let told = version.map(Value::as_i64);
    if es::first_run(run) { return Some(1).filter(|&one| told.is_none_or(|told| told == Some(one))) }
    own.filter(|(known, file)| *known == 2 && told == Some(Some(2)) && digest == Some(&text(file))).map(|(known, _)| known)
}

/// Name what the task required even for predicates that only return a line number.
fn requirement(task: &str, line: usize) -> &'static str {
    let names: &[&str] = match task {
        "M1" => &["the one-turn preview, commit, undo, redo and return of the camera"],
        "M2" => &["two commits and a hand layout", "the earlier state in a view", "undo in both histories",
            "a restart with both histories intact", "separate redo of each history"],
        ARRANGED => &["two turns and an arrangement of the panels by hand that is no step", "the earlier state in a view", "the second turn taken back",
            "a restart with the arrangement, the locks, the unsaved text and the turn to put back",
            "the turn put back, then the stored layout by its own control, and both turns and that layout at the end"],
        "M3" => &["the solver's target, roles and choices", "the chosen word bringing X home", "home positions and locks",
            "no automatic next target", "the solved state"],
        "M4" => &["a recording of different turns", "an unchanged state while saving", "the saved recording",
            "reuse of the saved macro after restart", "the link between the library version and the commit"],
        "M5" => &["Q in both views", "the move of Q", "the filter result", "reuse of the filter", "the answer about Q", "history and input"],
        "M6" => &["a practice session", "the solver's source", "the checked source bytes", "the proposal from the run",
            "the two-turn preview and commit", "the original session left intact"],
        "M7" => &["the crossing and poses", "a refused exit without a change", "the return from jumbling"],
        "M8" => &["a cap named before the list", "the complete live list", "the chosen repair word", "the change in blocking count", "undo and redo of the word"],
        "M10" => &["the exported log", "rejection of the damaged log", "the checked import", "preferences and unsaved text",
            "restart and undo", "cancellation without a change"],
        "M11" => &["help for the control", "a denser layout", "two views of the earlier state", "the unchanged move history"],
        _ => &[],
    };
    names.get(line).copied().unwrap_or("the recorded actions and their results")
}

// The program and the driver write every field that is read here. One that is absent, null or of another shape is missing
// evidence, and only two sources that say different things make a unit `Failed`.
pub(crate) fn field<'a>(v: &'a Value, k: &str) -> Result<&'a Value> {
    v.get(k).filter(|x| **x != Value::Null).ok_or_else(|| missing(format!("missing {k}")))
}
pub(crate) fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    field(v, k)?.as_str().ok_or_else(|| missing(format!("unreadable {k}")))
}
pub(crate) fn nat(v: &Value, k: &str) -> Result<u64> {
    field(v, k)?.as_i64().and_then(|n| n.try_into().ok()).ok_or_else(|| missing(format!("unreadable {k}")))
}
pub(crate) fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value]> {
    field(v, k)?.as_array().ok_or_else(|| missing(format!("unreadable {k}")))
}
/// `[size, sha256]`, as the driver and `handoff.py` write it.
pub(crate) fn pair(v: &Value) -> Option<(u64, &str)> {
    let [size, sha] = v.as_array()? else { return None };
    Some((u64::try_from(size.as_i64()?).ok()?, sha.as_str().filter(|s| digest(s))?))
}
pub(crate) fn known(ok: bool, detail: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(missing(detail)) }
}

fn open(path: &Path, what: &str) -> Result<File> {
    File::open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => missing(format!("missing {what}")),
        k => missing(format!("cannot read {what} ({k:?})")),
    })
}

pub(crate) fn read_capped(path: &Path, limit: u64, what: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    open(path, what)?.take(limit + 1).read_to_end(&mut data)?;
    known(data.len() as u64 <= limit, &format!("{what} exceeds size limit"))?;
    Ok(data)
}

fn read_json(path: &Path, limit: u64, what: &str) -> Result<Value> {
    let val = json::parse(&read_capped(path, limit, what)?).map_err(|_| missing(format!("unreadable {what}")))?;
    known(val.as_object().is_some(), &format!("{what} is no JSON object"))?;
    Ok(val)
}

/// The rows of the driver's log. Where a driver died in the middle of a row, the rest of it ends the file, and the first row of the
/// next driver has it as `torn`. Then nobody knows what the cut row said.
fn read_log(ev_dir: &Path) -> Result<Vec<Value>> {
    if !ev_dir.join("log-1.jsonl").is_file() { return Err(missing("missing evidence log")); }
    let (mut rows, mut before, mut cut) = (Vec::new(), String::new(), false);
    for k in 1u64.. {
        let path = ev_dir.join(format!("log-{k}.jsonl"));
        if !path.is_file() { break; }
        let data = read_capped(&path, 64 << 20, "evidence log")?;
        let whole = data.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
        cut |= whole < data.len() || data.is_empty();
        for raw in data[..whole].split_inclusive(|&b| b == b'\n') {
            let row = json::parse(&raw[..raw.len() - 1]).map_err(|_| bad("damaged row in evidence log"))?;
            ensure(row.get("before").and_then(Value::as_str) == Some(&before) && row.get("n") == Some(&int(rows.len() as u64 + 1)),
                "broken hash chain in evidence log")?;
            cut |= row.get("torn").is_some_and(|t| t.as_array().is_none_or(|a| !a.is_empty()));
            before = sha256_hex(raw);
            rows.push(row);
        }
    }
    known(!cut, "a row of the evidence log is cut")?;
    Ok(rows)
}

/// How the unit ended, by the log's last `end` and `result` (`driver.py`, `became`): the reason, and whether the solver or the product
/// ended it before its `finish`. Every other end says that nobody can trust the evidence, whatever else came with it. Text that was
/// unsaved when the driver itself closed the window stands beside the end and takes nothing from it (`AT_END`, `driver.py`).
fn ended(log: &[Value], unit: &str) -> Result<(String, bool)> {
    let is = |r: &Value, kind: &str| r.get("kind") == Some(&text(kind));
    let last = log.last().filter(|r| is(r, "result")).ok_or_else(|| missing("the evidence log ends without a result"))?;
    let began = log.iter().rposition(|r| is(r, "began")).unwrap_or(0);
    let end = log[began..].iter().find(|r| is(r, "end")).ok_or_else(|| missing("the evidence log has no end of the unit"))?;
    let mut said = Vec::new();
    for row in [last, end] {
        ensure(string(row, "unit")? == unit, "the end of another unit")?;
        let mut names = vec![string(row, "reason")?];
        for one in list(row, "also")? {
            if one.as_array().is_some_and(|a| a.len() == 2 && a[0] == text(UNSAVED) && a[1].as_str().is_some_and(|note| note.starts_with("at the end: "))) { continue }
            names.push(one.as_array().and_then(|a| a.first()).and_then(Value::as_str).ok_or_else(|| missing("unreadable also"))?);
        }
        said.push(names);
    }
    ensure(said[1].iter().all(|name| said[0].contains(name)), "the result leaves out an end that was written down")?;
    let class = |name: &str| if name == "finish" { Some("finished") } else { SHORT.iter().find(|s| s.0 == name).map(|s| s.1) };
    if let Some(other) = said[0].iter().find(|name| class(name).is_none()) {
        return Err(missing(format!("the unit ended with: {other}")));
    }
    ensure(class(said[0][0]) == Some(string(last, "class")?), "the end's class is not that of its reason")?;
    known(string(last, "record")? == "kept" || kept_before(log, last), "the private record was not kept")?;
    let short = said[0].iter().find(|name| **name != "finish");
    Ok((short.unwrap_or(&"finish").to_string(), short.is_some()))
}

/// Whether the record was whole although the result says that it is open. A driver that died after it had kept the record left the end
/// without a result, and the next one writes both down again without opening the program (`Unit.again`, `driver.py`). Its own seal has
/// to show the files that the first one sealed before it kept the record.
fn kept_before(log: &[Value], last: &Value) -> bool {
    let state = |r: &Value, name: &str, segment| is(r, "record") && r.get("state") == Some(&text(name)) && r.get("segment") == Some(&int(segment));
    let seal = |rows: &[Value]| rows.iter().rfind(|r| is(r, "sealed")).and_then(|r| r.get("files").cloned());
    let Some(kept) = log.iter().rposition(|r| state(r, "kept", 1)) else { return false };
    let from = log[..kept].iter().rposition(|r| is(r, "began")).unwrap_or(0);
    let (first, again) = (&log[from..kept], &log[kept + 1..]);
    let ends: Vec<_> = first.iter().filter_map(|r| ["end", "closed", "sealed"].into_iter().find(|kind| is(r, kind))).collect();
    let same = again.iter().all(|r| match r.get("kind").and_then(Value::as_str) {
        Some("began" | "opening" | "opened") => false,
        Some("closed") => r.get("code") == Some(&Value::Null) && r.get("ended") == Some(&Value::Bool(false)),
        Some("record") => state(r, "open", 0),
        _ => true,
    });
    last.get("record") == Some(&text("open")) && ends.ends_with(&["end", "closed", "sealed"]) && same
        && again.iter().any(|r| state(r, "open", 0)) && seal(first).is_some() && seal(first) == seal(again)
}

/// Who played the unit, by the log and by `unit.json` beside it. Only a rehearsal of a time when the log did not say it yet may have it
/// from `unit.json` alone. A script plays the runs named `rehearse` and no other, so that nobody takes its unit for a solver's.
fn channel(v: &mut Verdict, run: &str, pins: &Value, cfg: Option<&Value>) -> Result<()> {
    let word = |from: Option<&Value>| from.and_then(|r| r.get("channel")).and_then(Value::as_str).map(str::to_owned);
    let (own, beside, script) = (word(Some(pins)), word(cfg), run == "rehearse");
    v.channel = own.clone().or_else(|| beside.clone().filter(|_| script));
    known(own.is_none() || beside.is_none() || own == beside, "the log and unit.json name two channels")?;
    match v.channel.as_deref() {
        Some("script") => known(script, "a script played this unit, and its name is that of a solver's run"),
        Some("paid" | "subscription") => known(!script, "a rehearsal that no script played"),
        _ => Err(missing("nobody says who played the unit")),
    }
}

/// How many keys an action of the solver put down, or null where it put nothing down.
fn keys(action: &Value) -> Option<Value> {
    match string(action, "do").ok()? {
        "press" => Some(int(1 + action.get("with")?.as_array()?.len() as u64)),
        "hold" => Some(int(1)),
        "type" | "click" | "drag" | "scroll" => Some(int(0)),
        "release" | "move" | "wait" => Some(Value::Null),
        _ => None,
    }
}

/// The rows of the inputs that began while a key was down. A key is down from its `hold` to its `release`, or until the driver let go
/// of everything after a reply (`let_go`, `driver.py`), which it writes down where anything was.
fn held(log: &[Value]) -> BTreeSet<u64> {
    let (mut down, mut held) = (BTreeSet::new(), BTreeSet::new());
    for (r, row) in log.iter().zip(1..) {
        if is(r, "let go") && r.get("outcome") == Some(&Value::Array(vec![])) { down.clear() }
        let Some(action) = r.get("action").filter(|_| is(r, "input")) else { continue };
        if !down.is_empty() { held.insert(row); }
        match (string(action, "do"), string(action, "key")) {
            (Ok("hold"), Ok(key)) => _ = down.insert(key),
            (Ok("release"), Ok(key)) => _ = down.remove(key),
            _ => (),
        }
    }
    held
}

pub(crate) fn safe_rel(rel: &str) -> Result<&Path> {
    let p = Path::new(rel);
    ensure(!rel.is_empty() && !p.is_absolute() && !rel.contains(':') && !rel.starts_with(['/', '\\'])
        && p.components().all(|c| matches!(c, std::path::Component::Normal(_))), "invalid relative solve path")?;
    Ok(p)
}

pub(crate) fn check_seal(bytes: &[u8], seal: &Value, name: &str) -> Result<()> {
    let (len, sha) = pair(seal).ok_or_else(|| missing(format!("unreadable seal of the {name}")))?;
    known(bytes.len() as u64 >= len, &format!("the {name} is cut"))?;
    ensure(bytes.len() as u64 == len && sha256_hex(bytes) == sha, &format!("the {name} is damaged or altered"))
}

/// [`check_seal`] for a file of any size: a long unit writes hundreds of megabytes of events, and nobody holds them at once.
fn check_file(path: &Path, seal: &Value, name: &str) -> Result<()> {
    let (len, sha) = pair(seal).ok_or_else(|| missing(format!("unreadable seal of the {name}")))?;
    let mut file = open(path, name)?;
    let (mut hasher, mut size, mut part) = (Sha256::new(), 0u64, vec![0; 1 << 20]);
    loop {
        match file.read(&mut part)? {
            0 => break,
            got => {
                hasher.update(&part[..got]);
                size += got as u64;
            }
        }
    }
    known(size >= len, &format!("the {name} is cut"))?;
    ensure(size == len && hex(&hasher.finish()) == sha, &format!("the {name} is damaged or altered"))
}

/// No action used a macro of another solve, nor the moves of a log but where the task asks for them (`logs`). An import that a note names
/// is told before what the notes leave open.
pub(crate) fn check_imported(report: &Value, logs: bool) -> Result<()> {
    let rows: Vec<&Value> = list(report, "entries")?.iter().filter(|e| e.get("row").is_some()).collect();
    let named = |r: &Value| matches!(r.get("import").and_then(Value::as_str), Some("whole" | "parts"));
    let mut taken = BTreeSet::new();
    for r in &rows {
        if string(r, "row")? == "file.log.import" { taken.insert(nat(r, "number")?); }
    }
    for r in rows.iter().filter(|r| named(r)) {
        let back = matches!(string(r, "row")?, "session.undo" | "session.redo")
            && r.get("target").and_then(Value::as_i64).and_then(|t| u64::try_from(t).ok()).is_some_and(|t| taken.contains(&t));
        ensure(taken.contains(&nat(r, "number")?) || back, "unit used an imported macro")?;
        ensure(logs, "unit used an imported log")?;
    }
    known(rows.iter().all(|r| r.get("import") == Some(&Value::Null) || named(r)), "replay report lacks import attribution")?;
    known(rows.len() as u64 == nat(report, "actions")?, "replay report does not cover all actions")?;
    known(nat(report, "ignored_notes")? == 0, "unmatched origin notes in the closed solve")
}

/// The moves to a line after the `prepared` actions that led to anything but the end of those and the solver's own steps from there. An
/// undo and a partial one name the prepared action that they take back, and such a move names only the step to which it goes.
pub(crate) fn astray<'a>(entries: impl Iterator<Item = &'a Value>, prepared: u64) -> BTreeSet<u64> {
    // For each step its node, for each node the one before it, and for the return to a checkpoint, which has a node of its own, the one
    // of the checkpoint: the ways of the lines lead on from there.
    let (mut nodes, mut below, mut marks) = (BTreeMap::from([(0, 0)]), BTreeMap::new(), BTreeMap::new());
    let (mut at, mut start, mut found) = (0, 0, BTreeSet::new());
    for (e, number) in entries.filter_map(|e| Some((e, nat(e, "number").ok()?))) {
        let told = nat(e, "head").ok();
        let step = e.get("place").and_then(|place| nat(place, "step").ok());
        let head = told.unwrap_or(at);
        if step == Some(number) { nodes.insert(number, head); }
        if let Some(&node) = step.filter(|_| is(e, "return")).and_then(|step| nodes.get(&step)) { marks.insert(head, node); }
        if head == number && at < number { below.insert(number, at); }
        at = marks.get(&head).copied().unwrap_or(head);
        if number <= prepared {
            start = at;
        } else if is(e, "branch") {
            let mut from = at;
            while from > prepared { from = below.get(&from).copied().unwrap_or(0); }
            if from != start || told.is_none() { found.insert(number); }
        }
    }
    found
}

/// The solver's own actions leave the `prepared` ones as they were. `entries` are all of the solve, since a move to a line says only
/// where it went, and the rest of the way stands in the entries before it.
pub(crate) fn check_targets(entries: &[Value], prepared: u64) -> Result<()> {
    ensure(astray(entries.iter(), prepared).is_empty(), "a move to a line left the prepared entries")?;
    check_taken_back(entries, prepared)
}

/// No action after the `prepared` ones takes back one of them: a move, or a step of the desk such as a saved macro. The two
/// histories number their steps together, so a prepared move may come after the steps of the desk. Only a prepared step of
/// the layout history is free: nobody told the solver to leave those alone.
pub(crate) fn check_taken_back(entries: &[Value], prepared: u64) -> Result<()> {
    let own = |e: &Value| nat(e, "number").is_ok_and(|number| number > prepared);
    let free = entries.iter().filter(|e| !own(e) && string(e, "history").ok() == Some("layout"));
    let free: BTreeSet<i64> = free.filter_map(|e| e.get("number")?.as_i64()).collect();
    let hit = |x: Option<&Value>| {
        x.and_then(Value::as_i64).is_some_and(|t| t >= 1 && t as u64 <= prepared && !free.contains(&t))
    };
    for e in entries.iter().filter(|e| own(e)) {
        ensure(!hit(e.get("target")) && !hit(e.get("partial").and_then(|p| p.get("entry"))), "action targeted a prepared entry")?;
    }
    Ok(())
}

/// How many frames the journal has up to each of their ends, by its length and its digest there.
fn prefix_map(journal: &Path) -> Result<BTreeMap<(u64, String), u64>> {
    let (mut map, mut size, mut hasher) = (BTreeMap::from([((0, sha256_hex(b"")), 0)]), 0, Sha256::new());
    let mut journal = BufReader::new(open(journal, "solve journal")?);
    while let Some(frame) = input::frame(&mut journal)? {
        hasher.update(&frame.bytes);
        size += frame.bytes.len() as u64;
        map.insert((size, hex(&hasher.clone().finish())), map.len() as u64);
    }
    Ok(map)
}

pub(crate) fn is(r: &Value, kind: &str) -> bool { r.get("kind").and_then(Value::as_str) == Some(kind) }

/// The parts of the driver's log from each start of the program to the next one, with the launch that it was if that is known. A start is
/// an `opening`, or an `opened` of a driver that did not write the other yet. It is the launch that the driver's `choices` name for a row
/// between it and the next one. Where they name none, as many starts as launches are the same one after the other. Otherwise some start
/// did not become a launch, or nobody wrote it down, and nobody knows which is which.
pub(crate) fn parts<'a>(log: &'a [Value], rows: &[Value], choices: &[Value]) -> Vec<(Option<u64>, &'a [Value])> {
    let mut starts = Vec::new();
    let mut opening = false;
    for (at, r) in log.iter().enumerate() {
        if is(r, "opening") || is(r, "opened") && !opening { starts.push(at) }
        opening = is(r, "opening") || opening && !is(r, "opened");
    }
    let same = starts.len() == rows.iter().filter(|r| is(r, "launch")).count();
    let launch = |from: usize, to: usize, nth: u64| {
        let own = choices.iter().filter(|r| nat(r, "row").is_ok_and(|row| from < row as usize && row as usize <= to));
        let told: BTreeSet<_> = own.filter_map(|r| nat(r, "launch").ok()).collect();
        if told.is_empty() { Some(nth).filter(|_| same) } else { told.first().copied().filter(|_| told.len() == 1) }
    };
    let ends = starts.iter().skip(1).copied().chain([log.len()]);
    starts.iter().zip(ends).zip(1..).map(|((&from, to), nth)| (launch(from, to, nth), &log[from..to])).collect()
}

/// The launches that ended with an error of which the driver's log tells the cause, with its code: a program that the driver closed for a
/// rest of the unit, or after its `finish`, over unsaved text (`UNSAVED_EXIT`, `driver.py`). A `long` unit bears more than that: a program
/// that ended in whatever other way as the driver closed it then; one that broke down, for which the unit rested; and one that somebody else than
/// the solver closed over unsaved text. What such a program did up to its end is known all the same: its last row and its own counts are
/// in the ends, or the record names it as one whose end nobody saw (`unseen`).
pub(crate) fn rested(log: &[Value], rows: &[Value], choices: &[Value], long: bool) -> BTreeSet<(u64, u64)> {
    let code = |part: &[Value]| {
        let mut ends = part.iter().filter(|r| matches!(r.get("kind").and_then(Value::as_str), Some("exit" | "end" | "closed")));
        let (first, second) = (ends.next()?, ends.next());
        let paused = |r: &Value| is(r, "end") && r.get("class") == Some(&text("paused"));
        let code = |r: &Value| nat(r, "code").ok();
        if paused(first) || is(first, "end") && first.get("class") == Some(&text("finished")) {
            let closed = second.filter(|r| is(r, "closed"))?;
            return code(closed).filter(|&code| long || code == UNSAVED_EXIT && closed.get("ended") == Some(&Value::Bool(false)));
        }
        code(first).filter(|&code| long && is(first, "exit")
            && if code == UNSAVED_EXIT { first.get("asked") == Some(&Value::Bool(false)) } else { second.is_some_and(paused) })
    };
    parts(log, rows, choices).into_iter().filter_map(|(launch, part)| Some((launch?, code(part)?))).collect()
}

pub(crate) fn ended_launch(r: &Value, rests: &BTreeSet<(u64, u64)>) -> bool {
    nat(r, "code").is_ok_and(|code| code == 0 || nat(r, "launch").is_ok_and(|launch| rests.contains(&(launch, code))))
}

/// Project only verified driver rests to normal exits for the task judges, after the raw stream matched ends. The exit of a launch whose end
/// nobody saw says so from here on.
fn known_exits(log: &[Value], rows: &mut [Value], choices: &[Value], unseen: &BTreeSet<u64>, long: bool) {
    let rests = rested(log, rows, choices, long);
    for row in rows.iter_mut().filter(|r| is(r,"exit")) {
        let broken = nat(row, "launch").is_ok_and(|launch| unseen.contains(&launch));
        if !broken && !ended_launch(row, &rests) { continue }
        if let Value::Object(fields) = row {
            fields.insert("code".into(), int(0));
            if broken { fields.insert("unseen".into(), Value::Bool(true)); }
        }
    }
}

/// The launches whose end nobody saw, as the last row that the record was kept with names them (`private_record.py`): the driver died, or
/// the program did, and what the program said last is gone with its own counts. Only a long unit goes on after that. A launch of which
/// the ends lack something and which nobody names is not in here, and its gap stays one.
fn unseen(kept: &Value, log: &[Value], launches: &[Value], long: bool) -> Result<BTreeSet<u64>> {
    let mut named = BTreeSet::new();
    for one in kept.get("unseen").map_or(Ok(&[][..]), |_| list(kept, "unseen"))? {
        let one = one.as_i64().and_then(|one| u64::try_from(one).ok()).filter(|&one| 0 < one && one <= launches.len() as u64);
        known(one.is_some_and(|one| named.insert(one)), "unreadable names of the launches whose end nobody saw")?;
    }
    known(long || named.is_empty(), "a short unit went on after a launch whose end nobody saw")?;
    let lacks = |end: &Value| {
        let counts = |of: &Value| of.get("works").and_then(Value::as_object).is_some_and(|works| works.values().any(|count| *count == Value::Null));
        end.get("exit") == Some(&Value::Null) || counts(end) || end.get("copies").and_then(Value::as_array).is_some_and(|copies| copies.iter().any(counts))
    };
    known(named.iter().all(|&one| lacks(&launches[one as usize - 1])), "the record names a launch whose end is there as one whose end nobody saw")?;
    let mended = log.iter().filter(|r| is(r, "record")).filter_map(|r| nat(r.get("mended")?, "launch").ok());
    known(mended.into_iter().all(|one| named.contains(&one)), "the record was mended after a launch without an end, and does not name it at last")?;
    Ok(named)
}

/// G4: everything ended in a known way, and a refusal changed nothing.
fn general_ends(rows: &[Value], choices: &[Value]) -> Result<()> {
    ensure(!rows.iter().any(|r| is(r, "refused") && nat(r, "actions").is_ok_and(|n| n != 0)), "a refused action changed something")?;
    known(!rows.iter().any(|r| m1::unended(r) || is(r, "exit") && nat(r,"code").ok() != Some(0) || is(r, "stop") && nat(r, "lost").ok() != Some(0)), "work or a launch without a known end")?;
    known(!m1::unsure(choices.iter(), choices, rows) && !m1::unanswered(choices, rows), "an input without a known outcome")
}

/// The one gate before `Passed`, whatever a task's own judge asked: everything ended in a known way (`general_ends`). ES alone bears a
/// tail of rows that were lost behind its exit, and its judge asks for the rest itself.
fn passes(task: &str, overall: m1::Outcome, ends: impl FnOnce() -> Result<()>) -> Result<()> {
    if overall == m1::Outcome::Passed && task != "ES" { ends() } else { Ok(()) }
}

/// G5: every commit has one press of the solver of its own. What contradicts that is found first, also behind a commit of which
/// something is missing.
/// `whole` says that nothing of the record is missing. The code editor's own key is found among the driver's presses alone. Where one of
/// those can be missing, its absence proves nothing, and the press that is found instead can be that of another commit.
fn general_commits(report: &Value, rows: &[Value], choices: &[Value], prepared: u64, whole: bool) -> Result<()> {
    let (mut used, mut rollback, mut open) = (BTreeSet::new(), None::<(String, u64)>, None);
    // The rows of each launch: the program's, the driver's and its inputs.
    let mut launches = BTreeMap::new();
    for r in rows { launches.entry(nat(r, "launch")?).or_insert_with(|| (Vec::new(), Vec::new())).0.push(r) }
    for r in choices { if let Some(own) = launches.get_mut(&nat(r, "launch")?) { own.1.push(r) } }
    let launches: BTreeMap<_, _> = launches.into_iter().map(|(id, (own, mine))| {
        let sent = m1::Sent::new(mine.iter().copied());
        (id, (own, mine, sent))
    }).collect();
    let mut commit = |e: &Value| -> Result<()> {
        let (order, name) = (nat(e, "number")?, string(e, "row")?);
        ensure(string(e, "caller")? == "shell", "a caller other than the window")?;
        let gone = |what: &str| missing(format!("no {what}"));
        let opened = rows.iter().find(|r| is(r, "opening") && r.get("epoch") == e.get("epoch")).ok_or_else(|| gone("opening"))?;
        let launch = nat(opened, "launch")?;
        let (own, mine, sent) = launches.get(&launch).ok_or_else(|| gone("launch"))?;
        let find = |test: &dyn Fn(&Value) -> bool| own.iter().copied().find(|r| test(r));
        // The solver can leave another solve and resume this one in the same launch. Each has its own order.
        let began = |act: &Value| find(&|r| is(r, "begin") && r.get("work") == act.get("work") && r.get("id") == act.get("id"));
        let act = find(&|r| is(r, "action") && nat(r, "order").ok() == Some(order)
            && began(r).is_some_and(|b| b.get("opening") == opened.get("opening")))
            .ok_or_else(|| gone("action row"))?;
        ensure(act.get("state") == e.get("after"), "another state than the replay's")?;
        if e.get("before") == e.get("after") && !matches!(string(e, "kind")?, "turn"|"word"|"undo"|"redo"|"partial_undo"|"rollback_step"|"branch"|"jumble_on"|"jumble_off"|"protection"|"layout_change") { return Ok(()); }
        let begun = began(act).ok_or_else(|| gone("begin row"))?;
        let begun = find(&|r| is(r, "begin") && string(r, "work").ok() == Some("dispatch")
            && if string(act, "work").ok() == Some("dispatch") { r.get("id") == act.get("id") } else { r.get("command") == begun.get("command") })
            .ok_or_else(|| gone("begin row"))?;
        let route = find(&|r| is(r, "dispatch") && r.get("id") == begun.get("id")).ok_or_else(|| gone("dispatch row"))?;
        ensure(string(route, "row")? == sha256_hex(name.as_bytes()), "another command than the replay's")?;
        if let Some(g) = e.get("rollback").and_then(|r| r.get("gesture")).and_then(Value::as_str) {
            let key = (g.to_owned(), nat(route, "id")?);
            if rollback.as_ref() == Some(&key) { return Ok(()); }
            rollback = Some(key);
        }
        let ticket = nat(route, "events")?;
        let press = m1::press_number(route, |id| m1::n(m1::one(own.iter().copied()
            .filter(|r| is(r,"pressed") && nat(r,"id").ok()==Some(id)))?, "press")).map_err(|_| gone("posted key"))?;
        // The window stores its layout beside the input that changed it, or some time after it and names none then. It uses no press up.
        let stored = m1::stored(e);
        if stored && route.get("layout_press").is_some() {
            let cause = nat(route,"layout_press")?;
            if cause == 0 { return Ok(()) }
            return known(own.iter().any(|r| is(r,"press") && nat(r,"id").ok()==Some(cause)
                && nat(r,"seq").ok()<nat(route,"seq").ok() && nat(r,"at").is_ok_and(|t| sent.behind(t).is_ok())),
                "the window named no matching input for the layout change")
        }
        if press != 0 {
            ensure(stored || used.insert((launch, 0, press)), "a press that another commit has")?;
            let at = find(&|r| is(r, "press") && nat(r, "id").ok() == Some(press)).and_then(|r| nat(r, "at").ok());
            return known(at.is_some_and(|at| sent.behind(at).is_ok()), "a press that the driver did not put in");
        }
        let at = nat(route, "at")?;
        let heard: Vec<u64> = own.iter().filter(|r| is(r, "press")).filter_map(|r| nat(r, "at").ok()).collect();
        if ticket == 0 && stored {
            // Before any input this is only the window's opening layout. A `wait` or a `move` puts down nothing that could change it.
            let puts = |r: &Value| is(r, "press") && r.get("keys") != Some(&Value::Null) && nat(r, "at").is_ok_and(|t| t <= at);
            if !heard.iter().any(|&t| t <= at) && !mine.iter().any(|r| puts(r)) { return Ok(()) }
            return known(heard.iter().any(|&t| t <= at && sent.behind(t).is_ok()), "a layout that was stored before any input of the solver");
        }
        ensure(ticket == 0 && name == "operation.execute", "no press of the solver")?;
        // The code editor's own key.
        let lo = mine.iter().filter(|r| is(r, "look")).filter_map(|r| nat(r, "at").ok()).filter(|&t| t <= at).max().unwrap_or(0);
        let receipts = mine.iter().copied().filter(|r| is(r, "pressed"));
        match m1::taken(mine.iter().copied().filter(|r| is(r, "press")), receipts, &heard, lo, at) {
            Ok(press) if used.insert((launch, 1, nat(press, "press")?)) => Ok(()),
            Ok(_) if whole => Err(bad("a press that another commit has")),
            Err(m1::Outcome::Failed) if whole => Err(bad("no press of the solver")),
            _ => Err(missing("the window named no press")),
        }
    };
    for e in list(report, "entries")?.iter().filter(|e| nat(e, "number").is_ok_and(|n| n > prepared)) {
        if let Err(f) = commit(e) {
            let said = Failure { exit: f.exit, detail: format!("action {} ({}): {}", nat(e, "number")?, string(e, "row").unwrap_or("?"), f.detail) };
            if said.exit == 2 { return Err(said); }
            open.get_or_insert(said);
        }
    }
    open.map_or(Ok(()), Err)
}

/// What keeps a unit from being proven although nothing contradicts it. The reading goes on over both, or a fault that the record
/// proves elsewhere would be told as missing evidence. Neither ever lets a unit pass.
#[derive(Default)]
struct Gaps {
    /// Something is missing or cannot be read, and a task's judge could take that for a fault of the solver. So only a contradiction in
    /// what is there counts behind it.
    cut: Option<Failure>,
    /// The record is whole and leaves one thing open. The task's judge still says what failed.
    open: Option<Failure>,
}

/// The first thing that is not known stays in its gap. A contradiction ends the reading.
fn hold(gap: &mut Option<Failure>, found: Result<()>) -> Result<()> {
    match found {
        Err(f) if f.exit != 2 => { gap.get_or_insert(f); Ok(()) }
        found => found,
    }
}

/// The rows of the window that a change of the customisations went by, by their launch and ID: it goes by `work.layout.set` too, and the
/// window tells nothing of it. The journal says which action was none by hand ([`m1::stored`]); the way from an action to its row is
/// that of [`general_commits`].
fn customised(report: &Value, rows: &[Value]) -> BTreeSet<(u64, u64)> {
    let mut found = BTreeSet::new();
    let entries = list(report, "entries").unwrap_or(&[]);
    for e in entries.iter().filter(|e| e.get("row") == Some(&text("work.layout.set")) && !m1::stored(e)) {
        let Some(opened) = rows.iter().find(|r| is(r, "opening") && r.get("epoch") == e.get("epoch")) else { continue };
        let (Ok(launch), Ok(order)) = (nat(opened, "launch"), nat(e, "number")) else { continue };
        let own = || rows.iter().filter(move |r| nat(r, "launch").ok() == Some(launch));
        let began = |act: &Value| own().find(|r| is(r, "begin") && r.get("work") == act.get("work") && r.get("id") == act.get("id")).is_some_and(|b| b.get("opening") == opened.get("opening"));
        let act = own().find(|r| is(r, "action") && nat(r, "order").ok() == Some(order) && began(r));
        if let Some(id) = act.filter(|act| act.get("work") == Some(&text("dispatch"))).and_then(|act| nat(act, "id").ok()) { found.insert((launch, id)); }
    }
    found
}

/// What the record itself shows to be missing for a judged task, beside what its judge found.
fn gaps(task: &str, rows: &[Value], choices: &[Value], report: &Value) -> Vec<String> {
    let of = |rows: &[Value], kind: &str| rows.iter().filter(|r| r.get("kind") == Some(&text(kind))).count();
    let decisions = || choices.iter().filter(|r| r.get("kind") == Some(&text("decision")));
    let unsure = decisions().filter(|r| r.get("delivery") != r.get("handed")).count();
    let mut said = Vec::new();
    if m1::unsure(choices.iter(), choices, rows) || m1::unanswered(choices, rows) { said.push("an input without a known outcome".into()); }
    if unsure > 0 && matches!(task, "M1" | "M3" | "M4" | "M8") { said.push(format!("nobody knows that the solver had the last picture handed over ({unsure} of {} decisions)", decisions().count())); }
    if matches!(task, "M1" | "M3" | "M4" | "M8") && of(rows, "previews") > 0 && of(rows, "look") == 0 { said.push("the window never told that a preview was shown whole (no look row)".into()); }
    let stored = |r: &&Value| r.get("row") == Some(&text(&sha256_hex(b"work.layout.set"))) && r.get("kind") == Some(&text("dispatch"));
    let customised = customised(report, rows);
    let by_hand = |r: &&Value| !nat(r, "launch").and_then(|launch| Ok((launch, nat(r, "id")?))).is_ok_and(|at| customised.contains(&at));
    if task == ARRANGED && rows.iter().filter(stored).filter(by_hand).any(|r| nat(r, "layout_parts").is_err()) {
        said.push("the window did not say what a stored arrangement changed (layout_parts)".into());
    }
    if task == "M10" && of(rows, "checked") == 0 { said.push("no row says which file a check read, nor what it answered (checked)".into()); }
    said
}

/// The places of the frames that the handoff matched with pictures. What is wrong with that file is told where its pictures are read.
fn places(handoff: &Path) -> BTreeSet<stream::Key> {
    let handoff = read_json(handoff, 32 << 20, "handoff file").unwrap_or(Value::Null);
    list(&handoff, "pictures").unwrap_or(&[]).iter().filter_map(|picture| shown_as(picture.get("frame")?).ok()).collect()
}

fn shown_as(frame: &Value) -> Result<stream::Key> {
    Ok([nat(frame, "device")?, nat(frame, "surface")?, nat(frame, "generation")?, nat(frame, "sequence")?])
}

fn evaluate(unit_folder: &Path, start_path: &Path, opts: &UnitOptions<'_>, scratch: &Path) -> Verdict {
    let mut v = Verdict {
        unit: None, task: None, channel: None, end: None, verdict: "Unprovable", general: "Unprovable", task_judge: "none",
        lines: vec![], reasons: vec![], missing: vec![], statement: Value::Null, facts: Value::Null, unseen: BTreeSet::new(),
    };
    let mut short = false;
    let mut gap = Gaps::default();
    let mut run = |v: &mut Verdict| -> Result<()> {
        let start = read_json(start_path, 1 << 20, "start facts")?;
        known(string(&start, "format")? == "m600-k2-fixture/1", "unknown start facts format")?;
        let (start_task, start_digest) = (string(&start, "task")?.to_owned(), field(&start, "state_digest")?.clone());
        // The solver's own entries follow the `prepared` ones, which the solver was told to leave alone.
        known(nat(&start, "history").is_ok(), "the start does not say how many moves it has")?;
        let (start_files, prepared) = (string(&start, "files_digest")?, list(&start, "prepared")?.len() as u64);
        known(start_digest.as_str().is_some_and(digest) && digest(start_files), "unreadable start digests")?;
        v.task = Some(start_task.clone());

        let ev_dir = if unit_folder.join("evidence/log-1.jsonl").is_file() { unit_folder.join("evidence") } else { unit_folder.to_path_buf() };
        let log = read_log(&ev_dir)?;
        let mut calls = BTreeSet::new();
        for decision in log.iter().filter(|r| is(r,"decision") && r.get("ids").is_some()) {
            for id in list(decision,"ids")? {
                let id = id.as_str().ok_or_else(|| bad("invalid client call number"))?;
                ensure(!id.is_empty() && calls.insert(id), "a client call used twice")?;
            }
        }
        let began = log.iter().find(|r| string(r, "kind").ok() == Some("began")).ok_or_else(|| missing("missing began row"))?;
        let (unit_name, prog) = (string(field(began, "pins")?, "unit")?.to_owned(), string(field(began, "pins")?, "program")?);
        v.unit = Some(unit_name.clone());
        let parts: Vec<&str> = unit_name.split('/').collect();
        known(parts.len() == 3 && !parts[0].is_empty() && !parts[2].is_empty(), "unreadable unit name")?;
        let task = parts[1].to_owned();
        known(task == start_task || (task == "EJ" && start_task.starts_with("EJ")), "the start facts are those of another task")?;
        v.task = Some(task.clone());
        if task == "EJ" { v.task_judge = "EJ"; }
        let cfg = unit_folder.join("unit.json").is_file().then(|| read_json(&unit_folder.join("unit.json"), 1 << 20, "unit.json").ok()).flatten();
        channel(v, parts[0], field(began, "pins")?, cfg.as_ref())?;
        // The driver goes on with a unit only under the pins with which it began.
        for later in log.iter().filter(|r| is(r, "began")).skip(1) {
            let same = |key: &str| Ok::<_, Failure>(field(later, "pins")?.get(key) == field(began, "pins")?.get(key));
            ensure(same("unit")? && same("program")?, "a later start of the driver was of another unit or program")?;
            known(same("channel")?, "a later start of the driver names another channel")?;
        }
        let (end, early) = ended(&log, &unit_name)?;
        (v.end, short) = (Some(end), early);
        if log.iter().any(|r| string(r, "kind").ok() == Some("record") && string(r, "state").ok() == Some("lost")) { return Err(missing("private record was lost")); }
        let sealed_row = log.iter().rev().find(|r| string(r, "kind").ok() == Some("sealed")).ok_or_else(|| missing("missing closing sealed row"))?;
        let mut segments = log.iter().filter(|r| is(r,"record") && string(r,"state").ok()==Some("kept"));
        let kept = segments.next_back()
            .ok_or_else(|| missing("missing kept private record row"))?;
        let seg = nat(kept, "segment")?;
        if seg != 1 { return Err(missing("private record is not a single unbroken segment")); }
        let solve_names = list(kept, "solves")?;
        known(!solve_names.is_empty(), "kept record lists no solves")?;

        let world = opts.world.map(PathBuf::from)
            .or_else(|| cfg.as_ref().and_then(|c| c.get("world")).and_then(Value::as_str).map(PathBuf::from))
            .unwrap_or_else(|| if unit_folder.join("world").is_dir() { unit_folder.join("world") } else { unit_folder.to_path_buf() });
        let rec_dir = if let Some(path) = opts.record { path.to_owned() }
        else if let Some(base) = cfg.as_ref().and_then(|c| c.get("record")?.get("folder")?.as_str()) {
            let pref = format!("{}.evidence-{seg}-", unit_name.replace('/', "."));
            let mut candidates = fs::read_dir(base)?.collect::<io::Result<Vec<_>>>()?.into_iter()
                .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(&pref)));
            let path = candidates.next().ok_or_else(|| missing("missing private segment"))?.path();
            known(candidates.next().is_none(), "ambiguous private segment")?;
            path
        } else if unit_folder.join("record").is_dir() { unit_folder.join("record") } else { unit_folder.to_path_buf() };

        let (ends_p, stream_p, choices_p) = (ev_dir.join(format!("ends-{seg}.json")), rec_dir.join("stream.jsonl"), rec_dir.join("choices.jsonl"));
        let ends_b = read_capped(&ends_p, 1 << 20, "ends file")?;
        let kept_f = field(kept, "files")?;
        check_seal(&ends_b, field(kept_f, "ends")?, "ends file")?;
        let long = matches!(task.as_str(), "ES" | "EJ");
        // On resume ends is rewritten. The two chains must still start with every previously kept byte.
        for row in segments { known(nat(row, "segment")? == seg, "a change of private segment")?; }
        // So must they with what the next driver found and mended after one that died.
        let own = log[..log.iter().position(|r| std::ptr::eq(r, kept)).unwrap_or(0)].iter().filter(|r| is(r, "record"));
        let rests = own.filter_map(|r| if string(r, "state").ok() == Some("kept") { Some(field(r, "files")) } else { r.get("mended").map(|m| field(m, "files")) })
            .collect::<Result<Vec<_>>>()?;
        let chain = |path: &Path, name: &str, each: &mut dyn FnMut(Value)| -> Result<Value> {
            let (what, file) = (format!("private {name}"), open(path, &format!("private {name}"))?);
            // The judge of a short unit takes every row, so that its memory grows with the file.
            known(long || file.metadata()?.len() <= SHORT_BYTES, &format!("{what} exceeds size limit"))?;
            let before = rests.iter().map(|files| field(files, name)).collect::<Result<Vec<_>>>()?;
            stream::sealed_rows(file, field(kept_f, name)?, &before, name == "choices", each)
        };
        let matched = if long { opts.handoff.map(places).unwrap_or_default() } else { BTreeSet::new() };
        let (mut kept_rows, mut sbodies, mut cbodies) = (stream::Kept::new(&matched), Vec::new(), Vec::new());
        // The earlier states that the window says it showed, and the first row that this judge does not know.
        let (mut shown, mut foreign) = (BTreeSet::new(), None);
        let shdr = chain(&stream_p, "stream", &mut |row| {
            if foreign.is_none() { foreign = evidence::foreign(&row); }
            if is(&row, "past") { shown.extend(nat(&row, "order")); }
            if long { kept_rows.add(row) } else { sbodies.push(row) }
        })?;
        if long { sbodies = kept_rows.rows(); }
        let chdr = chain(&choices_p, "choices", &mut |row| cbodies.push(row))?;

        let ends = json::parse(&ends_b).map_err(|_| bad("invalid JSON in ends file"))?;
        known(string(&ends, "format")? == "c600-k2-ends-1", "unknown ends format")?;
        ensure(field(&ends, "header")? == &shdr && ["attempt", "build", "fixture", "unit"].iter().all(|k| field(&chdr, k).ok() == field(&shdr, k).ok()), "header mismatch across record files")?;
        let want_att = sha256_hex(format!("{}.evidence-{seg}", unit_name.replace('/', ".")).as_bytes());
        ensure(string(&shdr, "unit")? == unit_name && string(&shdr, "attempt")? == want_att, "private record belongs to another unit or attempt")?;
        ensure(string(&shdr, "build")? == prog, "private record belongs to another run")?;
        known(string(&shdr, "fixture")? == start_files, "the start facts are those of another start")?;
        if let Some(kind) = &foreign { gap.cut = Some(missing(format!("the program wrote rows that this judge does not know: {kind}"))); }
        let mut numbered = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        for choice in &cbodies {
            let kind = string(choice, "kind")?;
            match kind {
                "look" | "delivery" | "decision" | "press" | "pressed" => {
                    let id = nat(choice, if kind == "pressed" { "press" } else { kind })?;
                    ensure(id > 0 && numbered.insert((kind, id)), "a repeated choice number")?;
                }
                "dropped" => (),
                _ => hold(&mut gap.cut, Err(missing("unknown driver choice")))?,
            }
            if kind == "press" { ensure(inputs.insert(nat(choice,"row")?), "an input row was used twice")?; }
        }
        hold(&mut gap.cut, known(log.iter().filter(|r| is(r,"input")).all(|r| nat(r,"n").is_ok_and(|n| inputs.contains(&n))),
            "a driver input without its press"))?;
        let held = held(&log);
        for press in cbodies.iter_mut().filter(|r| string(r, "kind").ok() == Some("press")) {
            let row = nat(press, "row").ok().and_then(|n| log.get((n as usize).wrapping_sub(1)));
            let Some(input) = row.filter(|r| is(r,"input")).and_then(|r| r.get("action")) else {
                hold(&mut gap.cut, Err(missing("no input for a driver press")))?;
                continue
            };
            let down = Some(Value::Bool(held.contains(&nat(press, "row")?)));
            let own = [("keys", keys(input)), ("input", Some(field(input,"do")?.clone())), ("key", input.get("key").cloned()), ("held", down)];
            if let Value::Object(press) = press {
                for (name, to) in own {
                    press.remove(name);
                    if let Some(to) = to { press.insert(name.into(), to); }
                }
            }
        }
        let launches = list(&ends, "launches")?;
        let unseen = unseen(kept, &log, launches, long).or_else(|open| hold(&mut gap.cut, Err(open)).map(|_| BTreeSet::new()))?;
        for (l, number) in launches.iter().zip(1..) {
            let w = field(l, "works")?;
            if unseen.contains(&number) { continue }
            if l.get("exit").is_none_or(|x| *x == Value::Null) || w.get("dispatch") == Some(&Value::Null) || w.get("job") == Some(&Value::Null) || w.get("research") == Some(&Value::Null) {
                hold(&mut gap.cut, Err(missing("launch exit or work count is null")))?;
            }
        }

        let end_solves = list(&ends, "solves")?;
        ensure(end_solves.len() == solve_names.len(), "kept solves count disagrees with ends")?;
        let sealed_f = field(sealed_row, "files")?;
        // An object can support a task even when it is not read by the mechanical replay.
        for (name,seal) in sealed_f.as_object().ok_or_else(|| missing("unreadable closing file seals"))? {
            // The journal and the notes of each solve are read below. Those in the copy that a solve keeps of itself are files like any other.
            if name.rsplit_once('/').is_some_and(|(folder, leaf)| {
                matches!(leaf, "journal" | "notes") && solve_names.iter().any(|solve| solve.as_str() == Some(folder))
            }) { continue }
            let path = world.join(safe_rel(name)?);
            hold(&mut gap.cut, check_file(&path, seal, "file of the world"))?;
        }
        let mut seen = BTreeSet::new();
        for picture in log.iter().filter(|r| is(r,"seen")) {
            let sha = string(picture,"frame")?;
            known(digest(sha), "missing picture digest")?;
            if seen.insert(sha) {
                let pixels = read_capped(&ev_dir.join(format!("frames/{sha}.png")),64 << 20,"recorded picture");
                hold(&mut gap.cut, pixels.and_then(|pixels|
                    ensure(!pixels.is_empty() && sha256_hex(&pixels)==sha,"the recorded picture was replaced")))?;
            }
        }
        let (mut folders, mut rels) = (Vec::new(), Vec::new());
        for (i, rv) in solve_names.iter().enumerate() {
            let rel = rv.as_str().ok_or_else(|| missing("unreadable solve name"))?;
            let folder = world.join(safe_rel(rel)?);
            if !folder.join("journal").is_file() { return Err(missing("missing solve journal")); }
            let seal = field(sealed_f, &format!("{rel}/journal"))?;
            let sj = pair(seal).ok_or_else(|| missing("unreadable seal of the solve journal"))?.1;
            ensure(sj == string(&end_solves[i], "journal")?, "closing sealed journal disagrees with ends")?;
            check_file(&folder.join("journal"), seal, "solve journal")?;
            let notes = folder.join(c600_session::NOTES);
            if let Some(seal) = sealed_f.get(&format!("{rel}/{}",c600_session::NOTES)) {
                check_file(&notes, seal, "origin notes")?;
            } else {
                known(!notes.try_exists()?, "origin notes without a closing seal")?;
            }
            folders.push(folder);
            rels.push(rel);
        }
        let mut lost = Vec::new();
        if foreign.is_none() {
            let read = evidence::for_unit(&stream_p, &ends_p, &folders, shown, &unseen, task == "ES");
            hold(&mut gap.cut, read.and_then(|read| {
                (lost, gap.open) = (read.lost, read.open);
                let works = field(&read.said, "works")?;
                // Without the counts of the launches that are named there is no sum, and every other launch was held against its own.
                known(!unseen.is_empty() || ["dispatch", "job"].iter().all(|kind| works.get(kind) != Some(&Value::Null)), "unconfirmed work counts in evidence")
            }))?;
        }
        known_exits(&log, &mut sbodies, &cbodies, &unseen, long);
        v.unseen = unseen;
        // The driver writes a start down before it starts the program. One without a launch is known only where the driver then found no program.
        let never = |part: &[Value]| part.iter().any(|r| is(r, "closed") && r.get("code") == Some(&Value::Null) && r.get("ended") == Some(&Value::Bool(false)))
            && !part.iter().any(|r| is(r, "opened") || is(r, "seen"));
        let starts = self::parts(&log, &sbodies, &cbodies);
        let without = starts.iter().filter(|(launch, part)| launch.is_none() && never(part)).count();
        hold(&mut gap.cut, known(!long || starts.len() <= launches.len() + without, "a start of the program that no launch belongs to"))?;

        let main_idx = rels.iter().position(|&r| r == "session").or_else(|| rels.iter().position(|r| r.ends_with("/session"))).unwrap_or(0);
        let (mut main_rep, pid, mut research) = (Value::Null, std::process::id(), Vec::new());
        let mut others = Vec::new();
        for (i, (folder, seal)) in folders.iter().zip(end_solves.iter()).enumerate() {
            if task == "M6" && m6::is_practice(folder)? { continue }
            let first = input::frame(&mut BufReader::new(File::open(folder.join("journal"))?))?;
            if first.is_some_and(|frame| evidence::is_research(&frame.value)) {
                // It has no turns to replay. `evidence` has followed its journal.
                research.push(folder.as_path());
                continue;
            }
            let mut expect = seal.clone();
            if task == "M3" && i == main_idx {
                let ops = field(&start, "operands")?;
                if let Value::Object(ref mut m) = expect { m.insert("pieces".into(), Value::Array(vec![field(ops, "X")?.clone(), field(ops, "Z")?.clone()])); }
            }
            let (te, tr) = (scratch.join(format!(".k2-unit-exp-{pid}-{i}.json")), scratch.join(format!(".k2-unit-rep-{pid}-{i}.json")));
            let _ = fs::remove_file(&te);
            let _ = fs::remove_file(&tr);
            fs::write(&te, expect.canonical()).map_err(|_| missing("cannot write temporary expectation"))?;
            let res = replay(folder, &te, &tr);
            let _ = fs::remove_file(&te);
            let rb = fs::read(&tr).ok();
            let _ = fs::remove_file(&tr);
            if let (Err(f), false) = (&res, i == main_idx) {
                if f.exit != 2 { hold(&mut gap.cut, res.map(drop))?; continue }
            }
            res?;
            let rep = json::parse(&rb.ok_or_else(|| missing("missing temporary replay output"))?).map_err(|_| bad("unreadable replay output"))?;
            hold(&mut gap.cut, check_imported(&rep, task == "M10"))?;
            if i == main_idx { main_rep = rep; }
            else if task == "EJ" { others.push(rep); }
        }

        let entries = list(&main_rep, "entries")?;
        let base_e = if prepared == 0 { entries.first() } else { entries.iter().find(|e| nat(e, "number").ok() == Some(prepared)) }
            .ok_or_else(|| bad("start prepared entry missing in replay"))?;
        ensure(base_e.get("after") == Some(&start_digest), "start state digest disagrees with replay")?;
        check_targets(entries, prepared)?;
        // A sealed null origin leaves the replay, input and import checks intact.
        // Only a task requiring a particular source needs more.

        let judged = matches!(task.as_str(), "M1" | "M2" | "M3" | "M4" | "M5" | "M6" | "M7" | "M8" | "M9" | "M10" | "M11" | "ES" | "EJ");
        let (mut pictures, mut unm, mut extra) = (Vec::new(), Vec::new(), Value::Null);
        let mut handed = |hp: &Path| -> Result<()> {
            let ho = read_json(hp, 32 << 20, "handoff file")?;
            known(string(&ho, "format")? == "c600-k2-handoff-1" && string(&ho, "unit")? == unit_name, "the handoff is that of another unit")?;
            v.statement = ho.get("statement").cloned().unwrap_or(Value::Null);
            if task == "EJ" { extra = ho.get("ej").cloned().unwrap_or(Value::Null); }
            let pmap = prefix_map(&folders[main_idx].join("journal"))?;
            let looks: BTreeMap<u64, &Value> = cbodies.iter().filter(|r| is(r, "look")).filter_map(|r| Some((nat(r, "look").ok()?, r))).collect();
            for pic in list(&ho, "pictures")? {
                let (look, img) = (nat(pic, "look")?, field(pic, "image")?);
                // A handoff that was made of another log says nothing of this unit.
                let row = looks.get(&look)
                    .and_then(|r| log.get((nat(r, "row").ok()? as usize).wrapping_sub(1)));
                known(row.is_some_and(|r| r.get("frame") == Some(img) && r.get("journal") == pic.get("journal")),
                    "the handoff has a picture that the evidence log does not have")?;
                let (jlen, jsha) = pair(field(pic, "journal")?).ok_or_else(|| missing("unreadable journal of a picture"))?;
                let pref = *pmap.get(&(jlen, jsha.to_owned())).ok_or_else(|| bad("picture journal prefix disagrees with solve journal"))?;
                let f = pic.get("frame").unwrap_or(&Value::Null);
                if *f == Value::Null {
                    unm.push(format!("look {look}: {}", pic.get("reason").and_then(Value::as_str).unwrap_or("unmatched picture")));
                } else {
                    known(img.as_str().is_some_and(|sha| seen.contains(sha)), "no recorded pixels for the matched picture")?;
                    pictures.push((look, img.clone(), shown_as(f)?, pref));
                }
            }
            Ok(())
        };
        match opts.handoff {
            Some(hp) => hold(&mut gap.cut, handed(hp))?,
            None if judged && task != "EJ" => hold(&mut gap.cut, Err(missing("no handoff of matched pictures was given")))?,
            None => (),
        }

        // G4 and G5 go together. A task whose judge does not ask for them itself calls this.
        let ends = || general_ends(&sbodies, &cbodies);
        let whole = gap.cut.is_none();
        let general = |into: &mut Option<Failure>| -> Result<()> {
            let ended = ends();
            if ended.as_ref().is_err_and(|f| f.exit == 2) { return ended; }
            let commits = general_commits(&main_rep, &sbodies, &cbodies, prepared, whole);
            hold(into, ended)?;
            hold(into, commits)
        };
        let asks = !judged || matches!(task.as_str(), "M5" | "M9" | "M11" | "EJ");
        if gap.cut.is_some() {
            if asks { general(&mut gap.cut)? } else { hold(&mut gap.cut, ends())? }
            return gap.cut.take().map_or(Ok(()), Err);
        }
        if !judged {
            v.missing.push(format!("task {task} has no task-specific judge yet"));
            general(&mut gap.open)?;
            if let Some(open) = gap.open.take() { return Err(open); }
            v.general = "Passed";
            return Ok(());
        }

        v.general = "Passed";
        let (overall, lines): (m1::Outcome, Vec<m1::Outcome>) = match task.as_str() {
            "M1" => { v.task_judge = "M1"; (m1::judge(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest), true), vec![]) }
            "M2" => {
                v.task_judge = "M2";
                let by = |second: bool| {
                    let judge = if second { m1::m2_arranged } else { m1::m2 };
                    let (outcome, lines) = judge(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest));
                    (outcome, lines.to_vec())
                };
                match m2_text(&log, parts[0], task_file()) {
                    Some(version) => by(version == 2),
                    // It is failed only where it fails by either text.
                    None => {
                        v.missing.push("nobody knows which text of M2 the solver had: the driver's first row does not name the second version and the task file that this judge was built with (pins.tasks, pins.tasks_digest)".into());
                        let fails = |outcome| matches!(outcome, m1::Outcome::Failed | m1::Outcome::Contradiction);
                        let second = by(true);
                        if fails(second.0) && fails(by(false).0) { second } else { (m1::Outcome::Unprovable, vec![m1::Outcome::Unprovable; 5]) }
                    }
                }
            }
            "M3" => { v.task_judge = "M3"; let (o, l) = m1::m3(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest), field(&start, "operands")?); (o, l.to_vec()) }
            "M4" => { v.task_judge = "M4"; let (o, l) = m1::m4(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M5" | "M11" => {
                let named = field(&start, "operands")?;
                let found = if task == "M5" {
                    v.task_judge = "M5";
                    let (filters, finished) = (m5::filters(&folders[main_idx])?, v.end.as_deref() == Some("finish"));
                    m5::m5(&main_rep, &sbodies, &cbodies, &filters, prepared, named, finished, &v.statement)
                } else {
                    v.task_judge = "M11";
                    m5::m11(&main_rep, &sbodies, &cbodies, &pictures, prepared, named)
                };
                v.lines = found.lines.iter().map(|&o| text(label(o))).collect();
                v.missing.extend(found.open);
                if let Some((place, inside)) = found.end {
                    v.facts = object([("in_layer", Value::Bool(inside)), ("name", m5::name(place).as_deref().map_or(Value::Null, text)), ("place", int(place))]);
                }
                general(&mut gap.open)?;
                (found.outcome, found.lines)
            }
            "M7" => { v.task_judge = "M7"; let (o, l) = m1::m7(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M8" => { v.task_judge = "M8"; let (o, l) = m1::m8(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M6" | "M10" => {
                let solves = rels.iter().zip(&folders).zip(end_solves).map(|((rel, folder), seal)| (*rel, folder, seal)).collect();
                let kept = m6::kept(&m6::Place { world: &world, sealed: sealed_f, start: start_path, facts: &start, log: &log, solves, main: main_idx, scratch })?;
                let (name, judge) = if task == "M6" { ("M6", m6::m6 as m6::Judge) } else { ("M10", m6::m10 as m6::Judge) };
                v.task_judge = name;
                let (o, l) = judge(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest), &kept);
                (o, l.to_vec())
            }
            "EJ" => {
                general(&mut gap.open)?;
                let said = ej::judge(ej::Played { world: &world, sealed: sealed_f,
                    closed: &sha256_hex(sealed_row.canonical().as_bytes()), extra: &extra, start: &start, prepared,
                    main: entries, others: &others, rows: &sbodies, choices: &cbodies, log: &log, pictures: &pictures });
                (v.facts, v.reasons, v.missing) = (said.facts, said.failed, said.open);
                (said.outcome, said.lines.to_vec())
            }
            "ES" => {
                v.task_judge = "ES";
                let lost: Vec<_> = lost.iter().map(|l| (l.launch, l.rows, l.commands)).collect();
                let made = es::made(&folders[main_idx])?;
                let unit = es::Unit { run: parts[0], report: &main_rep, rows: &sbodies, choices: &cbodies, pictures: &pictures, log: &log, prepared, made: &made, lost: &lost };
                let said = es::judge(&unit, &es::Model::load()?);
                (v.facts, v.reasons, v.missing) = (said.facts, said.failed, said.open);
                (said.outcome, said.lines.to_vec())
            }
            "M9" => {
                v.task_judge = "M9";
                general(&mut gap.open)?;
                let played = m9::Played { report: &main_rep, rows: &sbodies, choices: &cbodies, start: &start, prepared, genesis: string(&end_solves[main_idx], "genesis")?, statement: &v.statement, research: &research };
                let lines = m9::judge(&played)?;
                for (i, f) in lines.iter().enumerate().filter_map(|(i, line)| Some((i + 1, line.as_ref().err()?))) {
                    if f.exit == 2 { &mut v.reasons } else { &mut v.missing }.push(format!("line {i}: {}", f.detail));
                }
                m9::outcome(&lines)
            }
            _ => unreachable!(),
        };
        v.lines = lines.iter().map(|&o| text(label(o))).collect();
        hold(&mut gap.open, passes(&task, overall, ends))?;
        let overall = match gap.open.take() {
            None => overall,
            Some(open) => {
                v.general = "Unprovable";
                v.missing.insert(0, open.detail);
                if overall == m1::Outcome::Passed { m1::Outcome::Unprovable } else { overall }
            }
        };
        let asked = if task == "M2" && m2_text(&log, parts[0], task_file()) != Some(1) { ARRANGED } else { &task };
        match overall {
            m1::Outcome::Passed => {
                v.verdict = "Passed";
                if !short { v.reasons.push(format!("{task} met all its requirements and the record passed the general checks")); }
            }
            m1::Outcome::Failed => {
                v.verdict = "Failed";
                let bad_l: Vec<String> = lines.iter().enumerate().filter(|(_, o)| matches!(o, m1::Outcome::Failed | m1::Outcome::Contradiction))
                    .map(|(i, _)| format!("line {} ({})", i + 1, requirement(asked,i))).collect();
                if v.reasons.is_empty() { v.reasons.push(if bad_l.is_empty() { format!("{task} failed to show {}", requirement(asked,0)) }
                    else { format!("task {task} failed at {}", bad_l.join(", ")) }); }
            }
            m1::Outcome::Contradiction => { v.verdict = "Failed"; v.general = "Failed"; v.reasons.push(format!("contradictory evidence in task {task}")); }
            m1::Outcome::Unprovable => {
                v.verdict = "Unprovable";
                if v.missing.is_empty() {
                    let open = lines.iter().enumerate().filter(|(_, o)| **o==m1::Outcome::Unprovable);
                    v.missing.extend(open.map(|(line, _)| format!("{task} lacks evidence for {}",requirement(asked,line))));
                    if v.missing.is_empty() {
                        // Nothing was judged line by line, or what is missing belongs to none of the lines.
                        v.missing.push(if lines.is_empty() { format!("{task} lacks evidence for {}",requirement(asked,0)) }
                            else { format!("{task} lacks evidence that belongs to no single line") });
                    }
                }
                v.missing.extend(unm);
                v.missing.extend(gaps(asked, &sbodies, &cbodies, &main_rep));
            }
        }
        Ok(())
    };
    if let Err(f) = run(&mut v) {
        if f.exit == 2 { v.verdict = "Failed"; v.general = "Failed"; v.reasons.push(f.detail); }
        else {
            v.verdict = "Unprovable";
            v.general = "Unprovable";
            let told = [gap.cut.take(), gap.open.take(), Some(f)];
            v.missing.splice(0..0, told.into_iter().flatten().map(|f| f.detail));
        }
    }
    // No task names another end than `finish`, and the packet counts a stopped unit as failed until its class is proven.
    if short {
        v.verdict = "Failed";
        v.reasons.insert(0, format!("the unit ended before its finish: {}", v.end.as_deref().unwrap_or_default()));
    }
    v
}

/// Judge one played unit and write the canonical JSON verdict to `out` (outside the unit folder). Without the judge's own files there is
/// none (`OWN_FILES`).
pub fn unit(unit_folder: &Path, start: &Path, out: &Path, opts: UnitOptions<'_>) -> Result<Value> {
    let wrong = |detail: String| Failure { exit: USAGE, detail };
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()
        .map_err(|_| wrong("the output's folder does not exist".into()))?;
    let file = out.file_name().filter(|f| !f.to_string_lossy().contains(':')).ok_or_else(|| wrong("no name for the output file".into()))?;
    for (folder, what) in [(Some(unit_folder), "unit"), (opts.world, "world"), (opts.record, "record")] {
        if folder.and_then(|f| f.canonicalize().ok()).is_some_and(|f| parent.starts_with(f)) {
            return Err(wrong(format!("the output lies inside the {what} folder")));
        }
    }
    model::root()?;
    let mut out_file = File::create_new(parent.join(file)).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => wrong("the output file already exists".into()),
        k => wrong(format!("cannot create the output file ({k:?})")),
    })?;
    let verdict = evaluate(unit_folder, start, &opts, &parent);
    let payload = verdict.to_json();
    out_file.write_all((payload.canonical() + "\n").as_bytes())?;
    out_file.flush()?;
    match verdict.exit() {
        0 => Ok(payload),
        2 => Err(bad(verdict.reasons.join("; "))),
        _ => Err(missing(verdict.missing.join("; "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three saved macros, a lock, and then the prepared move, as M3 starts; and three moves with a layout step after them, as
    /// M11 starts. Must never happen: the move of M3 is taken back and nobody sees it, because it is not among the first ones.
    #[test]
    fn what_was_prepared_is_not_taken_back() {
        let entry = |number: u64, history: &str, target: Value| {
            let fields = [("number", int(number)), ("history", text(history)), ("target", target)];
            Value::Object(fields.map(|(k, v)| (k.to_owned(), v)).into())
        };
        let m3 = ["desk", "desk", "desk", "none", "moves"];
        let m11 = ["moves", "moves", "moves", "layout"];
        for (start, free) in [(&m3[..], None), (&m11[..], Some(4))] {
            let prepared = start.len() as u64;
            let made = start.iter().zip(1..).map(|(history, n)| entry(n, history, Value::Null));
            let made: Vec<Value> = made.chain([entry(prepared + 1, "moves", Value::Null)]).collect();
            for target in 1..=prepared + 1 {
                let all: Vec<Value> = made.iter().cloned().chain([entry(prepared + 2, "moves", int(target))]).collect();
                let allowed = target > prepared || Some(target) == free;
                assert_eq!(check_targets(&all, prepared).is_ok(), allowed, "{start:?}: {target}");
            }
        }
    }

    #[test]
    fn the_same_order_in_two_solves_of_a_launch() {
        let row = |kind: &str, fields: &[(&str, Value)]| {
            let all = [("kind", text(kind)), ("launch", int(2))].into_iter().chain(fields.iter().cloned());
            Value::Object(all.map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let mut rows = vec![];
        for (id, epoch, state) in [(1, 12, "other"), (2, 13, "main")] {
            rows.push(row("opening", &[("opening", int(id)), ("epoch", int(epoch))]));
            rows.push(row("press", &[("id", int(id)), ("at", int(id))]));
            rows.push(row("begin", &[("id", int(id)), ("work", text("dispatch")), ("opening", int(id))]));
            rows.push(row("dispatch", &[("id", int(id)), ("row", text(&sha256_hex(b"jumble.twist.menu"))),
                ("press", int(id)), ("events", int(0))]));
            rows.push(row("action", &[("id", int(id)), ("work", text("dispatch")), ("order", int(502)), ("state", text(state))]));
            rows.push(row("closing", &[("opening", int(id))]));
        }
        let choices = [row("press", &[("press", int(2)), ("at", int(2))]),
                       row("pressed", &[("press", int(2)), ("at", int(3)), ("events", int(1)), ("outcome", text("done"))])];
        let turn = row("turn", &[("number", int(502)), ("epoch", int(13)), ("caller", text("shell")),
            ("row", text("jumble.twist.menu")), ("after", text("main"))]);
        let report = object([("entries", Value::Array(vec![turn]))]);
        general_commits(&report, &rows, &choices, 501, true).unwrap();
    }

    /// A report that does not say how many notes it could not place leaves the origin of every macro open.
    /// Each row is an action's kind, the head after it and the step at which the solver then is, as the replay report has them.
    #[test]
    fn a_move_to_a_line_keeps_the_prepared_steps() {
        let strays = |rows: &[(&str, u64, u64)], prepared: u64| -> Vec<u64> {
            let rows: Vec<Value> = (1..).zip(rows).map(|(number, &(kind, head, step))| {
                object([("number", int(number)), ("kind", text(kind)), ("head", int(head)), ("place", object([("step", int(step))]))])
            }).collect();
            astray(rows.iter(), prepared).into_iter().collect()
        };
        // Two words are prepared. The solver goes back to their end, which is no stray, and then to the first of them, which is.
        let own = [("word", 1, 1), ("word", 2, 2), ("word", 3, 3), ("branch", 2, 2), ("word", 5, 5), ("branch", 3, 3), ("branch", 1, 1)];
        assert_eq!(strays(&own, 2), [7]);
        // The start can end with the return to a checkpoint. That has a node of its own, and a move to the step leads to the
        // checkpoint's, also where the solver had opened a line there, which has no node.
        let back = [("word", 1, 1), ("record", 1, 1), ("word", 3, 3), ("return", 4, 1)];
        let then = |more: &[(&'static str, u64, u64)]| strays(&[&back, more].concat(), 4);
        assert_eq!(then(&[("word", 5, 5), ("branch", 1, 1), ("word", 7, 7), ("branch", 5, 5)]), [0; 0]);
        assert_eq!(then(&[("branch", 1, 5), ("word", 6, 6), ("return", 7, 5), ("word", 8, 8), ("branch", 1, 5)]), [0; 0]);
        // The word that the start took back is above its end and no step of the solver's all the same.
        assert_eq!(then(&[("branch", 3, 3)]), [5]);
        let undone = [("word", 1, 1), ("word", 2, 2), ("undo", 1, 1)];
        assert_eq!(strays(&[&undone[..], &[("branch", 2, 2), ("word", 5, 5), ("branch", 1, 1)]].concat(), 3), [4]);
        // What does not say its head proves nothing for the solver.
        let blank = object([("number", int(2)), ("kind", text("branch"))]);
        assert_eq!(astray([object([("number", int(1)), ("head", int(1))]), blank].iter(), 1).len(), 1);
    }

    #[test]
    fn a_report_says_that_it_placed_every_note() {
        let report = |name: &str, ignored: Value| object([("entries", Value::Array(vec![])), ("actions", int(0)), (name, ignored)]);
        assert!(check_imported(&report("ignored_notes", int(0)), false).is_ok());
        for (name, ignored) in [("another name", int(0)), ("ignored_notes", Value::Null), ("ignored_notes", int(1))] {
            assert_eq!(check_imported(&report(name, ignored), false).unwrap_err().exit, 4);
        }
    }

    /// Two commits by the code editor's own key, and the driver's presses that are kept. Only a whole record proves a fault by what is
    /// not in it.
    #[test]
    fn a_press_that_can_be_missing_proves_no_fault() {
        let row = |kind: &str, at: u64, fields: &[(&str, Value)]| {
            let all = [("kind", text(kind)), ("launch", int(1)), ("at", int(at)), ("seq", int(at))].into_iter().chain(fields.iter().cloned());
            Value::Object(all.map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let command = "operation.execute";
        let mut rows = vec![row("opening", 1, &[("opening", int(1)), ("epoch", int(7))])];
        for (id, at) in [(1, 20), (2, 40)] {
            rows.push(row("begin", at, &[("id", int(id)), ("work", text("dispatch")), ("opening", int(1))]));
            rows.push(row("dispatch", at + 1, &[("id", int(id)), ("row", text(&sha256_hex(command.as_bytes()))), ("press", int(0)), ("events", int(0))]));
            rows.push(row("action", at + 2, &[("id", int(id)), ("work", text("dispatch")), ("order", int(id)), ("state", int(id))]));
        }
        let entry = |id: u64| row("word", 0, &[("number", int(id)), ("epoch", int(7)), ("caller", text("shell")), ("row", text(command)), ("after", int(id))]);
        let report = object([("entries", Value::Array(vec![entry(1), entry(2)]))]);
        let sent = |id: u64, at: u64| vec![row("press", at, &[("press", int(id)), ("keys", int(1))]), row("pressed", at + 1, &[("press", int(id))])];
        let judged = |choices: &[Vec<Value>], whole: bool| {
            general_commits(&report, &rows, &choices.concat(), 0, whole).map_err(|f| (f.exit, f.detail))
        };
        let look = |at: u64| vec![row("look", at, &[])];
        judged(&[look(5), sent(1, 10), look(25), sent(2, 30)], true).unwrap();
        for (what, choices) in [("no press of the solver", [look(5), sent(1, 10), look(25)]), ("a press that another commit has", [look(5), sent(1, 10), vec![]])] {
            let said = |why: &str| Err((if why == what { 2 } else { 4 }, format!("action 2 ({command}): {why}")));
            assert_eq!(judged(&choices, true), said(what));
            assert_eq!(judged(&choices, false), said("the window named no press"));
        }
    }

    /// Each thing that the second text needs, and that nobody else than run 1 has the first one.
    #[test]
    fn m2_has_the_second_text_only_by_the_task_file_that_the_judge_knows() {
        let began = |pins: Value| object([("kind", text("began")), ("pins", pins)]);
        let named = |version: i64, file: &str| began(object([("tasks", Value::Int(version)), ("tasks_digest", text(file))]));
        let own = |version: i64| Some((version, "own".to_owned()));
        let good = named(2, "own");
        for run in ["run2", "run10", "trial"] {
            assert_eq!((m2_text(&[good.clone()], run, own(2)), m2_text(&[named(1, "own")], run, own(1))), (Some(2), None), "{run}");
        }
        let none = [
            ("no version", vec![began(object([("tasks_digest", text("own"))]))], own(2)), ("no digest", vec![began(object([("tasks", Value::Int(2))]))], own(2)),
            ("the first version", vec![named(1, "own")], own(2)), ("a third version", vec![named(3, "own")], own(2)),
            ("another file", vec![named(2, "another")], own(2)), ("the judge has the first file", vec![good.clone()], own(1)),
            ("the judge has a third file", vec![named(3, "own")], own(3)), ("the judge has no file", vec![good.clone()], None),
            ("another file later", vec![good.clone(), named(2, "another")], own(2)), ("another version later", vec![good.clone(), named(1, "own")], own(2)),
            ("no pins later", vec![good.clone(), object([("kind", text("began"))])], own(2)), ("no row at all", vec![], own(2)),
        ];
        for (what, log, own) in none { assert_eq!(m2_text(&log, "run2", own), None, "{what}"); }
        assert_eq!(m2_text(&[good.clone(), good.clone()], "run2", own(2)), Some(2));
        assert_eq!([began(object([])), named(1, "another"), good].map(|row| m2_text(&[row], "run1", own(2))), [Some(1), Some(1), None]);
        assert!(task_file().is_some_and(|(version, file)| version > 0 && file.len() == 64));
    }

    /// Without it nobody can tell panels from a colour, so run 2's M2 stays open, and its answer names what is missing.
    #[test]
    fn m2_of_run_2_says_that_the_window_named_no_parts() {
        let row = |command: &str| object([("kind", text("dispatch")), ("row", text(&sha256_hex(command.as_bytes())))]);
        let named = |to: Value| { let mut row = row("work.layout.set"); let Value::Object(fields) = &mut row else { panic!() }; fields.insert("layout_parts".into(), to); row };
        let said = |task: &str, rows: &[Value]| !gaps(task, rows, &[], &Value::Null).is_empty();
        assert!(said(ARRANGED, &[named(int(4)), row("work.layout.set")]));
        assert!(!said("M2", &[row("work.layout.set")]));
        assert!(!said(ARRANGED, &[named(int(4)), row("twist.apply")]));
    }

    /// A change of the customisations goes by the same row, and the window tells nothing of it: the journal says that it was none by hand,
    /// so its row is not told. A row of an arrangement by hand that says nothing is told still.
    #[test]
    fn m2_tells_no_row_of_a_customisation() {
        let kind = |kind: &str, fields: &[(&str, Value)]| {
            let mut row = object([("kind", text(kind)), ("launch", int(7))]);
            let Value::Object(own) = &mut row else { panic!() };
            own.extend(fields.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
            row
        };
        let opening = kind("opening", &[("epoch", int(1)), ("opening", int(1))]);
        let went = |id: u64, order: u64| [
            kind("begin", &[("work", text("dispatch")), ("id", int(id)), ("opening", int(1))]),
            kind("action", &[("work", text("dispatch")), ("id", int(id)), ("order", int(order))]),
            kind("dispatch", &[("id", int(id)), ("row", text(&sha256_hex(b"work.layout.set")))]),
        ];
        let entry = |number: u64, by_hand: bool| object([("number", int(number)), ("epoch", int(1)), ("row", text("work.layout.set")), ("kind", text("layout_change")),
            ("before", text("same")), ("after", text("same")), ("stored_layout", Value::Bool(by_hand))]);
        let customisation: Vec<Value> = std::iter::once(opening.clone()).chain(went(9, 5)).collect();
        let report = object([("entries", Value::Array(vec![entry(5, false)]))]);
        assert!(gaps(ARRANGED, &customisation, &[], &report).is_empty(), "a customisation is told as an arrangement that said nothing");
        let hand: Vec<Value> = customisation.iter().cloned().chain(went(10, 6)).collect();
        let report = object([("entries", Value::Array(vec![entry(5, false), entry(6, true)]))]);
        assert_eq!(gaps(ARRANGED, &hand, &[], &report), ["the window did not say what a stored arrangement changed (layout_parts)"]);
        // Where the journal does not lead to the row, it is told as before.
        assert!(!gaps(ARRANGED, &customisation, &[], &Value::Null).is_empty());
    }

    /// Three rows as the program's host wrote them (its test `a_stored_arrangement_says_what_changed`): a pull at a panel, the way back, and
    /// the same arrangement once more, of which no press is known.
    #[test]
    fn m2_reads_the_rows_that_the_host_wrote() {
        let rows = [(r#""layout_parts":4,"layout_press":502,"#, 13), (r#""layout_parts":36,"layout_press":502,"#, 17), (r#""layout_parts":0,"#, 25)].map(|(told, seq)| {
            let row = format!(r#"{{"at":48191073710900,"decision":0,"events":0,"from":"host","id":2,"kind":"dispatch","launch":7,{told}"look":0,"press":0,"previews":0,"row":"fae85529362d97408ca30bc639c734365abca4bfc60671dc12ccb59d8119ebb7","seq":{seq}}}"#);
            json::parse(row.as_bytes()).unwrap()
        });
        assert_eq!(
            rows.iter().map(|row| (evidence::foreign(row), nat(row, "layout_parts").unwrap())).collect::<Vec<_>>(),
            [(None, 4), (None, 36), (None, 0)]
        );
        assert!(gaps(ARRANGED, &rows, &[], &Value::Null).is_empty());
    }

    /// The window can store a layout some time after the input that changed it, and names that input then.
    #[test]
    fn a_stored_layout_names_its_input_by_every_condition() {
        let row = |kind: &str, at: u64, fields: &[(&str, Value)]| {
            let all = [("kind", text(kind)), ("launch", int(1)), ("at", int(at)), ("seq", int(at))].into_iter().chain(fields.iter().cloned());
            Value::Object(all.map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let command = "work.layout.set";
        let rows = [
            row("opening", 1, &[("opening", int(1)), ("epoch", int(7))]),
            row("press", 21, &[("id", int(5))]),
            row("press", 31, &[("id", int(6))]),
            row("begin", 40, &[("id", int(9)), ("work", text("dispatch")), ("opening", int(1))]),
            row("dispatch", 41, &[("id", int(9)), ("row", text(&sha256_hex(command.as_bytes()))), ("press", int(0)), ("events", int(0)), ("layout_press", int(5))]),
            row("action", 42, &[("id", int(9)), ("work", text("dispatch")), ("order", int(1)), ("state", text("same"))]),
        ];
        let sent = |press: u64, at: u64| [row("press", at, &[("press", int(press)), ("input", text("click"))]),
            row("pressed", at + 2, &[("press", int(press)), ("events", int(2)), ("outcome", text("done"))])];
        let choices = [sent(1, 20), sent(2, 30)].concat();
        let entry = row("layout_change", 0, &[("number", int(1)), ("epoch", int(7)), ("caller", text("shell")), ("row", text(command)),
            ("before", text("same")), ("after", text("same")), ("stored_layout", Value::Bool(true))]);
        let report = object([("entries", Value::Array(vec![entry]))]);
        let judged = |rows: &[Value], choices: &[Value]| general_commits(&report, rows, choices, 0, true).map_err(|f| (f.exit, f.detail));
        judged(&rows, &choices).unwrap();
        let named = |at: usize, key: &str, to: Value| {
            let mut rows = rows.to_vec();
            let Value::Object(fields) = &mut rows[at] else { panic!() };
            fields.insert(key.into(), to);
            rows
        };
        // The window says that no input changed it.
        judged(&named(4, "layout_press", int(0)), &choices).unwrap();
        let away = |outcome: &str| {
            let mut choices = choices.clone();
            let Value::Object(fields) = &mut choices[1] else { panic!() };
            fields.insert("outcome".into(), text(outcome));
            choices
        };
        for (what, rows, choices) in [
            ("no such input", named(4, "layout_press", int(8)), choices.clone()),
            ("it is a posted key", named(1, "kind", text("pressed")), choices.clone()),
            ("the window heard it after the command", named(1, "seq", int(43)), choices.clone()),
            ("the driver did not put it in", rows.to_vec(), choices[2..].to_vec()),
            ("nobody knows what became of it", rows.to_vec(), away("unknown")),
            ("nobody knows when the window heard it", named(1, "at", Value::Null), choices.clone()),
        ] {
            assert_eq!(judged(&rows, &choices), Err((4, "action 1 (work.layout.set): the window named no matching input for the layout change".into())), "{what}");
        }
    }

    #[test]
    fn a_key_is_down_until_it_is_let_go() {
        let input = |what: &str, key: &str| object([("kind", text("input")), ("action", object([("do", text(what)), ("key", text(key))]))]);
        let let_go = |still: &[&str]| object([("kind", text("let go")), ("outcome", Value::Array(still.iter().map(|key| text(key)).collect()))]);
        let click = || input("click", "left");
        let log = [
            click(), input("hold", "Shift"), click(), let_go(&["Shift"]), click(), let_go(&[]), click(), // 7
            input("hold", "Shift"), input("hold", "K"), input("release", "K"), click(), input("release", "Shift"), click(),
        ];
        assert_eq!(held(&log), BTreeSet::from([3, 5, 9, 10, 11, 12]));
    }

    #[test]
    fn nothing_passes_over_an_end_that_nobody_knows() {
        let row = |kind: &str, own: &[(&str, Value)]| {
            let fields = [("kind", text(kind)), ("launch", int(2))].into_iter().chain(own.iter().cloned());
            Value::Object(fields.map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let ends = general_ends;
        let whole = [row("stop", &[("lost", int(0))]), row("exit", &[("code", int(0))])];
        let cases = [
            (vec![row("exit", &[("code", int(1))])], vec![]),
            (vec![row("stop", &[("lost", int(3))])], vec![]),
            (vec![row("end", &[("fate", text("unknown_outcome"))])], vec![]),
            (vec![row("rend", &[("fate", text("unknown_outcome"))])], vec![]),
            (vec![row("outcome", &[("fate", text("failed"))])], vec![]),
            (vec![row("outcome", &[("fate", text("unknown_outcome"))])], vec![]),
            (whole.to_vec(), vec![row("press", &[("press", int(1)), ("at", int(5)), ("outcome", text("unknown"))])]),
        ];
        for n in 1..=11 {
            let task = format!("M{n}");
            passes(&task, m1::Outcome::Passed, || ends(&whole, &[])).unwrap();
            for fate in ["completed", "cancelled", "refused"] {
                passes(&task, m1::Outcome::Passed, || ends(&[row("outcome", &[("fate", text(fate))])], &[])).unwrap();
            }
            for (rows, choices) in &cases {
                assert_eq!(passes(&task, m1::Outcome::Passed, || ends(rows, choices)).unwrap_err().exit, 4, "{task}");
                // What failed stays failed, and what is not proven stays so.
                for other in [m1::Outcome::Failed, m1::Outcome::Unprovable, m1::Outcome::Contradiction] { passes(&task, other, || ends(rows, choices)).unwrap() }
            }
        }
    }
}
