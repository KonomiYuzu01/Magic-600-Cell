//! What the judge hands out: the numbers behind its lines, one row for each commit, and the points that only a reader can judge, each
//! with what the record has for it. Names, digests and places alone, never a text of the solver's.
use super::*;

/// The name of a document in the folder `files` and what a seal has for it, by the digest of the name.
fn kept<'a>(seal: &'a Value, file: &str) -> Option<(&'a str, &'a Value)> {
    let files = seal.get("files")?.as_object()?.iter();
    files.filter_map(|(name, kept)| Some((name.strip_prefix("files/")?, name, kept)))
        .find(|(_, name, _)| sha256_hex(name.as_bytes()) == file).map(|(name, _, kept)| (name, kept))
}

/// `[size, digest]` of the document that a save wrote: that of the driver's next seal of the files, if no later save before it had
/// this name or one that nobody knows, and if it is the text that the program says it wrote.
pub(super) fn sealed(log: &[Value], saves: &[Save], save: &Save) -> Option<Value> {
    let file = save.file.as_ref().filter(|_| save.row > 0 && !save.copy)?;
    let seal = log.iter().find(|r| is(r, "sealed") && n(r, "n").is_ok_and(|at| at > save.row))?;
    let until = n(seal, "n").ok()?;
    let again = |other: &&Save| !other.copy && (other.launch, other.at) > (save.launch, save.at) && other.row < until
        && other.file.as_ref().is_none_or(|other| other == file);
    if saves.iter().any(|other| again(&other)) { return None }
    let (_, kept) = kept(seal, file)?;
    let same = |wrote: &String| kept.as_array().is_some_and(|of| of.get(1) == Some(&text(wrote)));
    save.wrote.as_ref().is_none_or(same).then(|| kept.clone())
}

/// The unit's own time in seconds at a row of the driver's log.
fn time(log: &[Value], row: u64) -> Value {
    log.get((row as usize).wrapping_sub(1)).and_then(|r| r.get("active")).cloned().unwrap_or(Value::Null)
}

fn maybe(v: Option<u64>) -> Value {
    v.map_or(Value::Null, int)
}

fn row_of(commit: &Commit) -> Option<u64> {
    n(commit.press.as_ref().ok()?.row, "row").ok()
}

fn counts(of: &BTreeMap<usize, u64>) -> Value {
    Value::Object(of.iter().map(|(orbit, count)| (orbit.to_string(), int(*count))).collect())
}

/// Active seconds exclude breaks. They measure the driver, never a person's reading and thinking.
/// A decision may answer any question. Only an explicit marker starts "what next".
pub(super) fn timeline(unit: &Unit, record: &Record, commits: &[Commit]) -> Vec<(&'static str, Value)> {
    let mut active = None;
    let mut clock = 0.;
    for row in unit.log {
        let Some(t) = row.get("active") else { continue };
        let Ok(seconds) = t.canonical().parse::<f64>() else { active = None; break };
        if !seconds.is_finite() || seconds < clock { active = None; break }
        clock = seconds;
        active = Some(t.clone());
    }
    let mut last = 0;
    let mut counts = Vec::new();
    for c in commits {
        let until = row_of(c);
        let end = c.sight.as_ref().and_then(|s| s.as_ref().ok())
            .and_then(|_| record.preview_input(c.act.as_ref().ok()?));
        let start = end.and_then(|to| unit.log.get(last..usize::try_from(to).ok()?)?
            .iter().rfind(|r| is(r,"what next"))).and_then(|r| n(r,"n").ok());
        counts.push(match (start,end) {
            (Some(a),Some(b)) if a<b => int(effort(unit.log,a,b)[1]),
            _ => Value::Null,
        });
        last = until.map_or(usize::MAX, |n| n as usize);
    }
    let events = unit.rows.iter().filter(|r| is(r,"previews") || is(r,"action")
        || is(r,"begin") && s(r,"work")==Ok("job")).map(|r| {
        let from = |k| r.get(k).cloned().unwrap_or(Value::Null);
        object([("launch",from("launch")),("at",from("at")),("kind",from("kind")),("id",from("id")),("order",from("order"))])
    });
    // The input clock includes waits. Count the text a person would have to type without copying it.
    let inputs = unit.log.iter().filter(|r| is(r,"input")).map(|r| {
        let field = |key| r.get("action").and_then(|a|a.get(key));
        let typed = field("text").and_then(Value::as_str).map(|t| t.chars().count() as u64);
        object([("row",maybe(n(r,"n").ok())),("active",r.get("active").cloned().unwrap_or(Value::Null)),
            ("do",field("do").cloned().unwrap_or(Value::Null)),("characters",maybe(typed))])
    });
    vec![("active_seconds",active.unwrap_or(Value::Null)), ("person_seconds",Value::Null),
        ("inputs",Value::Array(inputs.collect())),
        ("timeline",Value::Array(events.collect())),
        ("what_next", if counts.iter().all(|v| *v==Value::Null) {Value::Null} else {Value::Array(counts)})]
}

