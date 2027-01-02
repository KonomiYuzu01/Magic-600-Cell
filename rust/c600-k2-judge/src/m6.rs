//! M6 and M10, the two short tasks that end in files: a tool of the solver's own, tried in a practice copy, and a log that is looked
//! into before it is taken over. Beside the rows and the journal they read the closed world, whose files the driver sealed.
use super::*;
use crate::m1::{history, is, launch, n, one, opening, s, Check, Outcome::{self, *}, Picture, Proof};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

type Lines = [Outcome; 6];
/// The rows, the choices and the pictures of one launch.
type Alone = (Vec<Value>, Vec<Value>, Vec<Picture>);
pub(crate) type Judge = fn(&Value, &[Value], &[Value], &[Picture], Result<&Value>, &Kept) -> (Outcome, Lines);
const LOG: &str = ".c600log";
const SCRIPT: &str = ".6cs";
const IMPORT: &str = "file.log.import";
const CHECK: &str = "file.log.check";
/// A practice copy writes its rows as launch `(parent << COPY) | k`.
const COPY: u32 = 32;

/// What the record of a unit holds beside the report of its solve, the rows, the choices and the pictures.
#[derive(Clone, Default)]
pub struct Kept {
    /// The folder of the solve in the world, and how many actions it had before the unit.
    pub solve: String,
    pub prepared: u64,
    /// The frames of the solve's journal.
    pub journal: Vec<Value>,
    /// The files of the closed world that a line reads, by name, and those of the start where its folder is at hand.
    pub files: BTreeMap<String, Vec<u8>>,
    pub start: BTreeMap<String, Vec<u8>>,
    /// The digests of the documents that the start facts name.
    pub documents: BTreeSet<String>,
    /// The rows of the driver's log.
    pub log: Vec<Value>,
    pub copies: Vec<Practice>,
}

/// A practice copy, by its own closed journal.
#[derive(Clone)]
pub struct Practice {
    pub folder: String,
    pub genesis: String,
    pub profile: String,
    pub report: Value,
}

fn get<'a>(r: &'a Value, key: &str) -> Check<&'a Value> { r.get(key).ok_or(Unprovable) }
fn list<'a>(r: &'a Value, key: &str) -> Check<&'a [Value]> { get(r, key)?.as_array().ok_or(Unprovable) }
fn verdict(ok: bool) -> Outcome { if ok { Passed } else { Failed } }
fn said(found: Check<Outcome>) -> Outcome { found.unwrap_or_else(|open| open) }
fn row_of(name: &str) -> Value { text(&sha256_hex(name.as_bytes())) }

/// The numbered steps after the `prepared` ones.
fn steps(report: &Value, prepared: u64) -> Check<impl Iterator<Item = &Value>> {
    Ok(list(report, "entries")?.iter().filter(move |e| n(e, "number").is_ok_and(|v| v > prepared)))
}

fn moved(e: &Value) -> bool { e.get("before") != e.get("after") }

/// The last `end` row of the command that `route` sent: that of its job, where one went on for it.
fn end<'a>(rows: &'a [Value], route: &Value) -> Check<&'a Value> {
    let mine = |kind: &'static str, work: &'static str| rows.iter()
        .filter(move |r| is(r, kind) && s(r, "work") == Ok(work) && r.get("launch") == route.get("launch"));
    let sent = one(mine("end", "dispatch").filter(|r| r.get("id") == route.get("id")))?;
    if s(sent, "fate")? != "running" { return Ok(sent) }
    let begun = one(mine("begin", "dispatch").filter(|r| r.get("id") == route.get("id")))?;
    let job = one(mine("begin", "job").filter(|r| r.get("command") == begun.get("command")))?;
    one(mine("end", "job").filter(|r| r.get("id") == job.get("id")))
}

/// Every command of the row `name`, with its end.
fn sent<'a>(rows: &'a [Value], name: &str) -> Check<Vec<(&'a Value, &'a Value)>> {
    let row = row_of(name);
    rows.iter().filter(|r| is(r, "dispatch") && r.get("row") == Some(&row)).map(|r| Ok((r, end(rows, r)?))).collect()
}

fn completed<'a>(rows: &'a [Value], name: &str) -> Check<Vec<(&'a Value, &'a Value)>> {
    Ok(sent(rows, name)?.into_iter().filter(|(_, end)| s(end, "fate") == Ok("completed")).collect())
}

/// Whether the work that `end` ended wrote an action.
fn acted(rows: &[Value], end: &Value) -> bool {
    rows.iter().any(|r| is(r, "action") && ["launch", "work", "id"].iter().all(|k| r.get(k) == end.get(k)))
}

/// What a whole unit has to hold: a refusal changed nothing, nothing went back behind what was prepared, and every launch and every
/// piece of work has a known end.
fn general(rows: &[Value], report: &Value, prepared: u64) -> Outcome {
    let behind = |v: Option<&Value>| v.and_then(Value::as_i64).is_some_and(|v| v >= 1 && v as u64 <= prepared);
    let went = |e: &Value| behind(e.get("target")) || behind(e.get("partial").and_then(|p| p.get("entry")));
    let Ok(mut own) = steps(report, prepared) else { return Unprovable };
    let astray = || report.get("entries").and_then(Value::as_array).is_some_and(|all| !unit::astray(all.iter(), prepared).is_empty());
    if own.any(went) || astray() || rows.iter().any(|r| is(r, "refused") && n(r, "actions").is_ok_and(|v| v != 0)) { return Failed }
    let open = |r: &Value| is(r, "exit") && n(r, "code") != Ok(0) || is(r, "stop") && n(r, "lost") != Ok(0) || m1::unended(r);
    if rows.iter().any(open) { Unprovable } else { Passed }
}

/// Who pressed each step after the `prepared` ones and which preview stood before it, opening by opening.
fn proven(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture], prepared: u64) -> (Proof, Outcome) {
    let mut proof = Proof { prepared, ..Proof::default() };
    let mut check = || -> Check<Outcome> {
        for e in steps(report, prepared)? {
            let epoch = n(e, "epoch")?;
            if proof.epoch == epoch { continue }
            (proof.epoch, proof.prepared) = (epoch, n(e, "number")? - 1);
            let opened = one(rows.iter().filter(|r| is(r, "opening") && n(r, "epoch") == Ok(epoch)))?;
            let id = n(opened, "launch")?;
            proof.launches.insert(epoch, id);
            let state = get(e, "before")?;
            match opening(report, &launch(rows, id), &launch(driver, id), pictures, Ok(state), true, &mut [], Some(&mut proof)) {
                Passed => (),
                other => return Err(other),
            }
        }
        Ok(Passed)
    };
    let found = said(check());
    (proof, found)
}

