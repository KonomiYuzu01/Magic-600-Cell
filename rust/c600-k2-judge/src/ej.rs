//! EJ. The driver seals the solve. The private handoff adds the engine runs and two independent readings.
use super::*;
use es::record::{Record, Save};
use m1::Outcome::*;
use std::collections::{BTreeMap, BTreeSet};
use unit::{check_seal, field, known, list, nat, read_capped, string};

#[cfg(test)]
mod tests;

pub(crate) struct Played<'a> {
    pub world: &'a Path,
    pub sealed: &'a Value,
    pub closed: &'a str,
    pub extra: &'a Value,
    pub start: &'a Value,
    pub prepared: u64,
    pub main: &'a [Value],
    pub others: &'a [Value],
    pub rows: &'a [Value],
    pub choices: &'a [Value],
    pub log: &'a [Value],
    pub pictures: &'a [m1::Picture],
}

const POINTS: [(&str, usize); 6] =
    [("plan", 1), ("statement", 2), ("scope", 2), ("proof", 3), ("repeatability", 3), ("addition", 4)];
type Time = (u64, u64);

struct Findings(es::Judged);

impl Findings {
    fn add(&mut self, line: usize, error: Failure) {
        let (part, message) = (&mut self.0.lines[line - 1], format!("line {line}: {}", error.detail));
        if error.exit == 2 {
            *part = Failed;
            self.0.failed.push(message);
        } else {
            if *part == Passed {
                *part = Unprovable
            }
            self.0.open.push(message);
        }
    }

    fn check<T>(&mut self, line: usize, r: Result<T>) -> Option<T> {
        match r {
            Ok(x) => Some(x),
            Err(e) => {
                self.add(line, e);
                None
            }
        }
    }
}

fn flag(v: &Value, key: &str) -> Result<bool> {
    match field(v, key)? {
        Value::Bool(b) => Ok(*b),
        _ => Err(missing(format!("unreadable {key}"))),
    }
}

fn nonempty<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = string(v, key)?.trim();
    known(!s.is_empty(), &format!("empty {key}"))?;
    Ok(s)
}

struct Documents {
    hashes: Value,
    files: Value,
    rule: Option<Time>,
    views: String,
    counter: bool,
}

const PARTS: [(&str, usize); 6] =
    [("plan", 1), ("document", 2), ("checker", 3), ("report", 3), ("views", 3), ("rule", 2)];

fn saved<'a>(saves: &'a [Save], file: &str) -> impl DoubleEndedIterator<Item = &'a Save> {
    let path = sha256_hex(file.as_bytes());
    saves.iter().filter(move |s| {
        !s.copy && s.row > 0 && s.file.as_ref() == Some(&path) && s.wrote.as_deref().is_some_and(digest)
    })
}

impl Documents {
    // Record::saves is chronological. The last text saved before a press can differ from the closing text.
    fn changed(&self, unit: &Played, part: &str, saves: &[Save], before: Time) -> Result<Option<bool>> {
        let Some((file, now)) = self.files.get(part).and_then(Value::as_str).zip(self.hashes.get(part).and_then(Value::as_str)) else { return Ok(None) };
        let prior = saved(saves, file).rfind(|s| (s.launch, s.at) < before);
        let (from, text) = (prior.map_or(0, |s| s.launch), prior.and_then(|s| s.wrote.as_deref()));
        for launch in m1::broken(unit.rows).range(from..before.0) {
            known(unit.left(*launch, file) == Some(text), &format!("a save of {file} can be among the rows that launch {launch} lost"))?;
        }
        Ok(text.map(|text| text != now))
    }
}

