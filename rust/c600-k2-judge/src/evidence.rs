//! J1, the reader of the private stream of a run. The program and the driver write down in it what no journal holds:
//! the work that began and how it ended, the openings, the launches. The README's "The stream" has its rows.
//!
//! The stream is no witness for itself. Its form is read first, whole, and any fault of it refuses the stream (exit
//! 2). Then every row is held against ends that were kept apart from it and against the closed journals, in both
//! directions. Whatever one side has and the other has not is unprovable (exit 4), and never "nothing happened".
use super::*;
use std::array::from_fn;
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::PathBuf;

const STREAM: &str = "c600-k2-evidence-1";
const ENDS: &str = "c600-k2-ends-1";
/// The bounds of what is read, and with them of the memory: the stream, one row with its end, the ends, the solves
/// (each an open file) and the pieces of work that go on at once.
const STREAM_BYTES: u64 = 256 << 20;
const ROW_BYTES: u64 = 4096;
const ENDS_BYTES: u64 = 1 << 20;
const SOLVES: usize = 64;
const AT_ONCE: usize = 4096;

const HEADER: [&str; 5] = ["attempt", "build", "fixture", "format", "unit"];
const PRODUCERS: [&str; 2] = ["driver", "host"];
const WORKS: [&str; 2] = ["dispatch", "job"];
/// How a piece of work ends: the command layer's names, and `superseded` for a job that a newer one replaced. A command
/// ends with `running` when its job goes on.
const FATES: [&str; 8] =
    ["running", "committed", "completed", "refused", "failed", "cancelled", "superseded", "unknown_outcome"];
/// What the rows say and no other source shows, in any run: how work ended that left nothing in a journal, and which of
/// two solves was opened first.
const NEVER: [&str; 2] = ["works.said", "openings.order"];
/// Who writes a row of each kind, and what it holds beside `at`, `from`, `kind`, `launch` and `seq`.
const KINDS: [(&str, &str, &[&str]); 24] = [
    ("past", "host", &["epoch","id","row","frame","order","state"]),
    ("state", "host", &["opening","end","state"]),
    ("decision","host",&["press","look"]),
    ("rows","host",&["id","command","look","state","order","epoch","rows","last","actions"]),
    ("events","host",&["id","row","actions"]),
    ("actions","host",&["press","id","row","look","order","decision","frame","events"]),
    ("press", "host", &["id"]),
    ("pressed", "host", &["id", "press"]),
    ("dispatch", "host", &["id", "press", "events", "row", "previews", "look", "decision"]),
    ("refused", "host", &["id", "work", "command", "press", "actions"]),
    ("previews", "host", &["opening", "id", "order", "state", "command", "last", "actions"]),
    ("look", "host", &["previews"]),
    ("handed", "host", &["opening", "order", "id"]),
    ("done", "host", &["id", "state"]),
    ("frame", "host", &["epoch", "id", "row", "frame", "order", "previews", "state", "actions"]),
    ("delivery", "host", &["epoch", "id", "row", "frame"]),
    ("launch", "driver", &["nonce"]),
    ("exit", "driver", &["code"]),
    ("opening", "host", &["epoch", "genesis", "opening"]),
    ("closing", "host", &["opening"]),
    ("begin", "host", &["command", "id", "opening", "work"]),
    ("action", "host", &["id", "order", "state", "work"]),
    ("end", "host", &["fate", "id", "work"]),
    ("stop", "host", &["lost"]),
];

fn unprovable(what: impl std::fmt::Display) -> Failure {
    missing(format!("unprovable: {what}"))
}
/// What a source that stands apart from the stream has to confirm.
fn confirm(ok: bool, what: impl std::fmt::Display) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(unprovable(what))
    }
}
fn hash<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    string(v, k).ok().filter(|s| digest(s)).ok_or_else(|| bad(format!("invalid {k}")))
}
fn one_of(names: &[&str], v: &Value, k: &str) -> Result<usize> {
    let name = string(v, k)?;
    names.iter().position(|n| *n == name).ok_or_else(|| bad(format!("unknown {k}")))
}
fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value]> {
    required(v, k)?.as_array().ok_or_else(|| bad(format!("invalid {k}")))
}

/// The rows, each checked for its form, its place and its link to the one before it.
struct Rows {
    file: BufReader<File>,
    header: Value,
    /// How many rows were read, and the digest of the last line.
    count: u64,
    last: String,
}

