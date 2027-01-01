//! The oracle is chosen before editing. Raw defects test the seals; resealed
//! examples exercise the meaning of a row even if the producer wrote it that way.
use super::*;
use Expect::*;

const STREAM: &str = "record/stream.jsonl";
const CHOICES: &str = "record/choices.jsonl";
fn fields(r: &mut Value) -> Result<&mut BTreeMap<String, Value>> {
    if let Value::Object(m) = r {
        Ok(m)
    } else {
        Err(invalid())
    }
}
fn set(r: &mut Value, k: &str, v: Value) -> Result<()> {
    fields(r)?.insert(k.into(), v);
    Ok(())
}
fn sub<'a>(r: &'a mut Value, k: &str) -> Result<&'a mut Value> {
    fields(r)?.get_mut(k).ok_or_else(invalid)
}
fn array<'a>(r: &'a mut Value, k: &str) -> Result<&'a mut Vec<Value>> {
    if let Value::Array(a) = sub(r, k)? {
        Ok(a)
    } else {
        Err(invalid())
    }
}
fn line(r: &Value) -> Vec<u8> {
    (r.canonical() + "\n").into_bytes()
}
fn rows(bytes: &[u8]) -> Result<Vec<Value>> {
    bytes.split_inclusive(|&b| b == b'\n').map(parse).collect()
}
fn replace(name: &Path, bytes: Vec<u8>) -> Change {
    (name.into(), Some(bytes))
}
fn seal(bytes: &[u8]) -> Value {
    Value::Array(vec![int(bytes.len()), text(&sha256_hex(bytes))])
}

struct Log {
    parts: Vec<(PathBuf, usize)>,
    rows: Vec<Value>,
    handoff: Option<Value>,
}

