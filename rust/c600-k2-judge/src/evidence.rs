//! J1, the reader of the private stream of a run. The program and the driver write down in it what no journal holds:
//! the work that began and how it ended, the openings, the launches. The README's "The stream" has its rows.
//!
//! The stream is no witness for itself. Its form is read first, whole, and any fault of it refuses the stream (exit
//! 2). Then every row is held against ends that were kept apart from it and against the closed journals, in both
//! directions. Whatever one side has and the other has not is unprovable (exit 4), and never "nothing happened".
use super::*;
use crate::stream::{Key, Window, ROW_BYTES};
use std::array::from_fn;
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::PathBuf;

const STREAM: &str = "c600-k2-evidence-1";
const ENDS: &str = "c600-k2-ends-1";
/// The bounds of what is held, whatever the length of the stream: a row (`ROW_BYTES`), the ends, the solves (each an open file), the
/// pieces of work that go on at once, and the frames that still wait for a word of the display (`Window`).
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
/// How a practice copy ends: closed, closed with the program, never started, died or did not open, or still there when the program
/// went.
const COPY_ENDS: [&str; 5] = ["completed", "cancelled", "refused", "failed", "unknown_outcome"];
/// What the rows say and no other source shows, in any run: how work ended that left nothing in a journal, and which of
/// two solves was opened first.
const NEVER: [&str; 2] = ["works.said", "openings.order"];
/// Who writes a row of each kind, and what it holds beside `at`, `from`, `kind`, `launch` and `seq`.
const KINDS: [(&str, &str, &[&str]); 41] = [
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
    ("copy", "host", &["id"]),
    ("outcome", "host", &["id", "fate", "code"]),
    ("ropen", "host", &["opening", "epoch"]),
    ("rclose", "host", &["opening"]),
    ("rbegin", "host", &["opening", "id", "row", "command"]),
    ("rfile", "host", &["opening", "id", "order", "state", "actions"]),
    ("rend", "host", &["opening", "id", "fate", "state", "last", "order", "actions"]),
    ("rread", "host", &["opening", "id", "row", "state", "last", "look", "order", "actions"]),
    ("rrefused", "host", &["opening", "row", "command"]),
    ("overlay", "host", &["state", "last", "look", "rows"]),
    ("counted", "host", &["id", "row", "state", "rows", "events", "last"]),
    ("checked", "host", &["id", "last", "actions"]),
    ("saved", "host", &["id", "row", "last"]),
    ("located", "host", &["id", "look", "order", "state", "press"]),
    ("help", "host", &["press", "row"]),
    ("view", "host", &["row", "look"]),
    ("density", "host", &["press", "was", "now"]),
    ("stop", "host", &["lost"]),
];

// The window may name the press that actually dirtied the layout. Zero means automatic. It may also say what changed.
fn layout_fields(body: &Value) -> usize {
    let stores = string(body,"kind").ok()==Some("dispatch") && string(body,"row").ok()==Some(&sha256_hex(b"work.layout.set"));
    ["layout_press", "layout_parts"].iter().filter(|key| stores && nat(body,key).is_ok()).count()
}

/// The kind of a body that this reader does not know, or not with these fields. A later program wrote it.
pub(crate) fn foreign(row: &Value) -> Option<String> {
    let word = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("");
    let kind = word("kind");
    let known = row.as_object().is_some_and(|body| KINDS.iter().any(|(own, from, fields)| {
        kind == *own && word("from") == *from && body.len() == fields.len() + 5 + layout_fields(row) && fields.iter().all(|k| body.contains_key(*k))
    }));
    if known { return None }
    let plain = !kind.is_empty() && kind.len() < 32 && kind.bytes().all(|c| c.is_ascii_lowercase());
    Some(if plain { kind.into() } else { "a row without a kind".into() })
}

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
        let mut rows = Self { file: BufReader::new(File::open(path)?), header: Value::Null, count: 0, last: String::new() };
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
        ensure(whole && fields == own.len() + 5 + layout_fields(body) && string(body, "from")? == from, "the fields of a row")?;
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
    /// Whether its last opening has no action yet.
    fresh: bool,
    /// Whether it is a session of the research view, whose openings and actions have the research rows.
    research: bool,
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
        let research = is_research(&first.value);
        // The run made a solve that it did not have before, so the start is its first opening.
        let ahead = (skip == 0).then_some(first.value);
        let (genesis, mut whole, open) = (first.hash, Sha256::new(), false);
        whole.update(&first.bytes);
        let states = BTreeMap::from([(0, String::clone(&last))]);
        let mut solve = Self { journal, genesis, ahead, whole, frames: 1, actions: 0, had: 0, openings: 0, last, open, fresh: false, research, states, wanted };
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

/// Whether a journal with this first frame is that of a research session.
pub(crate) fn is_research(genesis: &Value) -> bool {
    genesis.get("profile") == Some(&text("research"))
}

struct Work {
    opening: u64,
    command: Value,
    landed: bool,
}

/// The rows that a launch lost behind its completed `app.exit`, and how many commands began among them. The journal has one
/// action there, the pause of the running time.
pub(crate) struct Lost {
    pub launch: u64,
    pub rows: u64,
    pub commands: u64,
}

struct Sums {
    judge: bool,
    /// The first thing that nobody confirms and that takes nothing from the other rows.
    open: Option<Failure>,
    /// The losses of that one kind, for a reader that takes them. For every other reader a lost row is a lost record.
    lost: Option<Vec<Lost>>,
    /// By kind of work: how many began, none when a launch had no count of its own, and how they ended.
    begun: [Option<u64>; WORKS.len()],
    fates: [[u64; FATES.len()]; WORKS.len()],
    /// What was in force of the solver's customisations, row by row, and the launches of which that is not confirmed.
    customisations: Vec<Value>,
    unsaid: BTreeSet<u64>,
}