/// Whether the solver pressed this step.
fn pressed(proof: &Proof, e: &Value) -> Check<bool> {
    match proof.checks.get(&n(e, "number")?) {
        Some(Passed) => Ok(true),
        Some(Failed) => Ok(false),
        _ => Err(Unprovable),
    }
}

/// The command that sent the piece of work which `row` names, its own dispatch or that of the job.
fn route<'a>(rows: &'a [Value], row: &Value) -> Check<&'a Value> {
    let own = |kind: &'static str| rows.iter().filter(move |r| is(r, kind) && r.get("launch") == row.get("launch"));
    let begun = |work: &'static str| own("begin").filter(move |r| s(r, "work") == Ok(work));
    let work = if s(row, "work")? == "job" { "job" } else { "dispatch" };
    let command = get(one(begun(work).filter(|r| r.get("id") == row.get("id")))?, "command")?;
    let sent = one(begun("dispatch").filter(|r| r.get("command") == Some(command)))?;
    one(own("dispatch").filter(|r| r.get("id") == sent.get("id")))
}

/// The row of a step of the solve that `opened` opened. Another solve that was open in the same launch has an order of its own.
fn action<'a>(rows: &'a [Value], opened: &Value, number: &Value) -> Check<&'a Value> {
    let own = |kind: &'static str| rows.iter().filter(move |r| is(r, kind) && r.get("launch") == opened.get("launch"));
    let begun = |a: &Value| own("begin").find(|b| ["work", "id"].iter().all(|k| b.get(k) == a.get(k)));
    one(own("action").filter(|a| a.get("order") == Some(number) && begun(a).is_some_and(|b| b.get("opening") == opened.get("opening"))))
}

/// Whether the solver asked for a step that stands in a history. The window alone stores its own layout, and names no press for it.
fn called(rows: &[Value], driver: &[Value], proof: &Proof, action: &Value, e: &Value) -> Check<bool> {
    if s(e, "history")? == "none" || m1::stored(e) { return Ok(true) }
    if proof.checks.contains_key(&n(e, "number")?) { return pressed(proof, e) }
    m1::by_solver(route(rows, action)?, rows, driver)
}

/// Whether the solver asked for every step that came after the time `from`.
fn all_called(rows: &[Value], driver: &[Value], report: &Value, proof: &Proof, prepared: u64, from: u64) -> Check<Outcome> {
    for e in steps(report, prepared)? {
        let opened = one(rows.iter().filter(|r| is(r, "opening") && r.get("epoch") == e.get("epoch")))?;
        let action = action(rows, opened, get(e, "number")?)?;
        if n(action, "at")? >= from && !called(rows, driver, proof, action, e)? { return Ok(Failed) }
    }
    Ok(Passed)
}

fn total(lines: Lines, general: &[Outcome]) -> (Outcome, Lines) {
    let worst = [Contradiction, Failed, Unprovable].into_iter().find(|o| lines.contains(o) || general.contains(o));
    (worst.unwrap_or(Passed), lines)
}

fn score(lines: &[Outcome]) -> (usize, usize) {
    let count = |of: Outcome| lines.iter().filter(|&&o| o == of).count();
    (count(Passed), count(Unprovable))
}

// ----- logs -----

/// Follows the moves of a log on this judge's own arrays, and takes none of the digests that the log says of itself.
struct Reader {
    kernel: Kernel,
    full: Full,
}

struct Log {
    reached: String,
    saved: String,
    word: Vec<i32>,
    /// How many logs had been taken over before this one was written.
    imports: usize,
}

impl Reader {
    fn new() -> Check<Self> {
        let assets = model::root().map_err(|_| Unprovable)?.join("assets");
        let kernel = Kernel::load(&assets).map_err(|_| Unprovable)?;
        let full = Full::load(&assets, &kernel).map_err(|_| Unprovable)?;
        Ok(Self { kernel, full })
    }

    fn read(&self, bytes: &[u8]) -> Check<Log> {
        let file = json::parse(bytes).map_err(|_| Unprovable)?;
        let log = get(get(&file, "payload")?, "log")?;
        if s(&file, "format")? != "c600-log-draft" || !is(get(log, "start")?, "solved") { return Err(Unprovable) }
        let (moves, saved) = (list(get(log, "history")?, "moves")?, get(log, "saved")?);
        let (mut line, mut at) = (Vec::new(), get(saved, "moves")?);
        while *at != Value::Null {
            let step = one(moves.iter().filter(|m| m.get("id") == Some(at) && m.get("parent").is_some()))?;
            if line.len() == moves.len() { return Err(Unprovable) }
            line.push(step);
            at = get(step, "parent")?;
        }
        let (mut labels, mut word) = (self.kernel.solved().labels().to_vec(), Vec::new());
        for step in line.into_iter().rev().filter(|m| !is(m, "workspace")) {
            if !is(step, "commit") { return Err(Unprovable) }
            let own = letters(&self.kernel, step).map_err(|_| Unprovable)?;
            self.full.apply(&mut labels, &own, &[], false).map_err(|_| Unprovable)?;
            word.extend(own);
        }
        Ok(Log {
            reached: labels_hash(&labels),
            saved: s(get(saved, "state")?, "sha256")?.to_owned(),
            word,
            imports: moves.iter().filter(|m| s(m, "name") == Ok(IMPORT)).count(),
        })
    }
}

/// The two logs of the start. The digest of the state is all that is altered in the damaged one: with the state that its moves reach
/// it is the valid one, byte for byte.
struct Pair {
    damaged: String,
    valid: String,
    log: Log,
}

fn pair(kept: &Kept, reader: &Reader) -> Check<Pair> {
    let mut given = BTreeMap::new();
    for bytes in kept.files.values().chain(kept.start.values()) {
        let sha = sha256_hex(bytes);
        if kept.documents.contains(&sha) { given.insert(sha, bytes); }
    }
    for (damaged, bytes) in &given {
        let log = reader.read(bytes)?;
        if log.reached == log.saved { continue }
        let mended = String::from_utf8_lossy(bytes).replacen(&log.saved, &log.reached, 1);
        let valid = sha256_hex(mended.as_bytes());
        if given.contains_key(&valid) {
            return Ok(Pair { damaged: damaged.clone(), valid, log: reader.read(mended.as_bytes())? });
        }
    }
    Err(Unprovable)
}