pub(super) fn numbers(commits: &[Commit], walk: Option<&Walk>, share: Option<&Share>) -> Vec<(&'static str, Value)> {
    let by = |maker: Maker| commits.iter().filter(|c| c.maker == maker).count() as u64;
    let works: Vec<(&Commit, &Work)> = commits.iter().filter_map(|c| Some((c, walk?.works.get(&c.number)?))).collect();
    let steps = works.iter().map(|(_, work)| work.factors.len()).sum::<usize>() as u64;
    let single = works.iter().flat_map(|(_, work)| &work.factors).filter(|orbits| !orbits.is_empty()).count() as u64;
    let scripts = works.iter().filter(|(c, _)| c.maker == Maker::Script).map(|(_, work)| sum(&work.home)).sum();
    let unseen = commits.iter().filter(|c| !matches!(c.sight, None | Some(Ok(_)))).count() as u64;
    let letters = commits.iter().filter_map(|c| word(c.entry).ok()).map(|word| word.len() as u64).sum();
    let percent = share.map(|share| (share.credits[0], share.credits[0] + share.hand[0])).filter(|of| of.1 > 0);
    let pair = |of: [u64; 2]| Value::Array(of.map(int).to_vec());
    let turned = [("macro", by(Maker::Macro)), ("other", by(Maker::Hand)), ("script", by(Maker::Script)), ("script_untied", by(Maker::Unsure))];
    vec![
        ("commit_count", int(commits.len() as u64)),
        ("commits_by", object(turned.map(|(name, count)| (name, int(count))))),
        ("commits_without_preview", int(commits.iter().filter(|c| c.sight.is_none()).count() as u64)),
        ("commits_without_proven_look", int(unseen)),
        ("credits", share.map_or(Value::Null, |share| pair(share.credits))),
        ("given_up", walk.map_or(Value::Null, |_| int((commits.len() - works.len()) as u64))),
        ("handwork", share.map_or(Value::Null, |share| pair([share.hand[1], share.hand[0]]))),
        ("home_by_scripts", walk.map_or(Value::Null, |_| int(scripts))),
        ("letters", int(letters)),
        ("orbits", walk.map_or(Value::Null, |walk| Value::Object(walk.orbits.iter().map(|(orbit, (all, right))|
            (orbit.to_string(), object([("pieces", int(*all)), ("right", int(*right))]))).collect()))),
        ("script_percent", maybe(percent.map(|(credits, all)| credits * 100 / all))),
        ("steps", int(steps)),
        ("steps_that_are_a_factor", int(single)),
    ]
}