impl Sums {
    /// Leaves it open and reads on. What a later row contradicts must not hide behind it.
    fn leave(&mut self, ok: bool, what: impl std::fmt::Display) {
        if !ok {
            self.open.get_or_insert_with(|| unprovable(what));
        }
    }
}

/// The digest of the ID of the command that a durable action came from. A step of a rollback has that of its gesture, and the
/// place in the box of a file that was opened or saved under a name has that of the document's command.
pub(crate) fn command(tx: &Value) -> Result<Value> {
    let id = string(tx, "command")?;
    let numbered = |step: &str| step.strip_prefix("box-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let gesture = match string(tx, "row")? {
        "session.rollback" => id.rsplit_once('#'),
        "file.box.set" => id.rsplit_once('#').filter(|(_, step)| *step == "box" || numbered(step)),
        _ => None,
    };
    Ok(text(&sha256_hex(gesture.map_or(id, |(gesture, _)| gesture).as_bytes())))
}

/// The solve that `app.exit` left open goes on in its journal with the pause of its time and nothing else: what follows
/// is the next opening's or the journal's end, and both are read as always.
fn paused_by_exit(host: &mut HostState, solves: &mut [Solve]) -> Result<bool> {
    if !host.works.is_empty() || host.open.len() != 1 || !host.research_open.is_empty() || !host.research_jobs.is_empty() {
        return Ok(false);
    }
    let Some((_, at)) = host.open.pop_first() else { return Ok(false) };
    solves[at].open = false;
    let frame = solves[at].next()?;
    let Some(tx) = frame.as_ref().and_then(|frame| frame.get("transaction")) else { return Ok(false) };
    let own = format!("pause/{}/{}/timer", nat(field(tx, "revision")?, "epoch")?, nat(tx, "order")?.saturating_sub(1));
    Ok(string(tx, "row")? == "session.timer.stop" && string(tx, "command")? == own && string(tx, "caller")? == "shell"
        && field(tx, "recipe")? == &Value::Null && string(tx, "pre")? == string(tx, "post")?)
}

/// Whether the program took this action by itself: it paused the running time. It does so before the command that it came
/// with, or as the first action of an opening, which then has a command of its own.
fn paused(tx: &Value) -> bool {
    let id = || -> Result<String> {
        let (epoch, order) = (nat(field(tx, "revision")?, "epoch")?, nat(tx, "order")?);
        Ok(format!("pause/{epoch}/{}/timer", order.saturating_sub(1)))
    };
    tx.get("row") == Some(&text("session.timer.stop"))
        && tx.get("pre") == tx.get("post")
        && id().is_ok_and(|id| tx.get("command") == Some(&text(&id)))
}

/// An open research session: whether it had been there before, and which of the solves it is once its opening is done.
struct Research {
    reopened: bool,
    at: Option<usize>,
}

struct ResearchJob {
    opening: u64,
    row: String,
    command: Value,
}

/// The jobs that leave an action in the journal of their research session, each time that they complete, and how the name of their
/// record begins. The research host (`c600-research`, `panel/host.rs`) has no others that write a record.
const DURABLE: [(&str, &str); 4] = [
    ("research.check.run", "research.run/"), ("research.run.reproduce", "research.reproduction/"), ("research.claim.make", CLAIM), ("research.claim.edit", CLAIM),
];
/// The end of a run or a reproduction names it. That of a claim names nothing, and gives zeros.
const CLAIM: &str = "claim/";

/// Follows the end of a research job into the journal of its session.
fn researched(row: &Value, job: &ResearchJob, session: &mut Research, solves: &mut [Solve]) -> Result<()> {
    let completed = string(row, "fate")? == "completed";
    if completed && job.row == sha256_hex(b"research.open") {
        session.at = Some(research_opened(session.reopened, hash(row, "last")?, solves)?);
        return Ok(());
    }
    let mut own = None;
    if let Some(at) = session.at {
        let next = solves[at].peek()?.and_then(|frame| frame.get("transaction"));
        own = next.filter(|tx| command(tx).is_ok_and(|id| id == job.command)).cloned().map(|tx| (at, tx));
    }
    let Some((at, tx)) = own else {
        let durable = DURABLE.iter().any(|(name, _)| job.row == sha256_hex(name.as_bytes()));
        return confirm(!(completed && durable), "a research action that no journal holds");
    };
    let last = hash(row, "last")?;
    let begins = DURABLE.iter().find(|(name, _)| tx.get("row") == Some(&text(name))).map(|(_, begins)| *begins);
    let named = |write: &Value| {
        let name = string(write, "name").ok().zip(begins).and_then(|(name, begins)| name.strip_prefix(begins));
        name.is_some_and(|name| name == last || begins == Some(CLAIM) && last.bytes().all(|digit| digit == b'0'))
    };
    let fits = completed
        && job.row == sha256_hex(string(&tx, "row")?.as_bytes())
        && nat(&tx, "order")? == solves[at].actions
        && string(&tx, "pre")? == string(&tx, "post")?
        && history::writes(&tx).any(named);
    confirm(fits, format!("the journal of solve {} does not go on with this research action", at + 1))?;
    solves[at].next()?;
    Ok(())
}