impl Rows {
    fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        ensure(file.metadata()?.len() <= STREAM_BYTES, "the whole stream is too long")?;
        let mut rows = Self { file: BufReader::new(file), header: Value::Null, count: 0, last: String::new() };
        let header = rows.line()?.ok_or_else(|| bad("an empty stream"))?;
        ensure(header.get("format") == Some(&text(STREAM)), "a stream of an unknown format")?;
        let whole = HEADER.iter().all(|k| header.get(k).is_some());
        ensure(whole && header.as_object().is_some_and(|h| h.len() == HEADER.len()), "the header of the stream")?;
        rows.header = header;
        Ok(rows)
    }

    fn line(&mut self) -> Result<Option<Value>> {
        let mut line = Vec::new();
        if (&mut self.file).take(ROW_BYTES + 1).read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        ensure(line.len() as u64 <= ROW_BYTES, "a row of the stream is too long")?;
        ensure(line.pop() == Some(b'\n'), "a row of the stream is cut")?;
        let value = json::parse(&line).map_err(|_| bad("a row of the stream does not read"))?;
        ensure(value.canonical().as_bytes() == line, "a row of the stream in another form")?;
        self.last = sha256_hex(&line);
        Ok(Some(value))
    }

    /// The body of the next row.
    fn next(&mut self) -> Result<Option<Value>> {
        let before = self.last.clone();
        let Some(row) = self.line()? else { return Ok(None) };
        self.count += 1;
        let three = row.as_object().is_some_and(|row| row.len() == 3);
        ensure(three && nat(&row, "n")? == self.count, "a row of the stream is doubled or out of order")?;
        ensure(string(&row, "prev")? == before, "a row of the stream does not follow the one before it")?;
        let body = field(&row, "body")?;
        let (_, from, own) = KINDS[one_of(&KINDS.map(|kind| kind.0), body, "kind")?];
        let whole = ["at", "from", "kind", "launch", "seq"].iter().chain(own).all(|k| body.get(k).is_some());
        let fields = body.as_object().map_or(0, |body| body.len());
        ensure(whole && fields == own.len() + 5 && string(body, "from")? == from, "the fields of a row")?;
        Ok(Some(body.clone()))
    }
}

/// A closed solve, read along with the rows.
struct Solve {
    journal: BufReader<File>,
    genesis: String,
    /// The next opening or action, once something looked for it.
    ahead: Option<Value>,
    whole: Sha256,
    frames: u64,
    actions: u64,
    /// The actions that it had before the run.
    had: u64,
    openings: u64,
    last: String,
    open: bool,
    states: BTreeMap<u64,String>,
    wanted: std::sync::Arc<BTreeSet<u64>>,
}

impl Solve {
    /// `seal` is what was kept of the solve. The frames that it had before the run are none of the run's.
    fn open(folder: &Path, seal: &Value, number: usize, wanted: std::sync::Arc<BTreeSet<u64>>) -> Result<Self> {
        let mut journal = BufReader::new(File::open(folder.join("journal"))?);
        let first = input::frame(&mut journal)?.ok_or_else(|| bad("empty journal"))?;
        confirm(first.hash == hash(seal, "genesis")?, format!("solve {number} is another one than the run had"))?;
        let (skip, last) = (nat(seal, "start")?, string(&first.value, "start")?.into());
        // The run made a solve that it did not have before, so the start is its first opening.
        let ahead = (skip == 0).then_some(first.value);
        let (genesis, mut whole, open) = (first.hash, Sha256::new(), false);
        whole.update(&first.bytes);
        let states = BTreeMap::from([(0, String::clone(&last))]);
        let mut solve = Self { journal, genesis, ahead, whole, frames: 1, actions: 0, had: 0, openings: 0, last, open, states, wanted };
        while solve.frames < skip {
            confirm(solve.frame()?.is_some(), format!("the journal of solve {number} is short"))?;
        }
        solve.had = solve.actions;
        Ok(solve)
    }

    fn frame(&mut self) -> Result<Option<Value>> {
        let Some(frame) = input::frame(&mut self.journal)? else { return Ok(None) };
        self.frames += 1;
        self.whole.update(&frame.bytes);
        if let Some(tx) = frame.value.get("transaction") {
            self.actions += 1;
            self.last = string(tx, "post")?.into();
            if self.wanted.contains(&self.actions) { self.states.insert(self.actions,self.last.clone()); }
        }
        Ok(Some(frame.value))
    }