// ----- M10 -----

struct Takeover<'a> {
    report: &'a Value,
    rows: &'a [Value],
    driver: &'a [Value],
    initial: &'a Value,
    kept: &'a Kept,
    proof: &'a Proof,
    reader: &'a Reader,
    pair: Check<&'a Pair>,
}

pub fn m10(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture], start: Result<&Value>, kept: &Kept) -> (Outcome, Lines) {
    let initial = match start {
        Ok(initial) if n(report, "exit") == Ok(0) => initial,
        Err(f) if f.exit == 2 => return (Contradiction, [Unprovable; 6]),
        _ => return (Unprovable, [Unprovable; 6]),
    };
    let Ok(reader) = Reader::new() else { return (Unprovable, [Unprovable; 6]) };
    let report = &unpreviewed(report);
    let (proof, inputs) = proven(report, rows, driver, pictures, kept.prepared);
    let pair = pair(kept, &reader);
    let unit = Takeover { report, rows, driver, initial, kept, proof: &proof, reader: &reader, pair: pair.as_ref().map_err(|&open| open) };
    let mut lines = [said(unit.exported()), said(unit.damaged()), Failed, said(unit.as_before()), Failed, said(unit.cancelled())];
    let imports = steps(report, kept.prepared).into_iter().flatten().filter(|e| s(e, "row") == Ok(IMPORT) && is(e, "import"));
    for (earlier, import) in imports.enumerate() {
        let trial = [said(unit.taken_over(import, earlier)), said(unit.there_and_back(import))];
        if score(&trial) > score(&[lines[2], lines[4]]) { [lines[2], lines[4]] = trial }
    }
    let called = said(all_called(rows, driver, report, &proof, kept.prepared, 0));
    total(lines, &[general(rows, report, kept.prepared), inputs, called])
}

/// `opening` wants a preview of its own before every word, and an import has none: the window asks before it, and the request says so.
fn unpreviewed(report: &Value) -> Value {
    let mut report = report.clone();
    let Value::Object(fields) = &mut report else { return report };
    let Some(Value::Array(entries)) = fields.get_mut("entries") else { return report };
    for e in entries {
        if s(e, "row") != Ok(IMPORT) || !is(e, "word") { continue }
        if let Value::Object(fields) = e { fields.insert("kind".into(), text("import")); }
    }
    report
}