/// The research session that goes on with this opening: that of the first frame `genesis`. An earlier program gave zeros there, and
/// then only one may fit.
fn research_opened(reopened: bool, genesis: &str, solves: &mut [Solve]) -> Result<usize> {
    let first = text(if reopened { "command_epoch" } else { "command_session" });
    let mut fits = Vec::new();
    for (at, solve) in solves.iter_mut().enumerate().filter(|(_, solve)| solve.research && !solve.open) {
        let named = solve.genesis == genesis || genesis.bytes().all(|digit| digit == b'0');
        if named && solve.peek()?.is_some_and(|frame| frame.get("record") == Some(&first)) {
            fits.push(at);
        }
    }
    confirm(!fits.is_empty(), "a research session that was not handed in")?;
    confirm(fits.len() == 1, "nothing says which research session was opened")?;
    let solve = &mut solves[fits[0]];
    if !reopened {
        solve.next()?;
    }
    let begun = solve.next()?.is_some_and(|frame| frame.get("record") == Some(&text("command_epoch")));
    confirm(begun, "a research session that has no such opening")?;
    solve.open = true;
    solve.openings += 1;
    Ok(fits[0])
}

/// One outstanding result per window. Only a live frame of the adopted revision,
/// acknowledged before the next commit, proves that the result stood on screen.
struct Pending {
    opening: u64,
    order: u64,
    state: String,
    revision: Option<u64>,
    adopted: bool,
    frames: Window<()>,
}

impl Pending {
    fn shown(&mut self, kind: &str, row: &Value, key: Key) -> Result<bool> {
        match kind {
            "handed" if nat(row,"opening")? == self.opening && nat(row,"order")? == self.order => {
                self.revision = Some(nat(row,"id")?);
                self.adopted = false;
            }
            "done" if self.revision == Some(nat(row,"id")?) => {
                ensure(string(row,"state")? == self.state, "the screen revision disagrees with the committed state")?;
                self.adopted = true;
            }
            "frame" if self.adopted && self.revision == Some(nat(row,"order")?) && nat(row,"actions")? & 1 == 1 => {
                self.frames.put(key, ());
            }
            "delivery" => return Ok(self.frames.get(&key).is_some()),
            _ => {}
        }
        Ok(false)
    }
}

#[derive(Default)]
struct HostState {
    pending: Option<Pending>,
    /// The `app.exit` that goes on, and whether the row before this one is its completed end.
    exiting: Option<u64>,
    left: bool,
    head: (u64, u64, String),
    works: BTreeMap<(usize, u64), Work>,
    open: BTreeMap<u64, usize>,
    presses: BTreeSet<u64>,
    tickets: BTreeSet<u64>,
    // Two hosts can use the same revision or device numbers. Consume one earlier cause per answer.
    waiting: BTreeMap<u64, usize>,
    // How often a frame was drawn and is not confirmed yet, and the solve that it shows with its number of actions, if one alone fits.
    frames: Window<(usize, Option<(usize, u64)>)>,
    delivered: Window<Option<(usize, u64)>>,
    revisions: BTreeMap<u64, u64>,
    begun: [u64; WORKS.len()],
    openings: u64,
    research_openings: u64,
    research_open: BTreeMap<u64, Research>,
    research_begun: u64,
    research_jobs: BTreeMap<u64, ResearchJob>,
    stopped: bool,
    opened_any: bool,
    /// How the program first said that it found its customisations, and whether it has said which are in force.
    found: Option<u64>,
    customised: bool,
}

/// Whether the window says that this copy never started, and it told nothing. Then nobody can have counted its work.
fn absent(outcomes: &BTreeMap<u64, bool>, id: u64, copy: &HostState) -> bool {
    copy.head.0 == 0 && outcomes.get(&id) == Some(&true)
}

fn is_copy_of(row_launch: u64, parent: u64) -> bool {
    (row_launch >> 32) == parent && (row_launch & 0xFFFF_FFFF) > 0
}

/// Closes what was still open in a launch that broke off. The next one can open the same solves again. What the program did not say any
/// more can only be at the end, because its rows are numbered: an action among it stands in a journal and has no row here.
fn broke_off(host: &mut HostState, solves: &mut [Solve], sums: &mut Sums) {
    if host.stopped { return }
    sums.leave(host.pending.is_none(), "the last commit has no confirmed result on screen");
    for &at in host.open.values().chain(host.research_open.values().filter_map(|session| session.at.as_ref())) { solves[at].open = false; }
}