    /// The next opening or action, left where it is. What stands beside their order is the replay's to read.
    fn peek(&mut self) -> Result<Option<&Value>> {
        while self.ahead.is_none() {
            match self.frame()? {
                Some(frame) if string(&frame, "record")? == "command_workspace" => {}
                Some(frame) => self.ahead = Some(frame),
                None => break,
            }
        }
        Ok(self.ahead.as_ref())
    }

    fn next(&mut self) -> Result<Option<Value>> {
        self.peek()?;
        Ok(self.ahead.take())
    }
}

struct Work {
    opening: u64,
    command: Value,
    landed: bool,
}

struct Sums {
    /// By kind of work: how many began, none when a launch had no count of its own, and how they ended.
    begun: [Option<u64>; WORKS.len()],
    fates: [[u64; FATES.len()]; WORKS.len()],
}

/// The digest of the ID of the command that a durable action came from. A step of a rollback has that of its gesture.
fn command(tx: &Value) -> Result<Value> {
    let id = string(tx, "command")?;
    let gesture = if string(tx, "row")? == "session.rollback" { id.rsplit_once('#') } else { None };
    Ok(text(&sha256_hex(gesture.map_or(id, |(gesture, _)| gesture).as_bytes())))
}

/// Reads the rows of one launch against what the driver kept of it.
fn launch(rows: &mut Rows, end: &Value, number: u64, solves: &mut [Solve], sums: &mut Sums) -> Result<()> {
    let mut heads: [(u64, u64, String); PRODUCERS.len()] = Default::default();
    let mut works: BTreeMap<(usize, u64), Work> = BTreeMap::new();
    let mut open: BTreeMap<u64, usize> = BTreeMap::new();
    let mut presses = BTreeSet::new();
    // Two hosts can use the same revision or device numbers. Consume one earlier cause per answer.
    let mut waiting = BTreeMap::new();
    let mut frames = BTreeMap::new();
    let mut delivered = BTreeMap::<_, Option<(usize,u64)>>::new();
    let mut revisions = BTreeMap::new();
    let (mut begun, mut openings, mut stopped) = ([0; WORKS.len()], 0, false);
    loop {
        let row = rows.next()?.ok_or_else(|| unprovable(format!("launch {number} has no last row")))?;
        let kind = string(&row, "kind")?;
        let first = heads.iter().all(|head| head.0 == 0);
        ensure(nat(&row, "launch")? == number && first == (kind == "launch"), "a row outside its launch")?;
        let head = &mut heads[one_of(&PRODUCERS, &row, "from")?];
        let (seq, at) = (nat(&row, "seq")?, nat(&row, "at")?);
        ensure(seq > head.0 && at >= head.1, "a row of the stream is doubled or out of order")?;
        confirm(seq == head.0 + 1, format!("rows of launch {number} did not arrive"))?;
        *head = (seq, at, sha256_hex(row.canonical().as_bytes()));
        ensure(!stopped || kind == "exit", "a row of the program after its last")?;
        match kind {
            "launch" => confirm(hash(&row, "nonce")? == hash(end, "nonce")?, "a launch that the driver does not know")?,
            "opening" => {
                openings += 1;
                let (id, genesis) = (nat(&row, "opening")?, hash(&row, "genesis")?);
                confirm(id == openings, format!("an opening of launch {number} has no row"))?;
                // A solve and its restored backup have one start. Their later openings have epochs of their own.
                let (mut known, mut found) = (false, None);
                for (at, solve) in solves.iter_mut().enumerate().filter(|(_, solve)| solve.genesis == genesis) {
                    known = true;
                    let fits = solve.peek()?.is_some_and(|frame| frame.get("epoch") == row.get("epoch"));
                    found = found.or((fits && !solve.open).then_some(at));
                }
                confirm(known, "an opening of a solve that was not handed in")?;
                let no = || unprovable(format!("no journal goes on with opening {id} of launch {number}"));
                let at = found.ok_or_else(no)?;
                solves[at].next()?;
                solves[at].open = true;
                solves[at].openings += 1;
                open.insert(id, at);
            }
            "closing" => {
                let id = nat(&row, "opening")?;
                let at = open.remove(&id).ok_or_else(|| bad("a closing without its opening"))?;
                solves[at].open = false;
                confirm(works.values().all(|work| work.opening != id), "work without an end when its solve closed")?;
            }
            "begin" => {
                let (work, id) = (one_of(&WORKS, &row, "work")?, nat(&row, "id")?);
                begun[work] += 1;
                ensure(id >= begun[work], "work that begins twice")?;
                confirm(id == begun[work], format!("a {} of launch {number} has no row", WORKS[work]))?;
                let opening = nat(&row, "opening")?;
                ensure(opening == 0 || open.contains_key(&opening), "work outside an opening")?;
                ensure(works.len() < AT_ONCE, "more work at once than the reader holds")?;
                let command = field(&row, "command")?.clone();
                ensure(command == Value::Null || hash(&row, "command").is_ok(), "invalid command")?;
                works.insert((work, id), Work { opening, command, landed: false });
            }
            "action" => {
                let work = works.get_mut(&(one_of(&WORKS, &row, "work")?, nat(&row, "id")?));
                let work = work.ok_or_else(|| bad("an action of work that does not go on"))?;
                let at = *open.get(&work.opening).ok_or_else(|| bad("an action outside an opening"))?;
                let fits = match solves[at].next()?.as_ref().and_then(|frame| frame.get("transaction")) {
                    Some(tx) => {
                        nat(tx, "order")? == nat(&row, "order")?
                            && string(tx, "post")? == hash(&row, "state")?
                            && command(tx)? == work.command
                    }
                    None => false,
                };
                confirm(fits, format!("the journal of solve {} does not go on with this action", at + 1))?;
                work.landed = true;
            }
            "end" => {
                let (kind, fate) = (one_of(&WORKS, &row, "work")?, one_of(&FATES, &row, "fate")?);
                let work = works.remove(&(kind, nat(&row, "id")?));
                let work = work.ok_or_else(|| bad("an end of work that does not go on"))?;
                let fits = match FATES[fate] {
                    "running" => WORKS[kind] == "dispatch",
                    "committed" => work.landed,
                    "refused" => !work.landed,
                    _ => true,
                };
                confirm(fits, "work whose end does not fit what it did")?;
                sums.fates[kind][fate] += 1;
            }
            "stop" => {
                confirm(nat(&row, "lost")? == 0, format!("the program lost rows of launch {number}"))?;
                confirm(works.is_empty() && open.is_empty(), format!("work without an end in launch {number}"))?;
                stopped = true;
            }
            "exit" => {
                confirm(stopped, format!("launch {number} has no last row of the program"))?;
                confirm(row.get("code") == Some(field(end, "exit")?), "the driver saw another exit")?;
                break;
            }
            _ => {
                for &name in KINDS[one_of(&KINDS.map(|k| k.0), &row, "kind")?].2 {
                    match (name, kind) {
                        ("command" | "last" | "state", _) | ("row", "dispatch") => { hash(&row, name)?; }
                        ("work", _) => { one_of(&WORKS, &row, name)?; }
                        _ => { nat(&row, name)?; }
                    }
                }
                let key = match kind {
                    "press" => { presses.insert(nat(&row, "id")?); continue }
                    "pressed" => {
                        confirm(presses.contains(&nat(&row, "press")?), "a posted key without its press")?;
                        continue
                    }
                    "handed" | "done" => (false, [nat(&row,"id")?, 0, 0, 0]),
                    "state" => {
                        ensure(nat(&row,"end")? <= 1 && open.contains_key(&nat(&row,"opening")?), "drafts outside opening")?;
                        continue
                    }
                    "frame" | "delivery" | "past" => (true, [nat(&row,"epoch")?, nat(&row,"id")?, nat(&row,"row")?, nat(&row,"frame")?]),
                    _ => continue,
                };
                if kind == "past" {
                    let (at,limit) = delivered.remove(&key).flatten().ok_or_else(|| unprovable("past without unique delivery"))?;
                    let order = nat(&row,"order")?;
                    let state = solves[at].states.get(&order).filter(|_|order<=limit);
                    confirm(state.map(String::as_str)==Some(hash(&row,"state")?), "past differs from journal")?;
                    continue
                }
                if kind == "handed" {
                    revisions.insert(nat(&row,"id")?,nat(&row,"opening")?);
                }
                if kind == "frame" {
                    let owner = if open.len()==1 { open.values().next() }
                        else { revisions.get(&nat(&row,"order")?).and_then(|id| open.get(id)) };
                    let position = owner.map(|&at| (at,solves[at].actions));
                    frames.entry(key).and_modify(|v| *v=None).or_insert(position);
                }
                if kind == "delivery" { delivered.insert(key,frames.remove(&key).flatten()); }
                if matches!(kind, "handed" | "frame") {
                    *waiting.entry(key).or_insert(0usize) += 1;
                } else {
                    let count = waiting.get_mut(&key).ok_or_else(|| unprovable(format!("{kind} without its cause")))?;
                    *count -= 1;
                    if *count == 0 { waiting.remove(&key); }
                }
            }
        }
    }
    let kept = required(end, "producers")?;
    for (name, (count, _, last)) in PRODUCERS.iter().zip(&heads) {
        let kept = field(kept, name)?;
        let same = nat(kept, "rows")? == *count && string(kept, "last")? == last;
        confirm(same, format!("the {name} of launch {number} ended at another row"))?;
    }
    let same = nat(end, "rows")? == rows.count && string(end, "last")? == rows.last;
    confirm(same, format!("the stream of launch {number} ended at another row"))?;
    let kept = required(end, "works")?;
    for (i, name) in WORKS.iter().enumerate() {
        if field(kept, name)? == &Value::Null {
            sums.begun[i] = None;
            continue;
        }
        let (count, rows) = (nat(kept, name)?, begun[i]);
        confirm(count == rows, format!("launch {number} began {count} of the kind {name}, and {rows} have rows"))?;
        sums.begun[i] = sums.begun[i].map(|sum| sum + count);
    }
    Ok(())
}