impl Played<'_> {
    /// The digest of a file of the world as the driver found it once a launch was over, and `Some(None)` where there was no such file.
    fn left(&self, launch: u64, file: &str) -> Option<Option<&str>> {
        let parts = unit::parts(self.log, self.rows, self.choices);
        let mut own = parts.iter().filter(|part| part.0 == Some(launch));
        let (_, part) = own.next().filter(|_| own.next().is_none())?;
        let files = part.iter().rfind(|r| m1::is(r, "sealed") || m1::is(r, "found"))?.get("files")?.as_object()?;
        files.get(file).map_or(Some(None), |seal| Some(Some(seal.as_array()?.get(1)?.as_str()?)))
    }

    fn parts(&self) -> Result<BTreeMap<&str, String>> {
        let mut names = BTreeMap::new();
        if self.extra.get("parts").is_some() {
            for pair in list(self.extra, "parts")? {
                let Some([Value::String(part), Value::String(file)]) = pair.as_array() else {
                    return Err(missing("expected [part, file] in parts.json"));
                };
                known(PARTS.iter().any(|&(name, _)| name == part), "unknown EJ part")?;
                known(names.insert(part.as_str(), file.clone()).is_none(), "EJ part named twice")?;
            }
        }
        for file in names.values() {
            known(
                file.strip_prefix("files/")
                    .is_some_and(|leaf| !matches!(leaf, "" | "." | "..") && !leaf.contains(['/', '\\', ':', '\0'])),
                "invalid EJ document name",
            )?;
        }
        Ok(names)
    }

    fn document(&self, file: &str, saves: &[Save]) -> Result<(String, Time, String)> {
        let seal = field(self.sealed, file)?;
        let data = read_capped(&self.world.join(file), 16 << 20, file)?;
        check_seal(&data, seal, file)?;
        let sha = sha256_hex(&data);
        let body = String::from_utf8(data).map_err(|_| missing(format!("unreadable {file}")))?;
        known(!body.trim().is_empty(), &format!("empty {file}"))?;
        let saved = saved(saves, file)
            .find(|s| s.wrote.as_ref() == Some(&sha))
            .map(|s| (s.launch, s.at))
            .ok_or_else(|| missing(format!("no recorded save of {file}")))?;
        Ok((sha, saved, body))
    }

    fn documents(&self, saves: &[Save], said: &mut Findings) -> Documents {
        let empty =
            || Documents { hashes: object([]), files: object([]), rule: None, views: String::new(), counter: false };
        let mut docs = empty();
        let Some(names) = said.check(2, self.parts()) else { return docs };
        let mut used = BTreeSet::new();
        for (name, line) in PARTS {
            if name == "rule" && !docs.counter && !names.contains_key(name) {
                continue;
            }
            let file = names.get(name).cloned().unwrap_or_else(|| format!("files/{name}.6cs"));
            if !used.insert(file.clone()) {
                said.add(line, missing("one document named for two EJ parts"));
                return empty();
            }
            if let Some((sha, time, body)) = said.check(line, self.document(&file, saves)) {
                docs.hashes = extend(docs.hashes, [(name, text(&sha))]);
                docs.files = extend(docs.files, [(name, text(&file))]);
                if name == "rule" {
                    docs.rule = Some(time)
                }
                if name == "document" {
                    docs.counter = body.lines().next() == Some("# EJ counterexample")
                }
                if name == "views" {
                    docs.views = body
                }
            }
        }
        docs
    }

    fn view(&self, record: &Record, docs: &Documents, saves: &[Save]) -> Result<bool> {
        let view = field(self.extra, "view")?;
        let (look, command) = (nat(view, "look")?, string(view, "command")?);
        let entry = command.strip_prefix("tool.views.").unwrap_or("");
        known(
            !entry.is_empty()
                && entry.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && field(view, "source")? == field(&docs.hashes, "views")?,
            "view does not name the handed-in script",
        )?;
        // The job proves execution. Check the declaration as well, since a tool row names no source version.
        let source = docs.views.lines().map(|line| line.split('#').next().unwrap_or("")).collect::<Vec<_>>().join(" ");
        let words: Vec<_> =
            source.split(|c: char| c.is_whitespace() || matches!(c, '(' | ';')).filter(|s| !s.is_empty()).collect();
        known(
            words.windows(2).any(|w| w == ["module", "views"])
                && words.windows(3).any(|w| w == ["export", "view", entry]),
            "view entry missing from the saved script",
        )?;
        known(
            self.pictures.iter().any(|p| p.0 == look && Some(&p.1) == view.get("image")),
            "missing matched view picture",
        )?;
        if !self.log.is_empty() {
            let choice = self.choices.iter().find(|r| m1::is(r,"look") && nat(r,"look").ok()==Some(look))
                .ok_or_else(|| missing("no driver look for the view"))?;
            let seen = self.log.get((nat(choice,"row")? as usize).wrapping_sub(1)).ok_or_else(|| missing("missing capture"))?;
            let [before,after] = list(seen,"capture")? else { return Err(missing("missing capture interval")) };
            let (before,after) = (before.as_i64().unwrap_or(-1),after.as_i64().unwrap_or(-1));
            let key = self.pictures.iter().find(|p|p.0==look).ok_or_else(|| missing("missing view picture"))?.2;
            known(before>=0 && before<=after && nat(choice,"at")? >= after as u64
                && m1::is(seen,"seen") && seen.get("frame")==view.get("image")
                && ["device","surface"].iter().zip(key).all(|(k,v)| seen.get(k).is_none() || nat(seen,k).ok()==Some(v)),
                "view picture does not match the capture interval or surface")?;
            // Match the driver's 5 ms uncertainty in pictures.py. The handoff alone cannot choose an earlier frame.
            let mut delivered = false;
            for r in self.rows.iter().filter(|r|r.get("launch")==choice.get("launch")
                && (m1::is(r,"frame") || m1::is(r,"delivery"))) {
                if [nat(r,"epoch")?,nat(r,"id")?] != key[..2] { continue }
                let stamp = [nat(r,"row")?,nat(r,"frame")?];
                if m1::is(r,"delivery") && stamp == key[2..] {
                    delivered = nat(r,"at")?.saturating_add(5_000_000) < before as u64;
                }
                if stamp.as_slice() > &key[2..] && m1::is(r,"frame") && nat(r,"at")? <= after as u64 + 5_000_000 {
                    return Err(missing("another frame could be in the view picture"))
                }
            }
            known(delivered, "view picture was not on screen before capture")?;
            // A launch that broke off can have lost such a frame, unless a later row of the window came.
            let launch = choice.get("launch");
            let later = |r: &Value| r.get("launch") == launch && r.get("from") == Some(&text("host")) && nat(r,"at").is_ok_and(|at| at > after as u64 + 5_000_000);
            known(!launch.and_then(Value::as_i64).is_some_and(|launch| m1::broken(self.rows).contains(&(launch as u64))) || self.rows.iter().any(later),
                "the window's rows behind the view picture are lost")?;
        }
        let time =
            record.shown_job(look, command).map_err(|_| missing("no delivered picture following the view's run"))?;
        docs.changed(self, "views", saves, time)?.ok_or_else(|| missing("no save of the views file before its run"))
    }

    fn history(&self, record: &Record) -> Result<History> {
        let given = string(self.start, "state_digest")?.to_owned();
        let mut history = History {
            first: (u64::MAX, u64::MAX),
            seen: BTreeMap::from([(given.clone(), (0, 0))]),
            excluded: BTreeSet::from([given]),
        };
        let others = self.others.iter().map(|rep| list(rep, "entries")).collect::<Result<Vec<_>>>()?;
        for (entries, skip) in std::iter::once((self.main, self.prepared)).chain(others.into_iter().map(|e| (e, 0))) {
            let mut creating = skip == 0;
            let mut previous: Option<&Value> = None;
            for e in entries {
                for key in ["before", "after"] {
                    if let Some(state) = e.get(key).and_then(Value::as_str) {
                        history.excluded.insert(state.to_owned());
                    }
                }
                if !nat(e, "number").is_ok_and(|n| n > skip) || string(e, "history")? != "moves" {
                    continue;
                }
                // Held::stand publishes the start/ commands in epoch 1. SolveMix runs
                // after reopening. An epoch boundary alone never starts another mix.
                let row = string(e, "row")?;
                let pair = (previous.map_or(Ok(""), |e| string(e, "row"))?, row);
                if creating && nat(e, "epoch")? == 1 && string(e, "command")?.starts_with("start/") {
                    previous = Some(e);
                    continue;
                }
                // The draw of the word, and what takes it back when the solver stops the mix and presses its button once more. The
                // window sends each by itself, and none of them changes the state.
                let staging = !matches!(row, "operation.execute" | "jumble.word.commit") && e.get("before") == e.get("after");
                let mixing = matches!(pair, ("session.scramble","operation.execute") | ("jumble.scramble","jumble.word.commit"))
                    && e.get("origin").and_then(|o| o.get("kind")) == Some(&text("scramble"));
                // SolveMix carries the confirmation that opened the new solve through all three commands, or the press that has it go on
                // after a restart of the program through the last two.
                let setup = creating && (staging || mixing) && record.creation_mix(e, previous.filter(|_| mixing));
                if setup && staging { previous = Some(e); continue }
                creating = false;
                let time = if setup {
                    let (launch, action, _) = record.action(e).map_err(|_| missing("unmatched initial mix"))?;
                    (launch, nat(action, "at")?)
                } else {
                    let act = record.act(e).map_err(|_| missing("unmatched action on the puzzle"))?;
                    let press = record.press(&act).map_err(|_| missing("no input for the action on the puzzle"))?;
                    history.first = history.first.min((act.launch, nat(press.row, "at")?));
                    (act.launch, nat(act.action, "at")?)
                };
                if string(e, "after_domain")? == "jumble" {
                    history
                        .seen
                        .entry(string(e, "after")?.to_owned())
                        .and_modify(|old| *old = time.min(*old))
                        .or_insert(time);
                }
            }
        }
        Ok(history)
    }
}