/// Reads the rows of one launch (and any practice-copy launches it opened) against what the driver kept of it. `unseen` says that the
/// record names it as one whose end nobody saw: then the program's last rows and its own counts can be missing, and nothing else.
fn launch(rows: &mut Rows, end: &Value, number: u64, unseen: bool, solves: &mut [Solve], sums: &mut Sums) -> Result<()> {
    let mut driver: (u64, u64, String) = Default::default();
    let mut main = HostState::default();
    let mut copies: BTreeMap<u64, HostState> = BTreeMap::new();
    let mut announced: BTreeSet<u64> = BTreeSet::new();
    // How each practice copy ended, as the window that started it says. An earlier program does not say it.
    let mut outcomes: BTreeMap<u64, bool> = BTreeMap::new();
    let mut missed = 0;
    loop {
        let row = rows.next()?.ok_or_else(|| unprovable(format!("launch {number} has no last row")))?;
        let kind = string(&row, "kind")?;
        let from = one_of(&PRODUCERS, &row, "from")?;
        let row_launch = nat(&row, "launch")?;
        let first = driver.0 == 0 && main.head.0 == 0 && copies.is_empty();
        let is_main = row_launch == number;
        ensure(first == (kind == "launch"), "a row outside its launch")?;
        ensure(is_main || (from == 1 && is_copy_of(row_launch, number)), "a row outside its launch")?;
        let (seq, at) = (nat(&row, "seq")?, nat(&row, "at")?);
        let head = if from == 0 {
            &mut driver
        } else if is_main {
            ensure(!main.stopped, "a row of the program after its last")?;
            &mut main.head
        } else {
            confirm(announced.contains(&row_launch), "a practice copy before its announcement")?;
            let copy = copies.get_mut(&row_launch).ok_or_else(|| bad("missing copy"))?;
            ensure(!copy.stopped, "a row of the program after its last")?;
            &mut copy.head
        };
        ensure(seq > head.0 && at >= head.1, "a row of the stream is doubled or out of order")?;
        let gap = seq - head.0 - 1;
        *head = (seq, at, sha256_hex(row.canonical().as_bytes()));
        if gap > 0 {
            let left = is_main && from == 1 && main.left && copies.is_empty() && sums.lost.is_some();
            let told = left && kind == "stop" && nat(&row, "lost")? == gap && paused_by_exit(&mut main, solves)?;
            confirm(told, format!("rows of launch {row_launch} did not arrive"))?;
            missed = gap;
        }
        if from == 0 {
            match kind {
                "launch" => confirm(hash(&row, "nonce")? == hash(end, "nonce")?, "a launch that the driver does not know")?,
                "exit" if unseen && !main.stopped => {
                    std::iter::once(&mut main).chain(copies.values_mut()).for_each(|host| broke_off(host, solves, sums));
                    confirm(row.get("code") == Some(field(end, "exit")?), "the driver saw another exit")?;
                    break;
                }
                "exit" => {
                    confirm(main.stopped, format!("launch {number} has no last row of the program"))?;
                    // Nobody says how a copy ended, or its process. Its own rows still say all that it did, up to its last one below.
                    sums.leave(outcomes.len() == copies.len(), format_args!("a practice copy of launch {number} has no end"));
                    for (&cl, copy) in copies.iter().filter(|&(cl, copy)| !absent(&outcomes, *cl, copy)) {
                        confirm(outcomes.get(&cl) != Some(&true), format!("copy {cl} of launch {number} never started, and it has rows"))?;
                        confirm(copy.opened_any, format!("copy {cl} of launch {number} has no opening"))?;
                        confirm(copy.stopped, format!("copy {cl} of launch {number} has no last row"))?;
                    }
                    confirm(row.get("code") == Some(field(end, "exit")?), "the driver saw another exit")?;
                    break;
                }
                _ => return Err(bad("a row of the driver")),
            }
            continue;
        }
        if kind == "copy" {
            ensure(is_main, "a copy cannot open another copy")?;
            let id = nat(&row, "id")?;
            ensure(is_copy_of(id, number) && announced.insert(id), "invalid copy launch")?;
            copies.entry(id).or_default();
            continue;
        }
        if kind == "outcome" {
            ensure(is_main, "a copy cannot tell how a copy ended")?;
            let (id, fate) = (nat(&row, "id")?, one_of(&COPY_ENDS, &row, "fate")?);
            // A copy that closed exits with 0, or with 4 when it kept an unsaved text. One that never started has no code.
            let codes: &[u64] = match COPY_ENDS[fate] { "completed" | "cancelled" => &[0, 4], "refused" => &[0], _ => &[] };
            let code = nat(&row, "code")?;
            confirm(codes.is_empty() || codes.contains(&code), format!("a practice copy with another end than its exit code {code}"))?;
            confirm(announced.contains(&id), "the end of a practice copy that was not announced")?;
            ensure(outcomes.insert(id, COPY_ENDS[fate] == "refused").is_none(), "a practice copy that ends twice")?;
            continue;
        }
        let host = if is_main { &mut main } else { copies.get_mut(&row_launch).unwrap() };
        host.left = false;
        match kind {
            "opening" => {
                host.openings += 1;
                host.opened_any = true;
                if !host.customised {
                    sums.unsaid.insert(row_launch);
                }
                let (id, genesis) = (nat(&row, "opening")?, hash(&row, "genesis")?);
                confirm(id == host.openings, format!("an opening of launch {row_launch} has no row"))?;
                // A solve and its restored backup have one start. Their later openings have epochs of their own.
                let (mut known, mut found) = (false, None);
                for (at, solve) in solves.iter_mut().enumerate().filter(|(_, solve)| solve.genesis == genesis) {
                    known = true;
                    let fits = solve.peek()?.is_some_and(|frame| frame.get("epoch") == row.get("epoch"));
                    if fits && !solve.open {
                        confirm(found.replace(at).is_none(), "ambiguous solve opening")?;
                    }
                }
                confirm(known, "an opening of a solve that was not handed in")?;
                let no = || unprovable(format!("no journal goes on with opening {id} of launch {row_launch}"));
                let at = found.ok_or_else(no)?;
                solves[at].next()?;
                (solves[at].open, solves[at].fresh) = (true, true);
                solves[at].openings += 1;
                host.open.insert(id, at);
            }
            "closing" => {
                let id = nat(&row, "opening")?;
                let at = host.open.remove(&id).ok_or_else(|| bad("a closing without its opening"))?;
                solves[at].open = false;
                confirm(host.works.values().all(|work| work.opening != id), "work without an end when its solve closed")?;
            }
            "begin" => {
                let (work, id) = (one_of(&WORKS, &row, "work")?, nat(&row, "id")?);
                host.begun[work] += 1;
                ensure(id >= host.begun[work], "work that begins twice")?;
                confirm(id == host.begun[work], format!("a {} of launch {row_launch} has no row", WORKS[work]))?;
                let opening = nat(&row, "opening")?;
                ensure(opening == 0 || host.open.contains_key(&opening), "work outside an opening")?;
                ensure(host.works.len() < AT_ONCE, "more work at once than the reader holds")?;
                let command = field(&row, "command")?.clone();
                ensure(command == Value::Null || hash(&row, "command").is_ok(), "invalid command")?;
                host.works.insert((work, id), Work { opening, command, landed: false });
            }
            "action" => {
                let work = host.works.get_mut(&(one_of(&WORKS, &row, "work")?, nat(&row, "id")?));
                let work = work.ok_or_else(|| bad("an action of work that does not go on"))?;
                let at = *host.open.get(&work.opening).ok_or_else(|| bad("an action outside an opening"))?;
                let first = std::mem::take(&mut solves[at].fresh);
                let fits = match solves[at].next()?.as_ref().and_then(|frame| frame.get("transaction")) {
                    Some(tx) => {
                        if sums.judge && matches!(string(tx,"kind")?, "commit"|"jumble_move"|"jumble_word"|"crossing"|"exit")
                            && !string(tx,"command")?.starts_with("start/") && string(tx,"row")? != "session.checkpoint.restore" {
                            // The display can pass a frame over, so that nobody knows whether that result was seen: no proof, and no fault either.
                            sums.leave(host.pending.is_none(), "the next commit came before the previous result stood on screen");
                            host.pending = Some(Pending { opening: work.opening, order: nat(tx,"order")?,
                                state: string(tx,"post")?.to_owned(), revision: None, adopted: false, frames: Window::default() });
                        }
                        let own = command(tx)? == work.command;
                        let its = if paused(tx) { string(&row, "work")? == "dispatch" && !work.landed && (first || !own) } else { own };
                        its && nat(tx, "order")? == nat(&row, "order")? && string(tx, "post")? == hash(&row, "state")?
                    }
                    None => false,
                };
                confirm(fits, format!("the journal of solve {} does not go on with this action", at + 1))?;
                work.landed = true;
            }
            "end" => {
                let (kind, fate) = (one_of(&WORKS, &row, "work")?, one_of(&FATES, &row, "fate")?);
                let work = host.works.remove(&(kind, nat(&row, "id")?));
                let work = work.ok_or_else(|| bad("an end of work that does not go on"))?;
                let fits = match FATES[fate] {
                    "running" => WORKS[kind] == "dispatch",
                    "committed" => work.landed,
                    "refused" => !work.landed,
                    _ => true,
                };
                confirm(fits, "work whose end does not fit what it did")?;
                host.left = FATES[fate] == "completed" && WORKS[kind] == "dispatch" && host.exiting == Some(nat(&row, "id")?);
                if is_main {
                    sums.fates[kind][fate] += 1;
                }
            }
            "ropen" => {
                host.research_openings += 1;
                if !host.customised {
                    sums.unsaid.insert(row_launch);
                }
                let id = nat(&row, "opening")?;
                let mode = nat(&row, "epoch")?;
                ensure(mode <= 1, "invalid research open mode")?;
                confirm(id == host.research_openings, format!("a research opening of launch {row_launch} has no row"))?;
                host.research_open.insert(id, Research { reopened: mode == 1, at: None });
            }
            "rclose" => {
                let id = nat(&row, "opening")?;
                let session = host.research_open.remove(&id).ok_or_else(|| bad("a research closing without its opening"))?;
                confirm(host.research_jobs.values().all(|job| job.opening != id), "research job without an end when its session closed")?;
                if let Some(at) = session.at {
                    solves[at].open = false;
                }
            }
            "rbegin" => {
                let (opening, id) = (nat(&row, "opening")?, nat(&row, "id")?);
                host.research_begun += 1;
                ensure(id >= host.research_begun, "research job that begins twice")?;
                confirm(id == host.research_begun, format!("a research job of launch {row_launch} has no row"))?;
                ensure(host.research_open.contains_key(&opening), "research job outside an opening")?;
                ensure(host.research_jobs.len() < AT_ONCE, "more research jobs at once than the reader holds")?;
                let (row, command) = (hash(&row, "row")?.to_owned(), field(&row, "command")?.clone());
                ensure(command == Value::Null || command.as_str().is_some_and(digest), "invalid command")?;
                host.research_jobs.insert(id, ResearchJob { opening, row, command });
            }
            "rfile" => {
                let (opening, id) = (nat(&row, "opening")?, nat(&row, "id")?);
                ensure(host.research_jobs.get(&id).is_some_and(|job| job.opening == opening), "research file outside a live job")?;
                nat(&row, "order")?;
                hash(&row, "state")?;
                nat(&row, "actions")?;
            }
            "rend" => {
                let (opening, id) = (nat(&row, "opening")?, nat(&row, "id")?);
                let job = host.research_jobs.remove(&id).filter(|job| job.opening == opening);
                let (job, session) = job.zip(host.research_open.get_mut(&opening))
                    .ok_or_else(|| bad("an end of research work that does not go on"))?;
                one_of(&FATES, &row, "fate")?;
                hash(&row, "state")?;
                hash(&row, "last")?;
                nat(&row, "order")?;
                nat(&row, "actions")?;
                researched(&row, &job, session, solves)?;
            }
            "rread" => {
                let (opening, id) = (nat(&row, "opening")?, nat(&row, "id")?);
                ensure(host.research_open.contains_key(&opening), "research read outside an opening")?;
                ensure(id <= host.research_begun, "research read of an unknown job")?;
                hash(&row, "row")?;
                hash(&row, "state")?;
                hash(&row, "last")?;
                ensure(nat(&row, "look")? <= 5, "invalid research read state")?;
                nat(&row, "order")?;
                nat(&row, "actions")?;
            }
            "rrefused" => {
                let opening = nat(&row, "opening")?;
                ensure(opening == 0 || host.research_open.contains_key(&opening), "research refusal outside an opening")?;
                hash(&row, "row")?;
                hash(&row, "command")?;
            }
            "overlay" => {
                let ([state, file], look) = ([hash(&row, "state")?, hash(&row, "last")?], nat(&row, "look")?);
                // 0 no file, 1 used, 2 set aside, 3 unreadable, 4 safe mode: only a used file has a digest.
                let used = file.bytes().any(|digit| digit != b'0');
                ensure(look <= 4 && used == (look == 1), "how the customisations were found")?;
                let found = *host.found.get_or_insert(look);
                if is_main && !host.customised {
                    // The driver looked at the file before this start, and the program twice: when it found the file and
                    // when it laid it. What comes later is the program's own word.
                    let fits = match end.get("overlay") {
                        None => {
                            sums.unsaid.insert(number);
                            true
                        }
                        Some(Value::Null) => matches!(look, 0 | 4),
                        Some(_) => hash(end, "overlay")? == file || look > 1,
                    };
                    // A file that was there to be used is not one that could not be used when it was laid.
                    let fits = fits && (look < 2 || found > 1);
                    sums.leave(fits, format!("launch {number} had another customisation file than the driver saw"));
                }
                // Before anything is laid the settings are zero. Safe mode lays nothing.
                host.customised |= look == 4 || state.bytes().any(|digit| digit != b'0');
                sums.customisations.push(object([
                    ("last", text(file)),
                    ("launch", int(row_launch)),
                    ("look", int(look)),
                    ("rows", int(nat(&row, "rows")?)),
                    ("state", text(state)),
                ]));
            }
            "stop" => {
                sums.leave(host.pending.is_none(), "the last commit has no confirmed result on screen");
                confirm(nat(&row, "lost")? == missed, format!("the program lost rows of launch {row_launch}"))?;
                confirm(host.works.is_empty() && host.open.is_empty(), format!("work without an end in launch {row_launch}"))?;
                confirm(
                    host.research_open.is_empty() && host.research_jobs.is_empty(),
                    format!("research session without an end in launch {row_launch}"),
                )?;
                // Nothing of its screen comes behind this row.
                (host.frames, host.delivered) = Default::default();
                host.stopped = true;
            }
            _ => {
                for &name in KINDS[one_of(&KINDS.map(|k| k.0), &row, "kind")?].2 {
                    match (name, kind) {
                        ("command" | "last" | "state", _) | ("row", "dispatch" | "counted" | "saved" | "help" | "view") => { hash(&row, name)?; }
                        ("work", _) => { one_of(&WORKS, &row, name)?; }
                        _ => { nat(&row, name)?; }
                    }
                }
                match kind {
                    "dispatch" => {
                        host.exiting = (string(&row, "row")? == sha256_hex(b"app.exit")).then_some(nat(&row, "id")?);
                        continue
                    }
                    "press" => {
                        ensure(host.presses.insert(nat(&row,"id")?), "a press number used twice")?;
                        continue
                    }
                    "pressed" => {
                        ensure(host.tickets.insert(nat(&row,"id")?), "a posted key number used twice")?;
                        confirm(host.presses.contains(&nat(&row, "press")?), "a posted key without its press")?;
                        continue
                    }
                    "state" => {
                        ensure(nat(&row,"end")? <= 1 && host.open.contains_key(&nat(&row,"opening")?), "drafts outside opening")?;
                        continue
                    }
                    "handed" | "done" | "frame" | "delivery" | "past" => (),
                    _ => continue,
                }
                let revision = matches!(kind, "handed" | "done");
                let key = if revision { [nat(&row,"id")?, 0, 0, 0] } else { stream::place(&row)? };
                if kind == "past" {
                    let (at,limit) = host.delivered.take(&key).flatten().ok_or_else(|| unprovable("past without unique delivery"))?;
                    let order = nat(&row,"order")?;
                    let state = solves[at].states.get(&order).filter(|_|order<=limit);
                    confirm(state.map(String::as_str)==Some(hash(&row,"state")?), "past differs from journal")?;
                    continue
                }
                if let Some(result) = &mut host.pending {
                    if result.shown(kind,&row,key)? { host.pending = None; }
                }
                if kind == "handed" {
                    host.revisions.insert(nat(&row,"id")?,nat(&row,"opening")?);
                }
                if kind == "frame" {
                    let owner = if host.open.len()==1 { host.open.values().next() }
                        else { host.revisions.get(&nat(&row,"order")?).and_then(|id| host.open.get(id)) };
                    let position = owner.map(|&at| (at,solves[at].actions));
                    let again = host.frames.take(&key);
                    host.frames.put(key, again.map_or((1, position), |(count, _)| (count + 1, None)));
                }
                let uncaused = || unprovable(format!("{kind} without its cause"));
                if kind == "delivery" {
                    let (count, position) = host.frames.take(&key).ok_or_else(uncaused)?;
                    host.delivered.put(key, position);
                    if count > 1 { host.frames.put(key, (count - 1, None)); }
                }
                if kind == "handed" {
                    *host.waiting.entry(key[0]).or_insert(0usize) += 1;
                } else if kind == "done" {
                    let count = host.waiting.get_mut(&key[0]).ok_or_else(uncaused)?;
                    *count -= 1;
                    if *count == 0 { host.waiting.remove(&key[0]); }
                }
            }
        }
    }
    // A program that broke off has not counted anything, and the driver writes that down as no rows and no counts.
    let silent = |of: &Value| -> Result<bool> {
        let works = required(of, "works")?;
        Ok(unseen && WORKS.iter().all(|name| works.get(name) == Some(&Value::Null)))
    };
    let nothing = (0, 0, String::new());
    let kept = required(end, "producers")?;
    for (name, (count, _, last)) in PRODUCERS.iter().zip([&driver, if silent(end)? { &nothing } else { &main.head }]) {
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
        let (count, rows) = (nat(kept, name)?, main.begun[i]);
        // A command that was lost with its rows has two of them at least, and the pause and the closing stand there too. More commands
        // than the program counted were never lost.
        let unseen = count.saturating_sub(rows);
        if missed > 0 && WORKS[i] == "dispatch" && rows <= count && unseen < missed / 2 {
            sums.lost.iter_mut().for_each(|lost| lost.push(Lost { launch: number, rows: missed, commands: unseen }));
            sums.begun[i] = sums.begun[i].map(|sum| sum + count);
            continue;
        }
        confirm(count == rows, format!("launch {number} began {count} of the kind {name}, and {rows} have rows"))?;
        sums.begun[i] = sums.begun[i].map(|sum| sum + count);
    }
    if let Some(count) = match kept.get("research") {
        Some(Value::Null) => None,
        Some(_) => Some(nat(kept, "research")?),
        None => Some(0),
    } {
        confirm(
            count == main.research_begun,
            format!("launch {number} began {count} of the kind research, and {} have rows", main.research_begun),
        )?;
    }
    let kept_copies = match end.get("copies") {
        Some(value) => value.as_array().ok_or_else(|| bad("invalid copies"))?,
        None => &[],
    };
    confirm(kept_copies.len() == copies.len(), format!("copy count mismatch in launch {number}"))?;
    let mut checked = BTreeSet::new();
    for entry in kept_copies {
        let cl = nat(entry, "launch")?;
        let copy = copies.get(&cl).filter(|_| checked.insert(cl))
            .ok_or_else(|| unprovable(format!("unknown copy {cl} in launch {number}")))?;
        let silent = silent(entry)?;
        let head = if silent { &nothing } else { &copy.head };
        let same = nat(entry, "rows")? == head.0 && string(entry, "last")? == head.2;
        confirm(same, format!("copy {cl} of launch {number} ended at another row"))?;
        if silent || absent(&outcomes, cl, copy) { continue }
        let cw = required(entry, "works")?;
        let research = cw.get("research").map_or(Ok(0), |_| nat(cw, "research").map_err(|_| unprovable("no copy research count")))?;
        confirm(research == copy.research_begun, "practice research count mismatch")?;
        for (i, name) in WORKS.iter().enumerate() {
            let count = nat(cw, name).map_err(|_| unprovable(format!("copy {cl} of launch {number} has no {name} count")))?;
            confirm(count == copy.begun[i], format!("copy {cl} began {count} of {name}, and {} have rows", copy.begun[i]))?;
        }
    }
    Ok(())
}