/// Reads the stream of a run. `ends` was kept apart from it, and `folders` are the closed solves that it lists, in its
/// order. Writes nothing. A source beside the stream confirms every number of the answer but those under `said`, the
/// program's own word. A number that no source has is null. `unprovable` names what is not confirmed.
pub fn evidence(stream: &Path, ends: &Path, folders: &[PathBuf]) -> Result<Value> {
    let mut rows = Rows::open(stream)?;
    let mut wanted = BTreeSet::new();
    while let Some(r) = rows.next()? {
        if string(&r,"kind")?=="past" { wanted.insert(nat(&r,"order")?); }
    }
    let wanted = std::sync::Arc::new(wanted);
    let ends = document(ends, ENDS_BYTES)?;
    ensure(ends.get("format") == Some(&text(ENDS)), "ends of an unknown format")?;
    let mut rows = Rows::open(stream)?;
    confirm(required(&ends, "header")? == &rows.header, "the stream is that of another run")?;
    let (seals, launches) = (list(&ends, "solves")?, list(&ends, "launches")?);
    let (count, given) = (seals.len(), folders.len());
    ensure(count <= SOLVES, "more solves than the reader opens")?;
    confirm(count == given, format!("the run had {count} solves, and {given} were handed in"))?;
    let mut solves: Vec<Solve> = Vec::new();
    for (i, (folder, seal)) in folders.iter().zip(seals).enumerate() {
        solves.push(Solve::open(folder, seal, i + 1,wanted.clone())?);
    }
    let mut sums = Sums { begun: [Some(0); WORKS.len()], fates: Default::default() };
    for (i, end) in launches.iter().enumerate() {
        launch(&mut rows, end, i as u64 + 1, &mut solves, &mut sums)?;
    }
    confirm(rows.next()?.is_none(), "a launch that the driver does not know")?;
    let mut read = Vec::new();
    for (i, (mut solve, seal)) in solves.into_iter().zip(seals).enumerate() {
        let what = format!("the journal of solve {}", i + 1);
        confirm(solve.next()?.is_none(), format!("{what} holds an opening or an action without a row"))?;
        let same = nat(seal, "frames")? == solve.frames && nat(seal, "length")? == solve.actions;
        let (last, run) = (string(seal, "last")? == solve.last, int(solve.actions - solve.had));
        let whole = hash(seal, "journal")? == hex(&solve.whole.finish());
        confirm(same && last && whole, format!("{what} is not as the run left it"))?;
        read.push(object([("genesis", text(&solve.genesis)), ("openings", int(solve.openings)), ("actions", run)]));
    }
    let fates = |i: usize| object(from_fn::<_, { FATES.len() }, _>(|fate| (FATES[fate], int(sums.fates[i][fate]))));
    let work = |i: usize| sums.begun[i].map(|n| object([("began", int(n)), ("said", fates(i))]));
    let works = object(from_fn::<_, { WORKS.len() }, _>(|i| (WORKS[i], work(i).unwrap_or(Value::Null))));
    let unknown = WORKS.iter().zip(sums.begun).filter(|(_, n)| n.is_none()).map(|(name, _)| format!("works.{name}"));
    let unprovable = NEVER.iter().map(|name| name.to_string()).chain(unknown);
    Ok(object([
        ("launches", int(launches.len() as u64)),
        ("solves", Value::Array(read)),
        ("works", works),
        ("unprovable", Value::Array(unprovable.map(|name| text(&name)).collect())),
    ]))
}