impl Takeover<'_> {
    fn exported(&self) -> Check<Outcome> {
        if completed(self.rows, "file.log.export")?.is_empty() { return Ok(Failed) }
        let made = self.kept.files.iter().filter(|(name, bytes)| name.ends_with(LOG) && !name.contains("/saves/")
            && !self.kept.documents.contains(&sha256_hex(bytes)));
        let read: Vec<_> = made.map(|(_, bytes)| self.reader.read(bytes)).collect();
        if read.iter().flatten().any(|log| Some(log.reached.as_str()) == self.initial.as_str()) { return Ok(Passed) }
        if read.is_empty() || read.iter().any(|log| log.is_err()) { Err(Unprovable) } else { Ok(Failed) }
    }

    /// `checked` says which file a check read and what it answered, and a program from before that row does not: the check's job as `id`, the
    /// digest of the bytes as `last`, and 1 or 0 as `actions` for a check that passed or did not.
    fn damaged(&self) -> Check<Outcome> {
        let checks = completed(self.rows, CHECK)?;
        let imported = steps(self.report, self.kept.prepared)?.any(|e| is(e, "import"));
        if checks.len() <= usize::from(imported) || checks.iter().any(|(_, end)| acted(self.rows, end)) { return Ok(Failed) }
        let answers: Vec<_> = self.rows.iter().filter(|r| is(r, "checked")
            && checks.iter().any(|(_, end)| end.get("launch") == r.get("launch") && end.get("id") == r.get("id"))).collect();
        let damaged = &self.pair?.damaged;
        let mut own = answers.iter().filter(|r| s(r, "last") == Ok(damaged)).peekable();
        if own.peek().is_some() { return Ok(verdict(own.all(|r| n(r, "actions") == Ok(0)))) }
        if answers.len() == checks.len() { Ok(Failed) } else { Err(Unprovable) }
    }

    /// `earlier` is how many logs were taken over before this one.
    fn taken_over(&self, import: &Value, earlier: usize) -> Check<Outcome> {
        let pair = self.pair?;
        let frame = usize::try_from(n(import, "frame")? - 1).map_err(|_| Unprovable)?;
        let tx = get(self.kept.journal.get(frame).ok_or(Unprovable)?, "transaction")?;
        let mut asked = None;
        for (name, bytes) in self.kept.files.iter().filter(|(name, _)| name.ends_with(LOG)) {
            let sha = sha256_hex(bytes);
            if self.requested(tx, name, &sha)? { asked = Some(sha) }
        }
        if asked.ok_or(Unprovable)? != pair.valid { return Ok(Failed) }
        let opened = one(self.rows.iter().filter(|r| is(r, "opening") && r.get("epoch") == import.get("epoch")))?;
        let action = action(self.rows, opened, get(import, "number")?)?;
        let checked = completed(self.rows, CHECK)?.into_iter()
            .any(|(_, end)| end.get("launch") == action.get("launch") && n(end, "seq").ok() < n(action, "seq").ok());
        if !checked { return Err(Unprovable) }
        let whole = self.word(import, pair)? && s(import, "after")? == pair.log.saved && self.checkpoint(import, earlier)?;
        Ok(verdict(whole && pressed(self.proof, import)?))
    }

    fn launch_of(&self, e: &Value) -> Check<u64> { self.proof.launches.get(&n(e, "epoch")?).copied().ok_or(Unprovable) }

    /// Whether `tx` is the confirmed request to take over just these bytes. The journal keeps the digest of each request and all of its
    /// parts but the number of its token, and a launch has no more tokens than commands (`Shell::mint`). The program takes this
    /// request only after a check of the same bytes that passed (`import_plan`).
    fn requested(&self, tx: &Value, file: &str, sha256: &str) -> Check<bool> {
        let revision = get(tx, "revision")?;
        let commands: i64 = s(tx, "command")?.rsplit('/').next().and_then(|k| k.parse().ok()).filter(|k| *k <= 100_000).ok_or(Unprovable)?;
        let identity = get(self.kept.journal.first().ok_or(Unprovable)?, "identity")?;
        let checked = object([("file", text(file)), ("sha256", text(sha256))]);
        let args = object([("checked", checked), ("confirm", Value::Bool(true))]);
        let state = n(revision, "state")?.checked_sub(1).ok_or(Unprovable)?;
        let mut same = BTreeMap::new();
        for (key, from) in [("session", revision), ("epoch", revision), ("command", tx), ("row", tx)] {
            same.insert(key.to_owned(), get(from, key)?.clone());
        }
        let mut token = same.clone();
        token.extend([
            ("args", text(&sha256_hex(args.canonical().as_bytes()))),
            ("identity", text(&sha256_hex(identity.canonical().as_bytes()))),
            ("preview", Value::Null),
            ("revision", object([("state", int(state)), ("protection", get(revision, "protection")?.clone())])),
            ("hint", Value::Null),
        ].map(|(k, v)| (k.to_owned(), v)));
        same.extend([("args".to_owned(), args), ("caller".to_owned(), get(tx, "caller")?.clone())]);
        let request = s(tx, "request")?;
        Ok((1..=commands).any(|nonce| {
            token.insert("nonce".into(), Value::Int(nonce));
            same.insert("token".into(), Value::Object(token.clone()));
            sha256_hex(Value::Object(same.clone()).canonical().as_bytes()) == request
        }))
    }

    /// One entry that goes back to the start and then plays the log's own word.
    fn word(&self, import: &Value, pair: &Pair) -> Check<bool> {
        let word: Vec<i64> = list(import, "steps")?.iter().map(|m| m.as_i64().ok_or(Unprovable)).collect::<Check<_>>()?;
        let own: Vec<i64> = pair.log.word.iter().map(|&m| i64::from(m)).collect();
        Ok(word.ends_with(&own))
    }

    /// The program writes the backup from the live solve. One that reaches the state before the import and holds no further import was
    /// written before it.
    fn checkpoint(&self, import: &Value, earlier: usize) -> Check<bool> {
        let folder = format!("{}/saves/", self.kept.solve);
        let written = self.kept.files.iter().filter(|(name, _)| name.starts_with(&folder) && name.contains(".checkpoint-"));
        let read: Vec<_> = written.map(|(_, bytes)| self.reader.read(bytes)).collect();
        let before = s(import, "before")?;
        if read.iter().flatten().any(|log| log.reached == before && log.saved == before && log.imports == earlier) { return Ok(true) }
        if read.iter().any(|log| log.is_err()) { Err(Unprovable) } else { Ok(false) }
    }

    fn there_and_back(&self, import: &Value) -> Check<Outcome> {
        let taken = self.launch_of(import);
        let after: Vec<_> = steps(self.report, n(import, "number")?)?.filter(|e| moved(e)).collect();
        let mut open = false;
        for pair in after.windows(2) {
            if !history(&[import, pair[0], pair[1]], self.initial)? { continue }
            let again = self.launch_of(pair[0]);
            match (taken, again, pressed(self.proof, pair[0]), pressed(self.proof, pair[1])) {
                (Ok(taken), Ok(again), Ok(undo), Ok(redo)) => if taken < again && undo && redo { return Ok(Passed) },
                _ => open = true,
            }
        }
        if open { Err(Unprovable) } else { Ok(Failed) }
    }

    fn as_before(&self) -> Check<Outcome> {
        let name = format!("{}/workspace.json", self.kept.solve);
        let preferences = |files: &BTreeMap<String, Vec<u8>>| -> Check<Value> {
            let file = json::parse(files.get(&name).ok_or(Unprovable)?).map_err(|_| Unprovable)?;
            Ok(get(get(&file, "inventory")?, "preferences")?.clone())
        };
        let texts = self.texts()?;
        Ok(verdict(preferences(&self.kept.start)? == preferences(&self.kept.files)? && texts))
    }

    /// The program says at each end of an opening which scripts it holds unsaved, by one digest of them all. The solver can have added one
    /// of their own, so where that is not the digest of the start's, each of the start's has to stand in the solve that was kept at last.
    fn texts(&self) -> Check<bool> {
        let name = format!("{}/saves/session{LOG}", self.kept.solve);
        let unsaved = |files: &BTreeMap<String, Vec<u8>>| -> Check<BTreeSet<String>> {
            let open = documents(files.get(&name).ok_or(Unprovable)?)?;
            let dirty = open.iter().filter(|d| is(d, "script") && d.get("dirty") == Some(&Value::Bool(true)));
            dirty.map(|d| Ok(sha256_hex(s(get(d, "contents")?, "text")?.as_bytes()))).collect()
        };
        let given = unsaved(&self.kept.start)?;
        if given.is_empty() { return Err(Unprovable) }
        let stamp = text(&sha256_hex(given.iter().map(String::as_str).collect::<String>().as_bytes()));
        let genesis = text(&sha256_hex(self.kept.journal.first().ok_or(Unprovable)?.canonical().as_bytes()));
        let (mut openings, mut same) = (0, true);
        for opened in self.rows.iter().filter(|r| is(r, "opening") && r.get("genesis") == Some(&genesis)) {
            openings += 1;
            for end in [0, 1] {
                let told = one(self.rows.iter().filter(|r| is(r, "state") && n(r, "end") == Ok(end)
                    && ["launch", "opening"].iter().all(|k| r.get(k) == opened.get(k))))?;
                same &= told.get("state") == Some(&stamp);
            }
        }
        if openings == 0 { return Err(Unprovable) }
        Ok(same || given.is_subset(&unsaved(&self.kept.files)?))
    }

    /// The window asks before it imports, and a question that was cancelled there sends nothing. The state, the locks and both histories
    /// change only by a step in the journal, so whatever it had changed would stand there as a step that the solver did not ask for.
    fn cancelled(&self) -> Check<Outcome> {
        for (route, end) in sent(self.rows, IMPORT)? {
            let fate = s(end, "fate")?;
            if fate == "committed" { continue }
            if acted(self.rows, end) { return Ok(Failed) }
            if fate != "refused" { continue }
            let refusal = one(self.rows.iter().filter(|r| is(r, "refused")
                && ["launch", "id"].iter().all(|k| r.get(k) == route.get(k)) && s(r, "work") == Ok("dispatch")))?;
            if n(refusal, "actions")? != 0 { return Ok(Failed) }
        }
        let Some(first) = completed(self.rows, CHECK)?.iter().filter_map(|(_, end)| n(end, "at").ok()).min() else { return Ok(Passed) };
        all_called(self.rows, self.driver, self.report, self.proof, self.kept.prepared, first)
    }
}