/// Reads the stream of a run. `ends` was kept apart from it, and `folders` are the closed solves that it lists, in its
/// order. Writes nothing. A source beside the stream confirms every number of the answer but those under `said`, the
/// program's own word. A number that no source has is null. `unprovable` names what is not confirmed.
pub fn evidence(stream: &Path, ends: &Path, folders: &[PathBuf]) -> Result<Value> {
    let (mut rows, mut shown) = (Rows::open(stream)?, BTreeSet::new());
    while let Some(row) = rows.next()? {
        if string(&row, "kind")? == "past" { shown.insert(nat(&row, "order")?); }
    }
    let read = read(stream, ends, folders, shown, &BTreeSet::new(), None, false)?;
    read.open.map_or(Ok(read.said), Err)
}

/// [`evidence`], and what launches lost behind their completed `app.exit`, where the journal proves that only the pause of
/// the running time came there. Every other loss refuses the stream, as it always does. What is only open comes beside the rest.
/// `shown` holds the earlier states that the rows `past` name, and `unseen` the launches that the record names as those whose end nobody saw.
pub(crate) fn for_unit(stream: &Path, ends: &Path, folders: &[PathBuf], shown: BTreeSet<u64>, unseen: &BTreeSet<u64>, expert: bool) -> Result<Told> {
    read(stream, ends, folders, shown, unseen, expert.then(Vec::new), true)
}