struct History {
    first: Time,
    seen: BTreeMap<String, Time>,
    excluded: BTreeSet<String>,
}

fn height_four(state: &Value) -> Result<()> {
    let layers = field(state, "heights")?.as_object().ok_or_else(|| missing("missing height layers"))?;
    let mut total = 0u64;
    for (h, n) in layers {
        let count = n.as_i64().and_then(|x| u64::try_from(x).ok()).ok_or_else(|| missing("invalid height count"))?;
        known(matches!(h.as_str(), "0" | "2" | "4") && count > 0, "state is not of height 4")?;
        total = total.checked_add(count).ok_or_else(|| missing("invalid height total"))?;
    }
    let on = layers.get("0").and_then(Value::as_i64).unwrap_or(0) as u64;
    known(
        total == c600_jumble::model::NP as u64 && layers.contains_key("4") && nat(state, "off")? == total - on,
        "missing full height-four census",
    )
}

fn bound(v: &Value, docs: &Documents, closed: &str, reader: bool) -> Result<()> {
    known(
        string(v, "closed")? == closed
            && field(v, "checker")? == field(&docs.hashes, "checker")?
            && (!reader || field(v, "document")? == field(&docs.hashes, "document")?),
        "another unit, checker or document",
    )
}

fn state<'a>(v: &'a Value, docs: &Documents, closed: &str) -> Result<(&'a str, bool, bool)> {
    bound(v, docs, closed, false)?;
    let id = string(v, "state_digest")?;
    let covered = flag(v, "covered")?;
    known(
        string(v, "format")? == "c600-ej-check-1"
            && string(v, "class")? == "jumbling"
            && nat(v, "height")? == 4
            && digest(id)
            && flag(v, "done")?
            && (nat(v, "cases")? > 0 || !covered),
        "incomplete or wrong engine result",
    )?;
    nat(v, "elapsed_ms")?;
    height_four(v)?;
    Ok((id, covered, flag(v, "holds")?))
}