// Rechaining a neutral pause changes the hash of the closing row. In the scratch
// copy update only existing links to that same file list, never a reader's finding.
fn relink(v: &mut Value, old: &Value, new: &Value) {
    match v {
        Value::Object(obj) => {
            for (key, value) in obj {
                if key == "closed" && value == old {
                    *value = new.clone()
                } else {
                    relink(value, old, new);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| relink(item, old, new)),
        _ => {}
    }
}
impl Log {
    fn read(files: &Files, ev: &Path) -> Result<Self> {
        let handoff = parse(&files[Path::new("handoff.json")]).ok().filter(|v| v.get("ej").is_some());
        let mut log = Self { parts: vec![], rows: vec![], handoff };
        for i in 1.. {
            let path = ev.join(format!("log-{i}.jsonl"));
            let Some(data) = files.get(&path) else { break };
            log.rows.extend(rows(data)?);
            log.parts.push((path, log.rows.len()));
        }
        if log.parts.is_empty() {
            return Err(invalid());
        }
        Ok(log)
    }

    // Keep the first n-1 file boundaries. A resumed record can have several kept prefixes.
    fn edit(&self, edit: impl FnOnce(&mut Vec<Value>) -> Result<()>) -> Result<Vec<Change>> {
        let mut rows = self.rows.clone();
        edit(&mut rows)?;
        let mut changes = vec![];
        let mut previous = String::new();
        let mut from = 0;
        for (i, (path, end)) in self.parts.iter().enumerate() {
            let until = if i + 1 == self.parts.len() { rows.len() } else { *end };
            let mut data = vec![];
            for (index, r) in rows[from..until].iter_mut().enumerate() {
                set(r, "n", int(from + index + 1))?;
                set(r, "before", text(&previous))?;
                let bytes = line(r);
                previous = sha256_hex(&bytes);
                data.extend(bytes);
            }
            changes.push(replace(path, data));
            from = until;
        }
        if let Some(mut handoff) = self.handoff.clone() {
            let close = |rows: &[Value]| rows.iter().rfind(|r| is(r, "sealed")).cloned().ok_or_else(invalid);
            let (old, new) = (close(&self.rows)?, close(&rows)?);
            if old != new && old.get("files") == new.get("files") {
                let digest = |r: Value| text(&sha256_hex(r.canonical().as_bytes()));
                relink(sub(&mut handoff, "ej")?, &digest(old), &digest(new));
                changes.push(replace(Path::new("handoff.json"), line(&handoff)));
            }
        }
        Ok(changes)
    }

    fn private(&self, modifications: Vec<(&str, &Path, Vec<u8>)>) -> Result<Vec<Change>> {
        self.with_resume(modifications, false)
    }
    fn with_resume(&self, modifications: Vec<(&str, &Path, Vec<u8>)>, resume: bool) -> Result<Vec<Change>> {
        let mut changes = self.edit(|rows| {
            let kept = rows.iter_mut().rfind(|r| is(r, "record") && s(r, "state") == Some("kept")).ok_or_else(invalid)?;
            for (key, _, bytes) in &modifications {
                set(sub(kept, "files")?, key, seal(bytes))?;
            }
            if resume {
                let at = rows.iter().rposition(|r| is(r, "end")).ok_or_else(invalid)?;
                let mut began = rows[..at].iter().rfind(|r| is(r, "began")).ok_or_else(invalid)?.clone();
                if let Some(active) = rows[at].get("active") {
                    set(&mut began, "active", active.clone())?;
                }
                rows.splice(
                    at..at,
                    [
                        object([("kind", text("end")), ("class", text("paused"))]),
                        object([("kind", text("closed")), ("code", int(0)), ("ended", Value::Bool(false))]),
                        began,
                        object([("kind", text("opening"))]),
                        object([("kind", text("opened"))]),
                    ],
                );
            }
            Ok(())
        })?;
        changes.extend(modifications.into_iter().map(|(_, path, bytes)| replace(path, bytes)));
        Ok(changes)
    }
}

// Append to a verified chain without reserialising any earlier row.
fn append(bytes: &mut Vec<u8>, bodies: &[Value]) -> Result<(usize, String)> {
    let mut n = bytes.iter().filter(|&&b| b == b'\n').count();
    let mut last = sha256_hex(bytes.strip_suffix(b"\n").and_then(|b| b.rsplit(|&x| x == b'\n').next()).ok_or_else(invalid)?);
    for body in bodies {
        let row = object([("body", body.clone()), ("n", int(n)), ("prev", text(&last))]);
        let data = line(&row);
        last = sha256_hex(&data[..data.len() - 1]);
        bytes.extend(data);
        n += 1;
    }
    Ok((n - 1, last))
}

fn launch(log: &Log, files: &Files, path: &Path, case: &str) -> Result<Vec<Change>> {
    let mut ends = parse(&files[path])?;
    let launches = array(&mut ends, "launches")?;
    let id = launches.len() + 1;
    let nonce = text(&sha256_hex(format!("drill/{id}").as_bytes()));
    let row = |from: &str, kind: &str, seq: usize, at: usize| {
        object([("launch", int(id)), ("from", text(from)), ("kind", text(kind)), ("seq", int(seq)), ("at", int(at))])
    };
    let mut first = row("driver", "launch", 1, 1);
    set(&mut first, "nonce", nonce.clone())?;
    let mut bodies = vec![first];
    let mut copies = vec![];
    let work = object([("dispatch", int(0)), ("job", int(0)), ("research", int(0))]);
    if matches!(case, "refusal" | "missing outcome") {
        let copy = int((id << 32) | 1);
        let mut announce = row("host", "copy", 1, 2);
        set(&mut announce, "id", copy.clone())?;
        bodies.push(announce);
        if case == "refusal" {
            let mut outcome = row("host", "outcome", 2, 3);
            set(&mut outcome, "id", copy.clone())?;
            set(&mut outcome, "fate", text("refused"))?;
            set(&mut outcome, "code", int(0))?;
            bodies.push(outcome);
        }
        copies.push(object([("launch", copy), ("last", text("")), ("rows", int(0)), ("works", work.clone())]));
    }
    if case == "unknown host" {
        bodies.push(row("host", "unfamiliar", 1, 2));
    }
    if case == "theme" {
        let mut theme = row("host", "overlay", 1, 2);
        for (k, v) in [("state", text(&sha256_hex(b"theme"))), ("last", text(&"0".repeat(64))), ("look", int(0)), ("rows", int(0))]
        {
            set(&mut theme, k, v)?
        }
        bodies.push(theme);
    }
    if case == "tooltip" || case == "refused key" {
        let mut press = row("host", "press", 1, 2);
        set(&mut press, "id", int(1))?;
        bodies.push(press);
        let mut notice = row("host", if case == "tooltip" { "help" } else { "refused" }, 2, 3);
        set(&mut notice, "press", int(1))?;
        if case == "tooltip" {
            set(&mut notice, "row", text(&sha256_hex(b"help")))?;
        } else {
            for (k, v) in
                [("command", text(&sha256_hex(b"refused"))), ("id", int(0)), ("work", text("dispatch")), ("actions", int(0))]
            {
                set(&mut notice, k, v)?;
            }
        }
        bodies.push(notice);
    }
    let mut stop = row("host", "stop", bodies.len(), 4);
    set(&mut stop, "lost", int(0))?;
    let mut exit = row("driver", "exit", 2, if case == "clock" { 0 } else { 5 });
    set(&mut exit, "code", int(0))?;
    let head = |r: &Value| {
        object([("rows", r.get("seq").cloned().unwrap_or(Value::Null)), ("last", text(&sha256_hex(r.canonical().as_bytes())))])
    };
    let producers = object([("driver", head(&exit)), ("host", head(&stop))]);
    bodies.extend([stop, exit]);
    let mut stream = files[Path::new(STREAM)].clone();
    let (n, last) = append(&mut stream, &bodies)?;
    launches.push(object([
        ("nonce", nonce),
        ("exit", int(0)),
        ("rows", int(n)),
        ("last", text(&last)),
        ("producers", producers),
        ("works", work),
        ("copies", Value::Array(copies)),
    ]));
    log.with_resume(vec![("stream", Path::new(STREAM), stream), ("ends", path, line(&ends))], case == "pause and resume")
}

fn damage(r: &mut Run, files: &Files, name: &Path, data: &[u8], kinds: &mut BTreeSet<String>) -> Result<()> {
    let journal = name.ends_with("journal");
    let private = name == Path::new(STREAM) || name == Path::new(CHOICES);
    let prefix = if journal {
        "journal"
    } else if name.ends_with("notes") {
        "notes"
    } else if name == Path::new(STREAM) {
        "stream"
    } else if private {
        "choices"
    } else {
        "log"
    };
    let mut at = 0;
    let mut ranges = Vec::new();
    while at < data.len() {
        let rest = &data[at..];
        let len = if journal {
            let bytes = rest.get(..4).ok_or_else(invalid)?.try_into().map_err(|_| invalid())?;
            u32::from_le_bytes(bytes) as usize + 40
        } else {
            rest.iter().position(|&b| b == b'\n').map_or(rest.len(), |n| n + 1)
        };
        let bytes = rest.get(..len).ok_or_else(invalid)?;
        let parsed = parse(if journal { &bytes[8..len - 32] } else { bytes });
        if prefix == "notes" && (bytes.iter().all(u8::is_ascii_whitespace) || parsed.is_err() && !bytes.ends_with(b"\n")) {
            println!("unobservable blank or unfinished note provides no attribution");
            ranges.push(at..at + len);
            at += len;
            continue;
        }
        let mut row = parsed?;
        let body = if private && at != 0 { sub(&mut row, "body")? } else { &mut row };
        let kind = if journal {
            body.get("transaction").and_then(|t| s(t, "kind")).or_else(|| s(body, "record"))
        } else if prefix == "notes" {
            body.get("origin").and_then(|o| s(o, "kind")).or(Some("null"))
        } else {
            s(body, "kind")
        }
        .unwrap_or("header");
        let key = format!("{prefix}.{kind}");
        if kinds.insert(key.clone()) {
            let field = if private && at == 0 {
                "format"
            } else if journal {
                "record"
            } else if prefix == "notes" {
                "origin"
            } else if prefix == "log" && is(body, "result") {
                "unit"
            } else {
                [
                    "state", "frame", "order", "command", "fate", "press", "id", "row", "action", "files", "nonce", "code", "lost",
                    "at", "n",
                ]
                .into_iter()
                .find(|k| body.get(k).is_some())
                .unwrap_or("kind")
            };
            set(body, field, text("changed"))?;
            let changed = if journal { c600_session::journal::frame(row.canonical().as_bytes()) } else { line(&row) };
            r.case(files, "field", Damaged, &key, || {
                let mut edited = data.to_vec();
                edited.splice(at..at + len, changed);
                Ok(vec![replace(name, edited)])
            })?;
        }
        ranges.push(at..at + len);
        at += len;
    }
    if ranges.is_empty() {
        return Ok(());
    }
    // Four independent physical defects per record file. The last log row has no successor,
    // so only dropping it (absence of the result), not arbitrary edits to its text, is probative.
    let i = ranges.len() / 2;
    for group in ["drop", "double", "swap", "cut"] {
        if group == "swap" && ranges.len() < 2 {
            continue;
        }
        r.case(files, group, Damaged, "", || {
            let mut bytes = data.to_vec();
            let range = ranges[i].clone();
            match group {
                "drop" => {
                    bytes.drain(range);
                }
                "double" => {
                    bytes.splice(range.start..range.start, data[range].iter().copied());
                }
                "swap" => bytes[ranges[i - 1].start..range.end].rotate_right(range.len()),
                _ => bytes.truncate(range.start + range.len() / 2),
            }
            Ok(vec![replace(name, bytes)])
        })?;
    }
    Ok(())
}

/// What one more help, on another control than the one that M11 names, does to its first line. A record of a program that wrote no row
/// for a help says nothing about that line, and with one row it does. Where the line is open for another reason it stays open, and where
/// the record is cut no line is judged.
fn helped(base: &Value, start: &Value, stream: &[Value]) -> Expect {
    let told = stream.iter().any(|r| r.get("body").is_some_and(|body| is(body, "help")));
    let named = start.get("operands").and_then(|o| s(o, "control"));
    let open = s(base, "task") == Some("M11") && lines(base).first() == Some(&"Unprovable");
    if open && !told && named.is_some_and(|control| control != "help") { Line(1, "Failed") } else { Same }
}

pub(super) fn exercise(r: &mut Run, files: &Files, other: Option<[Vec<u8>; 2]>) -> Result<()> {
    let ev =
        if files.contains_key(Path::new("unit/evidence/log-1.jsonl")) { Path::new("unit/evidence") } else { Path::new("unit") };
    let log = Log::read(files, ev)?;
    let ends = ev.join("ends-1.json");
    let stream = Path::new(STREAM);
    let choices = Path::new(CHOICES);
    let sealed =
        log.rows.iter().rfind(|r| is(r, "sealed")).and_then(|r| r.get("files")).and_then(Value::as_object).ok_or_else(invalid)?;
    let frames: BTreeSet<_> = log
        .rows
        .iter()
        .filter(|r| is(r, "seen"))
        .filter_map(|r| s(r, "frame"))
        .map(|sha| ev.join(format!("frames/{sha}.png")))
        .collect();
    let mut kinds = BTreeSet::new();
    let needs_channel = s(&r.base, "channel") == Some("script")
        && log.rows.iter().find(|r| is(r, "began")).and_then(|r| r.get("pins")).and_then(|p| s(p, "channel")).is_none();
    let mut incidental = 0;
    for (name, data) in files {
        let log_part = log.parts.iter().any(|(p, _)| p == name);
        let solve = name.starts_with("world") && (name.ends_with("journal") || name.ends_with("notes"));
        let object_file = name.starts_with("world") && name.components().any(|part| part.as_os_str() == "objects");
        let listed = name.strip_prefix("world").is_ok_and(|p| sealed.contains_key(&p.to_string_lossy().replace('\\', "/")));
        let required = log_part
            || name == &ends
            || name == stream
            || name == choices
            || solve
            || listed
            || name == Path::new("start.json")
            || name == Path::new("handoff.json")
            || name == Path::new("unit/unit.json") && needs_channel
            || name.starts_with("start") && s(&r.base, "task") == Some("M10")
            || frames.contains(name)
            || object_file;
        if !required {
            incidental += 1;
            println!("unobservable cases={}-{} file supplies no evidence to this judge", r.total + 1, r.total + 3);
        }
        for group in ["empty", "short", "absent"] {
            let identical = data.is_empty() && group != "absent";
            let want = if identical {
                Same
            } else if name.starts_with("start") && s(&r.base, "task") == Some("M10") {
                Line(4, "Unprovable")
            } else if object_file && !listed && group == "absent" && s(&r.base, "task") == Some("M9") {
                // Session objects also live under objects/. Only research reports and answers are JSON.
                let value = parse(data).unwrap_or(Value::Null);
                if let Some(payload) = value.get("payload").filter(|p| p.get("reports").is_some() || p.get("answer").is_some()) {
                    Line(if payload.get("reports").is_some() { 2 } else { 3 }, "Unprovable")
                } else {
                    Damaged
                }
            } else if !required {
                Same
            } else {
                Damaged
            };
            r.case(files, group, want, "", || {
                let content = match group {
                    "empty" => Some(vec![]),
                    "short" => Some(data[..data.len() / 2].to_vec()),
                    _ => None,
                };
                Ok(vec![(name.clone(), content)])
            })?;
        }
        if log_part || name == stream || name == choices || solve {
            damage(r, files, name, data, &mut kinds)?;
        }
    }
    if incidental > 0 {
        println!("unchanged ancillary files={incidental} outside the evidence read for this verdict");
    }
    let help = helped(&r.base, &parse(&files[Path::new("start.json")])?, &rows(&files[stream])?);
    for (case, want) in [
        ("restart", Same),
        ("refusal", Same),
        ("missing outcome", Missing),
        ("clock", Failed),
        ("unknown host", Missing),
        ("pause and resume", Same),
        ("refused key", Same),
        ("theme", Same),
        ("tooltip", help),
    ] {
        r.case(files, case, want, "", || launch(&log, files, &ends, case))?;
    }
    r.case(files, "unknown choice", Missing, "", || {
        let mut bytes = files[choices].clone();
        append(&mut bytes, &[object([("kind", text("unfamiliar"))])])?;
        log.private(vec![("choices", choices, bytes)])
    })?;
    if let Some([other_stream, other_choices]) = other {
        r.case(files, "foreign pair", Damaged, "", || {
            log.private(vec![("stream", stream, other_stream), ("choices", choices, other_choices)])
        })?;
    } else {
        r.omit("foreign pair", "--other OTHER_RECORD_DIR");
    }
    r.case(files, "unknown log annotation", Same, "", || {
        log.edit(|rows| {
            let last = rows.pop().ok_or_else(invalid)?;
            rows.push(object([("kind", text("unfamiliar"))]));
            rows.push(last);
            Ok(())
        })
    })?;
    if s(&r.base, "verdict") == Some("Passed") {
        let task = s(&r.base, "task").unwrap_or_default().to_owned();
        if matches!(task.as_str(), "M5" | "M9") {
            let i = 5;
            r.case(files, "missing finish statement", Line(i, "Unprovable"), "", || {
                let path = Path::new("handoff.json");
                let mut handoff = parse(&files[path])?;
                set(&mut handoff, "statement", Value::Null)?;
                Ok(vec![replace(path, line(&handoff))])
            })?;
            r.case(files, "wrong finish statement", Line(i, "Failed"), "", || {
                let path = Path::new("handoff.json");
                let mut handoff = parse(&files[path])?;
                for item in array(&mut handoff, "statement")? {
                    set(item, "verdict", text("said otherwise"))?;
                }
                Ok(vec![replace(path, line(&handoff))])
            })?;
        }
        if task == "M1" {
            r.case(files, "motion instead of a key", TaskOpen, "", || {
                log.edit(|rows| {
                    for input in rows.iter_mut().filter(|v| is(v, "input")) {
                        set(sub(input, "action")?, "do", text("move"))?;
                    }
                    Ok(())
                })
            })?;
        }
    }
    let known = concat!(
        "past state decision rows events actions press pressed dispatch refused previews look handed done frame ",
        "delivery launch exit opening closing begin action end copy outcome ropen rclose rbegin rfile rend rread rrefused ",
        "overlay counted checked saved located help view density stop"
    );
    for (file, list) in [
        ("stream", known),
        ("choices", "look delivery decision press pressed dropped"),
        ("log", "began record input seen sealed end result decision opening opened closed let_go told became exit refused"),
        ("journal", "genesis command_epoch commit undo redo crossing exit jumble_move jumble_word"),
        ("notes", "null direct macro part scramble script workspace"),
    ] {
        let missed: Vec<_> = list.split_whitespace().filter(|k| !r.touched.contains(&format!("{file}.{k}"))).collect();
        println!("untouched {file} {}", missed.join(" "));
    }
    let missed = kinds.difference(&r.touched).count();
    println!("observed kinds untouched by this shard={missed}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_more_help_answers_the_first_line_of_m11_only_where_none_was_told() {
        let base = |lines: &[&str]| object([("lines", Value::Array(lines.iter().map(|l| text(l)).collect())), ("task", text("M11"))]);
        let start = |operands: Value| object([("operands", operands)]);
        let named = start(object([("control", text("work.menu"))]));
        let row = |kind: &str| object([("body", object([("kind", text(kind))])), ("n", int(1))]);
        let same = |found: Expect| matches!(found, Same);
        assert!(matches!(helped(&base(&["Unprovable"]), &named, &[row("press")]), Line(1, "Failed")));
        // The line is open since nobody knows whose press the help had.
        assert!(same(helped(&base(&["Unprovable"]), &named, &[row("press"), row("help")])));
        // It is open since the start facts name no control.
        assert!(same(helped(&base(&["Unprovable"]), &start(object([])), &[row("press")])));
        // It has its answer, or no line was judged.
        assert!(same(helped(&base(&["Passed"]), &named, &[row("press")])));
        assert!(same(helped(&base(&[]), &named, &[row("press")])));
    }
}