pub(super) fn commits(unit: &Unit, commits: &[Commit], walk: Option<&Walk>) -> Value {
    let mut from = 0;
    let rows = commits.iter().map(|commit| {
        let row = row_of(commit);
        let effort = row.map(|row| effort(unit.log, std::mem::replace(&mut from, row), row));
        let origin = commit.entry.get("origin").cloned().unwrap_or(Value::Null);
        let made = unit.made.get(&commit.number);
        let entry = made.and_then(|made| program(made.block.as_deref()?)).and_then(|(producer, _)| producer.get("entry").cloned());
        let work = walk.and_then(|walk| walk.work(commit.number));
        let sight = commit.sight.as_ref().and_then(|sight| sight.as_ref().ok());
        object([
            ("active", row.map_or(Value::Null, |row| time(unit.log, row))),
            ("before", commit.entry.get("before").cloned().unwrap_or(Value::Null)),
            ("brought_home", maybe(work.map(|w| w.brought))),
            ("factor_steps", maybe(work.map(|w| w.factors.iter().filter(|s| !s.is_empty()).count() as u64))),
            ("credits", maybe(work.map(|work| work.credits.len() as u64))),
            ("decisions", maybe(effort.map(|effort| effort[0]))),
            ("entry", entry.unwrap_or(Value::Null)),
            ("factors", work.map_or(Value::Null, |work| Value::Array(work.factors.iter().map(|orbits| {
                Value::Array(orbits.iter().map(|&orbit| int(orbit as u64)).collect())
            }).collect()))),
            ("home", work.map_or(Value::Null, |work| counts(&work.home))),
            ("image", sight.map_or(Value::Null, |sight| sight.image.clone())),
            ("inputs", maybe(effort.map(|effort| effort[1]))),
            ("launch", maybe(commit.act.as_ref().ok().map(|act| act.launch))),
            ("letters", maybe(word(commit.entry).ok().map(|word| word.len() as u64))),
            ("locks", commit.entry.get("orbits").cloned().unwrap_or(Value::Null)),
            ("look", maybe(sight.map(|sight| sight.look))),
            ("moved", work.map_or(Value::Null, |work| counts(&work.moved))),
            ("number", int(commit.number)),
            ("origin", origin),
            ("preview", maybe(sight.map(|sight| sight.preview))),
            ("undone", walk.map_or(Value::Null, |walk| Value::Bool(walk.undone.contains_key(&commit.number)))),
        ])
    });
    Value::Array(rows.collect())
}

/// Every document that was saved, save by save. `sealed` is null where nobody can say which text that save wrote.
pub(super) fn documents(unit: &Unit, saves: &[Save], first: Option<(u64, u64)>, last: Option<(u64, u64)>) -> Value {
    let seals = || unit.log.iter().filter(|r| is(r, "sealed"));
    let name = |save: &Save| seals().find_map(|seal| kept(seal, save.file.as_ref()?)).map(|(name, _)| text(name));
    let rows = saves.iter().map(|save| {
        let place = (save.launch, save.at);
        object([
            ("active", time(unit.log, save.row)),
            ("after_last_commit", last.map_or(Value::Null, |last| Value::Bool(place > last))),
            ("before_first_action", first.map_or(Value::Null, |first| Value::Bool(place < first))),
            ("in_practice", Value::Bool(save.copy)),
            ("launch", int(save.launch)),
            ("name", name(save).unwrap_or(Value::Null)),
            ("sealed", sealed(unit.log, saves, save).unwrap_or(Value::Null)),
        ])
    });
    Value::Array(rows.collect())
}

fn passages(passed: &[Passage]) -> Value {
    let rows = passed.iter().map(|passage| object([
        ("begun_before", Value::Bool(passage.begun)),
        ("commit", int(passage.commit.number)),
        ("decisions", maybe(passage.effort.map(|effort| effort[0]))),
        ("inputs", maybe(passage.effort.map(|effort| effort[1]))),
        ("orbits", Value::Array(passage.orbits.iter().map(|&orbit| int(orbit as u64)).collect())),
    ]));
    Value::Array(rows.collect())
}

fn point(line: u64, name: &str, ask: &str, has: Value) -> Value {
    object([("ask", text(ask)), ("line", int(line)), ("name", text(name)), ("record", has)])
}