fn states(unit: &Played, docs: &Documents, history: &History, said: &mut Findings) -> usize {
    let mut unique = BTreeMap::new();
    let (mut proofs, mut counter) = (Vec::new(), None);
    let states = said.check(2, list(unit.extra, "states")).unwrap_or_default();
    for v in states {
        if *v == Value::Null {
            said.add(2, missing("missing checker result.json"));
            continue;
        }
        let Some((id, covered, holds)) = said.check(2, state(v, docs, unit.closed)) else { continue };
        let answers = unique.entry(id).or_insert_with(BTreeSet::new);
        if !answers.is_empty() {
            said.add(2, missing("duplicate state"));
        }
        answers.insert((covered, holds));
    }
    for (id, answers) in unique {
        if answers.len() > 1 {
            said.add(2, bad("conflicting answers for one state"));
            continue;
        }
        let Some((covered, holds)) = answers.first().copied() else { continue };
        if docs.counter {
            let Some(&time) = history.seen.get(id) else {
                said.add(2, missing("state outside the played solve"));
                continue;
            };
            if covered && holds {
                proofs.push(time)
            }
            if covered && !holds {
                counter = Some(counter.map_or(time, |c: Time| c.min(time)))
            }
        } else if history.excluded.contains(id) {
            said.add(2, missing("hidden state was given or reached"));
        } else if covered {
            if !holds {
                said.add(2, bad("the statement breaks on a covered hidden state"))
            } else {
                proofs.push((0, 0))
            }
        }
    }
    if docs.counter {
        if let Some(time) = counter {
            proofs.retain(|t| *t < time);
            if docs.rule.is_some_and(|rule| rule >= time) {
                // The first save of the rule can be among the rows that a launch lost. The file as that launch left it tells whether it is.
                let [file, sha] = [&docs.files, &docs.hashes].map(|of| of.get("rule").and_then(Value::as_str));
                let hides = |launch: &u64| file.and_then(|file| unit.left(*launch, file)).is_none_or(|left| left == sha);
                let launch = m1::broken(unit.rows).into_iter().take_while(|&launch| launch < time.0).find(hides);
                said.add(2, launch.map_or_else(|| bad("rule written after its counterexample"),
                    |launch| missing(format!("a save of the rule can be among the rows that launch {launch} lost"))));
            }
        } else {
            said.add(2, missing("missing verified counterexample"))
        }
    }
    let needed = 3usize.saturating_sub(proofs.len());
    if needed > 0 {
        said.add(2, missing(format!("not covered, {needed} more states needed")))
    }
    needed
}