/// The documents that a kept solve holds open.
fn documents(bytes: &[u8]) -> Check<Vec<Value>> {
    let file = json::parse(bytes).map_err(|_| Unprovable)?;
    Ok(list(get(get(&file, "payload")?, "log")?, "documents")?.to_vec())
}

// ----- M6 -----

struct Workshop<'a> {
    rows: &'a [Value],
    driver: &'a [Value],
    pictures: &'a [Picture],
    kept: &'a Kept,
    sources: BTreeMap<String, String>,
}

/// A word that an entry of a script handed out: its preview, the block of the program that made it, and the command that ran the entry.
struct Run<'a> {
    preview: &'a Value,
    block: Check<Value>,
    route: Check<(&'a Value, &'a Value)>,
}

pub fn m6(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture], start: Result<&Value>, kept: &Kept) -> (Outcome, Lines) {
    let initial = match start {
        Ok(initial) => initial,
        Err(f) if f.exit == 2 => return (Contradiction, [Unprovable; 6]),
        _ => return (Unprovable, [Unprovable; 6]),
    };
    let shop = Workshop { rows, driver, pictures, kept, sources: sources(kept) };
    let tried: Vec<_> = kept.copies.iter().map(|copy| shop.tried(copy)).collect();
    // What no copy may hold counts for every one, also for one that was given up. What is only open there is of no account.
    let mut common = vec![general(rows, report, kept.prepared)];
    common.extend(tried.iter().map(|(_, whole)| *whole).filter(|whole| matches!(whole, Failed | Contradiction)));
    let best = tried.into_iter().max_by_key(|(trial, whole)| (score(trial), *whole == Passed));
    let ([a, b, c, d, e], whole) = best.unwrap_or_else(|| (shop.without_copy(), Passed));
    common.push(whole);
    total([a, b, c, d, e, said(unchanged(report, initial, kept.prepared))], &common)
}

/// The panes of the original may move, since the solver opens the editor there. That writes the window's layout and
/// nothing of the solve. What they type there starts the program's own clock, which moves nothing either.
fn unchanged(report: &Value, initial: &Value, prepared: u64) -> Check<Outcome> {
    if n(report, "exit")? != 0 { return Err(Unprovable) }
    let last = list(report, "entries")?.last().ok_or(Unprovable)?;
    let panes = steps(report, prepared)?.all(|e| s(e, "history") == Ok("layout") || s(e, "row").is_ok_and(|row| crate::m9::OWN.contains(&row)) && !moved(e));
    Ok(verdict(panes && last.get("after") == Some(initial)))
}

/// Every script that the closed world holds, by its digest: the saved ones, and those that a kept solve has open.
fn sources(kept: &Kept) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut add = |source: &str| { found.insert(sha256_hex(source.as_bytes()), source.to_owned()); };
    for (name, bytes) in &kept.files {
        if name.ends_with(SCRIPT) { add(&String::from_utf8_lossy(bytes)) }
        if !name.contains("/saves/") || !name.ends_with(LOG) { continue }
        for d in documents(bytes).unwrap_or_default().iter().filter(|d| is(d, "script")) {
            if let Some(source) = d.get("contents").and_then(|c| c.get("text")).and_then(Value::as_str) { add(source) }
        }
    }
    found
}

/// The words of a script without its comments.
fn words(source: &str) -> impl Iterator<Item = &str> {
    let code = source.lines().map(|line| line.split("//").next().unwrap_or(""));
    code.flat_map(|line| line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))).filter(|word| !word.is_empty())
}

fn module(source: &str) -> Check<&str> { words(source).skip_while(|word| *word != "module").nth(1).ok_or(Unprovable) }

fn squeezed(source: &str) -> String { source.split_whitespace().collect() }

impl<'a> Workshop<'a> {
    fn without_copy(&self) -> [Outcome; 5] {
        let first = match completed(self.rows, "session.practice") {
            Ok(made) if made.is_empty() => Failed,
            _ => Unprovable,
        };
        [first, said(self.any_typed()), said(self.reopened(None)), Failed, Failed]
    }

    fn tried(&self, copy: &Practice) -> ([Outcome; 5], Outcome) {
        let nothing = [said(self.practice(copy)), said(self.any_typed()), said(self.reopened(None)), Failed, Failed];
        let Ok(id) = self.launch_of(copy) else { return ([nothing[0], nothing[1], nothing[2], Unprovable, Unprovable], Unprovable) };
        let prepared = prepared(&copy.report);
        let (proof, inputs) = match self.apart(copy, id) {
            Ok((rows, driver, pictures)) => proven(&copy.report, &rows, &driver, &pictures, prepared),
            Err(open) => (Proof::default(), open),
        };
        let rows = launch(self.rows, id);
        let called = said(all_called(&rows, self.driver, &copy.report, &proof, prepared, 0));
        let whole = total([Passed; 6], &[general(&rows, &copy.report, prepared), inputs, called]).0;
        let runs = match self.runs(copy, id) {
            Ok(runs) => runs,
            Err(open) => return ([nothing[0], nothing[1], nothing[2], open, open], whole),
        };
        let mut best = nothing;
        for run in &runs {
            let source = run.block.as_ref().map_err(|&open| open).and_then(|block| s(get(get(block, "producer")?, "module")?, "sha256"));
            let trial = [
                nothing[0],
                source.map_or(nothing[1], |sha| said(self.typed(sha))),
                said(source.and_then(|sha| self.reopened(Some(sha)))),
                said(source.and_then(|sha| self.proposed(sha, run))),
                said(applied(copy, prepared, &proof, run)),
            ];
            if score(&trial) >= score(&best) { best = trial }
        }
        (best, whole)
    }