pub(super) fn points(unit: &Unit, record: &Record, commits: &[Commit], passed: &[Passage]) -> Value {
    let macros = unit.played().filter(|e| s(e, "row") == Ok("macro.save")).map(|e| e.get("number").cloned().unwrap_or(Value::Null));
    let mut tools: BTreeMap<&str, (BTreeSet<String>, BTreeSet<u64>)> = BTreeMap::new();
    for commit in commits.iter().filter(|c| c.maker == Maker::Script) {
        let tool = tools.entry(commit.entry.get("origin").and_then(|o| s(o, "document").ok()).unwrap_or("?")).or_default();
        let block = unit.made.get(&commit.number).and_then(|made| program(made.block.as_deref()?));
        tool.0.extend(block.and_then(|(producer, _)| Some(s(&producer, "entry").ok()?.to_owned())));
        tool.1.extend(commit.act.as_ref().ok().map(|act| act.launch));
    }
    let tools = Value::Object(tools.into_iter().map(|(name, (entries, launches))| (name.to_owned(), object([
        ("entries", Value::Array(entries.iter().map(|entry| text(entry)).collect())),
        ("launches", Value::Array(launches.into_iter().map(int).collect())),
    ]))).collect());
    let mut points = vec![
        point(1, "plan", "Which of `documents` with `before_first_action` is the plan, and does it compare at least three ways, with times, steps and what would prove the choice wrong?", Value::Null),
        point(4, "T1", "Does the tool show both buffers of the orbit, what stands in them and how it is turned?",
            text("`commits`: `before` is the exact state, `look` and `image` the picture that the solver had")),
        point(4, "T2", "Does the tool name every locked thing that a word would move, before the preview?",
            text("`commits`: `moved` counts the pieces that each word moved or turned, by orbit, and `locks` are the locked orbits")),
        point(4, "T3", "Does the tool keep the solver's macros for the orbit and find the ones that fit?",
            object([("macro_saves", Value::Array(macros.collect()))])),
        point(4, "T4", "Does the tool's test tell a star from 200 words, half of them near misses, without one error?",
            text("`documents`: the digest of the tool's text; the record has no such test")),
        point(4, "T5", "Does the tool join in at least four ways, each used in the solve?", object([("tools", tools.clone())])),
        point(4, "T6", "Does the tool show in Global and Local where a chosen piece is, goes and lies, at 50 previews?",
            object([("pictures", int(unit.pictures.len() as u64)), ("previews", int(record.previews()))])),
        point(4, "T7", "Is it one tool for all 35 orbits and every piece, right at 20 places in each?",
            text("`commits`: `home` counts the pieces that came home, by orbit; the record has no such trial")),
        point(4, "T8", "Is the tool opened by its name, does it live in the panels, and is it there after a restart?",
            object([("tools", tools)])),
        point(4, "automation", "Do the same ten pieces take at most a tenth of the time by hand?", object([("next_orbit", passages(passed))])),
        point(4, "convenience", "Do the seven thresholds of convenience hold over all commits?",
            text("`what_next` needs a driver marker. The other evidence is in `inputs`, `timeline` and `commits`.")),
        point(4, "report", "Which of `documents` with `after_last_commit` is the report, and does it compare the plan with what happened?", Value::Null),
    ];
    let direct: Vec<Value> = commits.iter().filter(|c| c.sight.is_none()).map(|c| int(c.number)).collect();
    if !direct.is_empty() {
        points.push(point(2, "turns", "These turns have no preview. Did each follow a picture of the state that it changed?", Value::Array(direct)));
    }
    Value::Array(points)
}

/// The points that stay open, in words, for the lines that the record did not fail.
pub(super) fn open(lines: &[Outcome; 4]) -> Vec<String> {
    let points = [(1, "whether the saved document compares three ways"),
        (4, "the tool (T1 to T8), automation, convenience, and whether the report compares the plan with what happened")];
    let left = points.into_iter().filter(|(line, _)| matches!(lines[line - 1], Passed | Unprovable));
    left.map(|(line, what)| format!("line {line}: a reader has to judge {what}")).collect()
}