fn point(v: &Value) -> Result<bool> {
    nonempty(v, "reason")?;
    flag(v, "met")
}

fn reader(v: &Value, unit: &Played, docs: &Documents) -> Result<(String, Vec<bool>)> {
    bound(v, docs, unit.closed, true)?;
    let model = nonempty(v, "model")?.to_lowercase();
    known(
        !flag(v, "finder")? && flag(v, "independent")? && model != nonempty(unit.extra, "finder_model")?.to_lowercase(),
        "reader is not independent of the finder",
    )?;
    known(field(v, "view")? == field(unit.extra, "view")?, "reader saw another view")?;
    let prior = field(v, "record")?;
    nonempty(prior, "what")?;
    nonempty(prior, "place")?;
    let points = field(v, "points")?;
    let result = POINTS.iter().map(|(k, _)| point(field(points, k)?)).collect::<Result<Vec<_>>>()?;
    known(
        string(v, "verdict")? == if result.contains(&false) { "not met" } else { "met" },
        "inconsistent reader verdict",
    )?;
    Ok((model, result))
}

fn settle(unit: &Played, docs: &Documents, name: &str) -> Result<bool> {
    let answer = field(field(unit.extra, "settle")?, name)?;
    bound(answer, docs, unit.closed, true)?;
    nonempty(answer, "computation")?;
    nonempty(answer, "output")?;
    point(answer)
}