    fn opening_of(&self, copy: &Practice) -> Check<&'a Value> {
        let mut own = self.rows.iter().filter(|r| is(r, "opening") && n(r, "launch").is_ok_and(|id| id >> COPY != 0)
            && s(r, "genesis") == Ok(&copy.genesis));
        own.next().ok_or(Unprovable)
    }

    fn launch_of(&self, copy: &Practice) -> Check<u64> { n(self.opening_of(copy)?, "launch") }

    fn practice(&self, copy: &Practice) -> Check<Outcome> {
        let id = self.launch_of(copy)?;
        one(self.rows.iter().filter(|r| is(r, "copy") && n(r, "id") == Ok(id) && n(r, "launch") == Ok(id >> COPY)))?;
        let made = completed(self.rows, "session.practice")?;
        if !made.iter().any(|(route, _)| n(route, "launch") == Ok(id >> COPY)) { return Err(Unprovable) }
        Ok(verdict(copy.profile == "solving" && copy.folder != self.kept.solve))
    }

    /// The rows of the copy and of the driver as one launch of their own, as `opening` reads one. The driver knows only the launch that
    /// opened the copy, whose exit is the copy's too, and its log says which pictures are of a copy's window. A launch can open one copy
    /// after another, so the looks and the presses are those between the first and the last row of this one. How far the copy's journal
    /// was at a picture follows from its actions, since the driver read the original's.
    fn apart(&self, copy: &Practice, id: u64) -> Check<Alone> {
        let parent = |r: &&Value| n(r, "launch") == Ok(id >> COPY);
        let own = |r: &Value| extend(r.clone(), [("launch", int(id))]);
        let mut rows = launch(self.rows, id);
        let open = n(rows.first().ok_or(Unprovable)?, "at")?..=n(rows.last().ok_or(Unprovable)?, "at")?;
        let within = |r: &Value| n(r, "at").is_ok_and(|at| open.contains(&at));
        let written: Vec<_> = steps(&copy.report, 0)?.filter_map(|e| {
            let action = rows.iter().find(|r| is(r, "action") && r.get("order") == e.get("number"))?;
            Some((n(action, "at").ok()?, n(e, "frame").ok()?))
        }).collect();
        let opened = list(&copy.report, "entries")?.iter().find(|e| is(e, "epoch")).ok_or(Unprovable)?;
        let base = n(opened, "frame")?;
        rows.extend(self.rows.iter().filter(parent).filter(|r| is(r, "exit")).map(own));
        let shows = |look: &Value| {
            let row = n(look, "row").ok().and_then(|row| usize::try_from(row).ok()?.checked_sub(1));
            row.and_then(|row| self.kept.log.get(row)).and_then(|row| row.get("copy")) == Some(&Value::Bool(true))
        };
        let presses: BTreeSet<_> = self.driver.iter().filter(|r| is(r, "press") && within(r)).filter_map(|r| n(r, "press").ok()).collect();
        let driver: Vec<Value> = self.driver.iter().filter(parent).filter(|r| match s(r, "kind") {
            Ok("look") => shows(r) && within(r),
            Ok("press" | "pressed") => n(r, "press").is_ok_and(|press| presses.contains(&press)),
            _ => true,
        }).map(own).collect();
        let pictures = self.pictures.iter().filter_map(|(look, image, key, _)| {
            let at = n(driver.iter().find(|r| is(r, "look") && n(r, "look") == Ok(*look))?, "at").ok()?;
            let frames = written.iter().filter(|(told, _)| *told <= at).map(|(_, frame)| *frame).max();
            Some((*look, image.clone(), *key, frames.unwrap_or(base)))
        }).collect();
        Ok((rows, driver, pictures))
    }

    fn runs(&self, copy: &Practice, id: u64) -> Check<Vec<Run<'a>>> {
        let previews: Vec<_> = self.rows.iter().filter(|r| is(r, "previews") && n(r, "launch") == Ok(id)).collect();
        let Some(file) = self.kept.files.get(&format!("{}/handed", copy.folder)) else {
            return if previews.is_empty() { Ok(vec![]) } else { Err(Unprovable) };
        };
        let lines: Vec<Value> = String::from_utf8_lossy(file).lines().filter_map(|line| json::parse(line.as_bytes()).ok()).collect();
        let mut runs = Vec::new();
        for preview in &previews {
            let word = get(preview, "last")?;
            let holds = |line: &&Value| list(line, "words").is_ok_and(|words| words.contains(word));
            let blocks: BTreeSet<&str> = lines.iter().filter(holds).filter_map(|line| s(line, "block").ok()).collect();
            let block = match maker(&copy.report, preview, &blocks) {
                Ok(None) => continue,
                Ok(Some(block)) => json::parse(block.trim_end().as_bytes()).map_err(|_| Unprovable),
                Err(open) => Err(open),
            };
            runs.push(Run { preview, block, route: self.ran(preview) });
        }
        if runs.is_empty() && !lines.is_empty() { Err(Unprovable) } else { Ok(runs) }
    }

    /// The command whose job was at work when the preview was made, with its end.
    fn ran(&self, preview: &Value) -> Check<(&'a Value, &'a Value)> {
        let at = n(preview, "seq")?;
        let own = |kind: &'static str| self.rows.iter().filter(move |r| is(r, kind) && r.get("launch") == preview.get("launch"));
        let began = own("begin").rfind(|r| s(r, "work") == Ok("job") && n(r, "seq").is_ok_and(|seq| seq < at)).ok_or(Unprovable)?;
        let route = route(self.rows, began)?;
        let end = end(self.rows, route)?;
        if n(end, "seq")? < at { Err(Unprovable) } else { Ok((route, end)) }
    }

    /// The program runs an own entry only under the row that carries its module's name and its own (`turns.rs`).
    fn proposed(&self, sha: &str, run: &Run) -> Check<Outcome> {
        let block = run.block.as_ref().map_err(|&open| open)?;
        let producer = get(block, "producer")?;
        if s(block, "author")? != "own" || !is(producer, "program") { return Ok(Failed) }
        let (route, end) = run.route?;
        let source = self.sources.get(sha).ok_or(Unprovable)?;
        let row = row_of(&format!("tool.{}.{}", module(source)?, s(producer, "entry")?));
        Ok(verdict(route.get("row") == Some(&row) && s(end, "fate")? == "completed"))
    }

    fn any_typed(&self) -> Check<Outcome> {
        let found: Vec<_> = self.sources.keys().map(|sha| said(self.typed(sha))).collect();
        if found.contains(&Passed) { return Ok(Passed) }
        if found.is_empty() && !self.keyed().contains("edition") { return Ok(Failed) }
        if found.is_empty() || found.contains(&Unprovable) { Err(Unprovable) } else { Ok(Failed) }
    }

    fn inputs(&self) -> impl Iterator<Item = &'a Value> { self.kept.log.iter().filter(|r| is(r, "input")).filter_map(|r| r.get("action")) }

    fn keyed(&self) -> String { squeezed(&self.inputs().filter_map(|a| s(a, "text").ok()).collect::<Vec<_>>().concat()) }

    /// The solver typed a source whose every line the driver put in as text. Of one that was mended in between, the program has to say
    /// that it is the solver's own. It says so of a pasted text too, so then nothing may have been pasted.
    fn typed(&self, sha: &str) -> Check<Outcome> {
        let source = self.sources.get(sha).ok_or(Unprovable)?;
        if words(source).take(2).ne(["edition", "6cs-1"]) { return Ok(Failed) }
        let own = self.author(sha);
        if own == Some(false) { return Ok(Failed) }
        let keyed = self.keyed();
        if source.lines().map(squeezed).all(|line| keyed.contains(&line)) { return Ok(Passed) }
        let pastes = |a: &Value| matches!(s(a, "key"), Ok("V" | "Insert")) || s(a, "button") == Ok("right");
        if own == Some(true) && !keyed.is_empty() && !self.inputs().any(pastes) { Ok(Passed) } else { Err(Unprovable) }
    }

    /// Whether the program holds the text for the solver's own. `None` where it never said.
    fn author(&self, sha: &str) -> Option<bool> {
        let records = self.kept.files.iter().filter(|(name, _)| name.ends_with("workspace-record.json"));
        let entries = records.filter_map(|(_, bytes)| json::parse(bytes).ok()).filter_map(|r| r.get("entries")?.as_array().map(<[Value]>::to_vec));
        let own: Vec<bool> = entries.flatten().filter(|e| e.as_array().is_some_and(|e| e.first() == Some(&text(sha))))
            .map(|e| e.as_array().is_some_and(|e| e.get(1) == Some(&text("own")))).collect();
        if own.is_empty() { None } else { Some(own.iter().all(|&own| own)) }
    }

    /// The program runs an entry only from text that it has just compiled without a finding, by the digest of that text (`programs.rs`).
    /// So the run of the module `ran` is the passing compile of its bytes. The sealed file holds the bytes of the last save, and those
    /// were opened again if it was closed and opened after that. Without a run no row says what a compile found, nor in which text:
    /// `compiled` would be that row, with the job as `id`, the digest of the text as `last`, and 1 or 0 as `actions`.
    fn reopened(&self, ran: Option<&str>) -> Check<Outcome> {
        let mut events = Vec::new();
        for (name, now) in [("file.document.save", 1), ("file.document.save_as", 1), ("file.document.close", 2), ("file.document.open", 3)] {
            for (_, end) in completed(self.rows, name)? { events.push((n(end, "at")?, now)) }
        }
        // A solve that opens reads the files of its documents anew.
        for r in self.rows.iter().filter(|r| is(r, "opening")) { events.push((n(r, "at")?, 2)) }
        events.sort_unstable();
        let (mut stage, mut once) = (0, false);
        for (_, now) in events {
            if now == 1 || now == stage + 1 { stage = now }
            once |= stage == 3;
        }
        let saved: Vec<_> = self.kept.files.iter().filter(|(name, _)| name.starts_with("files/")).collect();
        let possible = match ran {
            Some(sha) => saved.iter().any(|(name, bytes)| name.ends_with(SCRIPT) && sha256_hex(bytes) == sha),
            None => !saved.is_empty() && self.rows.iter().any(|r| is(r, "begin") && s(r, "work") == Ok("job")),
        };
        if !possible { return Ok(Failed) }
        // The rows name no file, so with a second one beside it nobody knows which was opened.
        match stage { 3 if ran.is_some() && saved.len() == 1 => Ok(Passed), 0 => Err(Unprovable), _ if once => Err(Unprovable), _ => Ok(Failed) }
    }
}