/// What the reader found. `open` is the first thing that nobody confirms and that takes nothing from the other rows.
pub(crate) struct Told {
    pub said: Value,
    pub lost: Vec<Lost>,
    pub open: Option<Failure>,
}

fn read(stream: &Path, ends: &Path, folders: &[PathBuf], shown: BTreeSet<u64>, unseen: &BTreeSet<u64>, lost: Option<Vec<Lost>>, judge: bool) -> Result<Told> {
    let wanted = std::sync::Arc::new(shown);
    let ends = document(ends, ENDS_BYTES)?;
    ensure(ends.get("format") == Some(&text(ENDS)), "ends of an unknown format")?;
    let mut rows = Rows::open(stream)?;
    confirm(required(&ends, "header")? == &rows.header, "the stream is that of another run")?;
    let (seals, launches) = (list(&ends, "solves")?, list(&ends, "launches")?);
    let (count, given) = (seals.len(), folders.len());
    ensure(count <= SOLVES, "more solves than the reader opens")?;
    confirm(count == given, format!("the run had {count} solves, and {given} were handed in"))?;
    let mut solves: Vec<Solve> = Vec::new();
    let mut journals = BTreeSet::new();
    for (i, (folder, seal)) in folders.iter().zip(seals).enumerate() {
        confirm(journals.insert(hash(seal, "journal")?), "the same solve journal was handed in twice")?;
        solves.push(Solve::open(folder, seal, i + 1,wanted.clone())?);
    }
    let mut sums = Sums {
        judge,
        open: None,
        lost,
        begun: [Some(0); WORKS.len()],
        fates: Default::default(),
        customisations: Vec::new(),
        unsaid: BTreeSet::new(),
    };
    for (i, end) in launches.iter().enumerate() {
        let number = i as u64 + 1;
        launch(&mut rows, end, number, unseen.contains(&number), &mut solves, &mut sums)?;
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
    let unsaid = sums.unsaid.iter().map(|launch| format!("customisations.{launch}"));
    let lost = sums.lost.unwrap_or_default();
    let gone = lost.iter().map(|lost| format!("rows.{}", lost.launch));
    let unprovable = NEVER.iter().map(|name| name.to_string()).chain(unknown).chain(unsaid).chain(gone);
    let said = object([
        ("launches", int(launches.len() as u64)),
        ("solves", Value::Array(read)),
        ("works", works),
        ("unprovable", Value::Array(unprovable.map(|name| text(&name)).collect())),
        ("customisations", Value::Array(sums.customisations)),
    ]);
    Ok(Told { said, lost, open: sums.open })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Never: an action that a command did on its way is taken for no command's, or one of the solver's own for another's.
    #[test]
    fn an_action_on_the_way_of_a_command_is_that_commands() {
        let of = |row: &str, id: &str| command(&json::parse(format!(r#"{{"command":"{id}","row":"{row}"}}"#).as_bytes()).unwrap()).unwrap();
        let whole = |id: &str| text(&sha256_hex(id.as_bytes()));
        for (row, id, own) in [
            ("session.rollback", "c7#2/3", "c7"), ("file.box.set", "c7#box", "c7"), ("file.box.set", "c7#box-12", "c7"),
            ("file.box.set", "c7", "c7"), ("file.box.set", "c7#box-", "c7#box-"), ("file.box.set", "c7#1/1", "c7#1/1"),
            ("operation.execute", "c7#box", "c7#box"),
        ] {
            assert_eq!(of(row, id), whole(own), "{row} {id}");
        }
    }

    /// The result of the action 3 waits for its picture, the frame 1 of the revision 7.
    #[test]
    fn a_result_stood_on_the_screen_by_every_condition() {
        const WHOLE: [(&str, &str, u64); 4] = [
            ("handed", r#"{"id":7,"opening":1,"order":3}"#, 0), ("done", r#"{"id":7,"state":"after"}"#, 0),
            ("frame", r#"{"actions":1,"order":7}"#, 1), ("delivery", "{}", 1),
        ];
        let shown = |rows: &[(&str, &str, u64)]| {
            let mut pending = Pending { opening: 1, order: 3, state: "after".into(), revision: None, adopted: false, frames: Window::default() };
            let mut last = false;
            for (kind, row, frame) in rows {
                last = pending.shown(kind, &c600_kernel::json::parse(row.as_bytes()).unwrap(), [1, 1, 1, *frame]).map_err(|f| f.exit)?;
            }
            Ok(last)
        };
        assert_eq!(shown(&WHOLE), Ok(true));
        let with = |at: usize, row: (&'static str, &'static str, u64)| { let mut rows = WHOLE.to_vec(); rows[at] = row; rows };
        let then = |at: usize, row: (&'static str, &'static str, u64)| { let mut rows = WHOLE.to_vec(); rows.insert(at, row); rows };
        for (what, rows, answer) in [
            ("another opening was handed over", with(0, ("handed", r#"{"id":7,"opening":2,"order":3}"#, 0)), Ok(false)),
            ("another action was handed over", with(0, ("handed", r#"{"id":7,"opening":1,"order":2}"#, 0)), Ok(false)),
            ("nothing was handed over", WHOLE[1..].to_vec(), Ok(false)),
            ("another revision was finished", with(1, ("done", r#"{"id":6,"state":"after"}"#, 0)), Ok(false)),
            ("it was finished with another state", with(1, ("done", r#"{"id":7,"state":"other"}"#, 0)), Err(2)),
            ("it was not finished", [&WHOLE[..1], &WHOLE[2..]].concat(), Ok(false)),
            ("it was handed over again and not finished since", then(2, ("handed", r#"{"id":8,"opening":1,"order":3}"#, 0)), Ok(false)),
            ("it was handed over again under its own number", then(2, ("handed", r#"{"id":7,"opening":1,"order":3}"#, 0)), Ok(false)),
            ("another action was handed over behind it", then(2, ("handed", r#"{"id":8,"opening":1,"order":4}"#, 0)), Ok(true)),
            ("the picture is of another revision", with(2, ("frame", r#"{"actions":1,"order":6}"#, 1)), Ok(false)),
            ("the picture has no live view", with(2, ("frame", r#"{"actions":2,"order":7}"#, 1)), Ok(false)),
            ("the picture was not drawn", [&WHOLE[..2], &WHOLE[3..]].concat(), Ok(false)),
            ("another picture came to the screen", with(3, ("delivery", "{}", 2)), Ok(false)),
            ("the picture did not come to the screen", WHOLE[..3].to_vec(), Ok(false)),
        ] {
            assert_eq!(shown(&rows), answer, "{what}");
        }
    }
}