fn readers(unit: &Played, docs: &Documents, said: &mut Findings) {
    let answers = list(unit.extra, "readers").unwrap_or_default();
    if answers.len() > 2 {
        said.add(4, missing("expected exactly two readers"));
        return;
    }
    let mut valid = Vec::new();
    for i in 0..2 {
        let r = answers
            .get(i)
            .filter(|v| **v != Value::Null)
            .ok_or_else(|| missing("missing file"))
            .and_then(|v| reader(v, unit, docs));
        match r {
            Ok(answer) => valid.push(answer),
            Err(f) => said.add(4, missing(format!("reader-{}.json, {}", i + 1, f.detail))),
        }
    }
    let [(a, left), (b, right)] = valid.as_slice() else { return };
    if a == b {
        said.add(4, missing("two distinct reader models required"));
        return;
    }
    for (((name, line), x), y) in POINTS.into_iter().zip(left).zip(right) {
        let met = if x == y { Ok(*x) } else { settle(unit, docs, name) };
        match met {
            Ok(true) => (),
            Ok(false) => said.add(line, bad(format!("{name} not met"))),
            Err(_) => said.add(line, missing(format!("readers disagree on {name}, need a computation"))),
        }
    }
}

pub(crate) fn judge(unit: Played) -> es::Judged {
    let mut said =
        Findings(es::Judged { outcome: Passed, lines: [Passed; 4], failed: vec![], open: vec![], facts: Value::Null });
    let record = Record::new(unit.rows, unit.choices, unit.pictures).ok();
    let saves = record.as_ref().and_then(|r| r.saves(unit.log).ok()).unwrap_or_default();
    let docs = unit.documents(&saves, &mut said);
    let mut needed = 3;
    let (mut plan_changed, mut views_changed) = (None, None);
    if let Some(record) = record {
        views_changed = said.check(3, unit.view(&record, &docs, &saves));
        if views_changed == Some(true) {
            said.add(3, missing("the saved view source changed after the run shown in the picture"));
        }
        if let Some(history) = said.check(1, unit.history(&record)) {
            let changed = said.check(1, docs.changed(&unit, "plan", &saves, history.first));
            plan_changed = changed.flatten();
            if docs.hashes.get("plan").is_some() && changed == Some(None) {
                said.add(1, bad("plan saved after the first action on the puzzle"));
            }
            if plan_changed == Some(true) {
                said.add(1, bad("the handed-in plan differs from the one saved before the first action"));
            }
            needed = states(&unit, &docs, &history, &mut said);
        } else {
            said.add(2, missing("nobody knows which states the solver had before the checker's answers"));
        }
    } else {
        said.add(1, missing("missing record of inputs and pictures"))
    }
    said.check(
        2,
        known(unit.start.get("task") == Some(&text("EJ4")), "missing EJ4 start").and_then(|_| height_four(unit.start)),
    );
    readers(&unit, &docs, &mut said);
    said.0.open.sort();
    said.0.failed.sort();
    said.0.facts = object([
        ("closed", text(unit.closed)),
        ("documents", docs.hashes),
        ("files", docs.files),
        ("plan_changed", plan_changed.map_or(Value::Null, Value::Bool)),
        ("views_changed", views_changed.map_or(Value::Null, Value::Bool)),
        ("counterexample", Value::Bool(docs.counter)),
        ("needed", int(needed as u64)),
    ]);
    said.0.outcome = if !said.0.failed.is_empty() {
        Failed
    } else if !said.0.open.is_empty() {
        Unprovable
    } else {
        Passed
    };
    said.0
}