/// The program prepares a copy before it first opens.
fn prepared(report: &Value) -> u64 {
    let entries = list(report, "entries").unwrap_or_default();
    entries.iter().take_while(|e| !is(e, "epoch")).filter_map(|e| n(e, "number").ok()).max().unwrap_or(0)
}

/// Which of the `blocks` that handed out the word of `preview` it was made for. A word has a new line for each new maker, and the
/// preview's draft digest covers the letters with the block (`run_word_job`). The letters stand in a commit of the word. Without one
/// nobody knows which of two makers it was.
fn maker<'a>(report: &Value, preview: &Value, blocks: &BTreeSet<&'a str>) -> Check<Option<&'a str>> {
    let word = preview.get("last");
    let Some(commit) = steps(report, 0)?.find(|e| is(e, "word") && e.get("literal") == word) else {
        return if blocks.len() > 1 { Err(Unprovable) } else { Ok(blocks.first().copied()) };
    };
    let letters = get(commit, "steps")?;
    let draft = |block: &str| sha256_hex(object([("letters", letters.clone()), ("provenance", text(block))]).canonical().as_bytes());
    let made = s(preview, "command")?;
    Ok(blocks.iter().copied().find(|block| draft(block) == made))
}

fn applied(copy: &Practice, prepared: u64, proof: &Proof, run: &Run) -> Check<Outcome> {
    let uses: Vec<_> = steps(&copy.report, prepared)?.filter(|e| is(e, "word") && e.get("literal") == run.preview.get("last")).collect();
    let [commit] = uses[..] else { return Ok(Failed) };
    if list(commit, "steps")?.len() != 2 || !pressed(proof, commit)? { return Ok(Failed) }
    let shown = proof.previews.get(&n(commit, "number")?).ok_or(Unprovable)?;
    Ok(verdict(shown.get("id") == run.preview.get("id")))
}

// ----- what `unit` hands over -----

/// Where the parts of a unit lie. The solves are named by their folders in the world, each with its seal.
pub struct Place<'a> {
    pub world: &'a Path,
    pub sealed: &'a Value,
    pub start: &'a Path,
    pub facts: &'a Value,
    pub log: &'a [Value],
    pub solves: Vec<(&'a str, &'a PathBuf, &'a Value)>,
    pub main: usize,
    pub scratch: &'a Path,
}

pub fn kept(place: &Place) -> Result<Kept> {
    let read_here = |name: &str| name.starts_with("files/") || name.ends_with(LOG)
        || ["handed", "workspace.json", "workspace-record.json"].contains(&name.rsplit('/').next().unwrap_or(name));
    let mut files = BTreeMap::new();
    for (name, seal) in place.sealed.as_object().ok_or_else(|| missing("unreadable seals of the world"))? {
        if !read_here(name) { continue }
        let bytes = unit::read_capped(&place.world.join(unit::safe_rel(name)?), 64 << 20, "a file of the world")?;
        unit::check_seal(&bytes, seal, "file of the world")?;
        files.insert(name.clone(), bytes);
    }
    let (solve, folder, _) = place.solves[place.main];
    let mut copies = Vec::new();
    for (i, (name, folder, seal)) in place.solves.iter().enumerate() {
        if i != place.main && is_practice(folder)? {
            let copy = practised(name, folder, seal, &place.scratch.join(format!(".k2-practice-{}-{i}.index", std::process::id())))?;
            unit::check_imported(&copy.report, false)?;
            copies.push(copy);
        }
    }
    let documents = place.facts.get("documents").and_then(Value::as_array).unwrap_or_default();
    Ok(Kept {
        solve: solve.to_owned(),
        prepared: nat(place.facts, "history")?,
        journal: journal(folder)?,
        files,
        start: started(place)?,
        documents: documents.iter().filter_map(|d| d.get("sha256")?.as_str().map(str::to_owned)).collect(),
        log: place.log.to_vec(),
        copies,
    })
}

fn journal(folder: &Path) -> Result<Vec<Value>> {
    let (mut reader, mut frames) = (BufReader::new(File::open(folder.join("journal"))?), Vec::new());
    while let Some(frame) = input::frame(&mut reader)? { frames.push(frame.value) }
    Ok(frames)
}

/// The files of the start, whose folder stands beside its facts. None where it is not there or not the one that the facts name.
fn started(place: &Place) -> Result<BTreeMap<String, Vec<u8>>> {
    fn walk(root: &Path, folder: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() { walk(root, &path, files)?; continue }
            let name = path.strip_prefix(root).map_err(|_| missing("a file outside the start"))?.to_string_lossy().replace('\\', "/");
            files.insert(name, unit::read_capped(&path, 256 << 20, "a file of the start")?);
        }
        Ok(())
    }
    let (folder, mut files) = (place.start.with_extension(""), BTreeMap::new());
    if folder.is_dir() { walk(&folder, &folder, &mut files)? }
    let rows = files.iter().map(|(name, bytes)| Value::Array(vec![text(name), text(&sha256_hex(bytes))])).collect();
    if sha256_hex(Value::Array(rows).canonical().as_bytes()) != string(place.facts, "files_digest")? { files.clear() }
    Ok(files)
}

/// Whether the program made the solve in `folder` as a practice copy.
pub(crate) fn is_practice(folder: &Path) -> Result<bool> {
    let mut reader = BufReader::new(File::open(folder.join("journal"))?);
    input::frame(&mut reader)?;
    let first = input::frame(&mut reader)?;
    let row = first.as_ref().and_then(|frame| frame.value.get("transaction")?.get("row"));
    Ok(row == Some(&text("session.practice")))
}

/// Replay the practice copy with the same exception for preparation as ordinary replay.
/// Additionally protect every prepared action against undo in the task.
fn practised(name: &str, folder: &Path, seal: &Value, scratch: &Path) -> Result<Practice> {
    let index = File::options().read(true).write(true).create_new(true).open(scratch)?;
    let found = practised_with(name, folder, seal, index);
    fs::remove_file(scratch)?;
    found
}

fn practised_with(name: &str, folder: &Path, seal: &Value, index: File) -> Result<Practice> {
    let root = model::root()?;
    let kernel = Kernel::load(&root.join("assets")).map_err(model::unread)?;
    let mut reader = BufReader::new(File::open(folder.join("journal"))?);
    let first = input::frame(&mut reader)?.ok_or_else(|| bad("empty journal"))?;
    ensure(string(seal, "genesis")? == first.hash, "foreign genesis of a practice copy")?;
    let (start, genesis) = (first.value.clone(), first.hash.clone());
    let (mut notes, labels) = input::Input::open(folder, first, &kernel, nat(seal, "length")?)?;
    let mut index = Index::new(index, File::open(folder.join("journal"))?)?;
    let mut fold = replay::Fold::new(root, &kernel, &start, seal, labels)?;
    let mut versions = versions::Versions::default();
    let (mut entries, mut actions, mut prepared, mut preparing) = (vec![fold.boundary("genesis", 1)], 0, 0, true);
    loop {
        let (offset, number) = (reader.stream_position()?, entries.len() as u64 + 1);
        let Some(frame) = input::frame(&mut reader)? else { break };
        entries.push(match string(&frame.value, "record")? {
            "command_epoch" => {
                notes.inspect(&frame)?;
                preparing = false;
                fold.reopen(nat(&frame.value, "epoch")?)?;
                fold.resumed(&index, number)
            }
            "command_action" => {
                let tx = field(&frame.value, "transaction")?;
                let class = fold.classify(tx)?;
                notes.inspect(&frame)?;
                setups::check(&notes, &mut index, tx, &kernel)?;
                actions += 1;
                ensure(nat(tx, "order")? == actions, "discontinuous action order")?;
                if preparing { prepared = actions }
                let noted = notes.origin(&frame.hash, actions, preparing);
                let origin = noted.as_ref().map_or(Value::Null, |(origin, _)| origin.clone());
                let row = fold.action(&notes, &mut index, tx, (offset, number), class, origin)?;
                // What takes a prepared action back has no note either, since the program takes its origin from that action.
                unit::check_taken_back(std::slice::from_ref(&row), prepared)?;
                let (origin, import) = noted?;
                let from = if preparing { Value::Null } else { versions.action(&notes, &mut index, tx, &origin)? };
                // Here each row is one record of the journal, so a marked stretch is known from now on and has no row.
                if !preparing { versions.stretches(&notes, &mut index, tx, &fold.lines, (&kernel, &fold.full, &start))?; }
                versions.facts(&notes, &mut index, tx, &origin, import.as_deref(), extend(row, [("recording", from)]))?
            }
            "command_workspace" => {
                let (kind, own) = versions.auxiliary(&frame, &notes, &mut index, &kernel, &fold.full, &start, actions)?;
                extend(fold.boundary(kind, number), own)
            }
            other => return Err(missing(format!("unsupported journal record {other}"))),
        });
        let differs = entries.last().is_some_and(|row| row.get("first_difference") != Some(&Value::Null));
        ensure(!differs, "a practice copy differs from its journal")?;
    }
    let whole = actions == nat(seal, "length")? && entries.len() as u64 == nat(seal, "frames")? && string(seal, "last")? == fold.hash;
    ensure(whole, "a practice copy ends elsewhere than its seal")?;
    unit::check_targets(&entries, prepared)?;
    Ok(Practice {
        folder: name.to_owned(),
        genesis,
        profile: string(&start, "profile")?.to_owned(),
        // How many notes fit no action of the copy is judged with its imports, as in the report of `replay`.
        report: object([("actions", int(actions)), ("entries", Value::Array(entries)), ("exit", int(0)), ("ignored_notes", int(notes.ignored()))]),
    })
}
