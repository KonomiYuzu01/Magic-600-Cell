//! Whole-unit judge: joins driver evidence, start facts, private record, matched pictures, replay and task judge.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub struct UnitOptions<'a> {
    pub handoff: Option<&'a Path>,
    pub world: Option<&'a Path>,
    pub record: Option<&'a Path>,
}

struct Verdict {
    unit: Option<String>,
    task: Option<String>,
    verdict: &'static str,
    general: &'static str,
    task_judge: &'static str,
    lines: Vec<Value>,
    reasons: Vec<String>,
    missing: Vec<String>,
    statement: Value,
}

impl Verdict {
    fn exit(&self) -> u8 {
        match self.verdict { "Passed" => 0, "Failed" => 2, _ => 4 }
    }
    fn to_json(&self) -> Value {
        object([
            ("format", text("c600-k2-unit-1")),
            ("unit", self.unit.as_deref().map_or(Value::Null, text)),
            ("task", self.task.as_deref().map_or(Value::Null, text)),
            ("verdict", text(self.verdict)),
            ("general", text(self.general)),
            ("task_judge", text(self.task_judge)),
            ("lines", Value::Array(self.lines.clone())),
            ("reasons", Value::Array(self.reasons.iter().map(|s| text(s)).collect())),
            ("missing", Value::Array(self.missing.iter().map(|s| text(s)).collect())),
            ("statement", self.statement.clone()),
        ])
    }
}

fn label(o: m1::Outcome) -> &'static str {
    match o { m1::Outcome::Passed => "Passed", m1::Outcome::Unprovable => "Unprovable", _ => "Failed" }
}

fn read_capped(path: &Path, limit: u64, what: &str) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => missing(format!("missing {what}")),
        k => missing(format!("cannot read {what} ({k:?})")),
    })?;
    let mut data = Vec::new();
    file.take(limit + 1).read_to_end(&mut data)?;
    ensure(data.len() as u64 <= limit, &format!("{what} exceeds size limit"))?;
    Ok(data)
}

fn read_json(path: &Path, limit: u64, what: &str) -> Result<Value> {
    let val = json::parse(&read_capped(path, limit, what)?).map_err(|_| bad(format!("invalid JSON in {what}")))?;
    ensure(val.as_object().is_some(), &format!("{what} must be a JSON object"))?;
    Ok(val)
}

fn read_chain(bytes: &[u8], expected_fmt: &str, what: &str) -> Result<(Value, Vec<Value>)> {
    ensure(!bytes.is_empty() && bytes.last() == Some(&b'\n'), &format!("{what} is empty or cut off"))?;
    let mut lines = bytes[..bytes.len() - 1].split(|&b| b == b'\n');
    let first = lines.next().ok_or_else(|| bad(format!("{what} has no header")))?;
    ensure(first.len() < 4096, &format!("{what} header exceeds line limit"))?;
    let header = json::parse(first).map_err(|_| bad(format!("invalid header JSON in {what}")))?;
    ensure(header.canonical().as_bytes() == first && string(&header, "format").ok() == Some(expected_fmt),
        &format!("invalid or non-canonical header in {what}"))?;
    let (mut prev, mut bodies) = (sha256_hex(first), Vec::new());
    for (idx, line) in lines.enumerate() {
        ensure(line.len() < 4096, &format!("{what} line exceeds limit"))?;
        let row = json::parse(line).map_err(|_| bad(format!("invalid row JSON in {what}")))?;
        ensure(row.canonical().as_bytes() == line && row.as_object().is_some_and(|m| m.len() == 3)
            && nat(&row, "n")? == idx as u64 + 1 && string(&row, "prev")? == prev,
            &format!("broken hash chain in {what}"))?;
        let body = field(&row, "body")?;
        ensure(body.as_object().is_some(), &format!("invalid body in {what}"))?;
        prev = sha256_hex(line);
        bodies.push(body.clone());
    }
    Ok((header, bodies))
}

fn read_log(ev_dir: &Path) -> Result<Vec<Value>> {
    if !ev_dir.join("log-1.jsonl").is_file() { return Err(missing("missing evidence log")); }
    let (mut rows, mut before) = (Vec::new(), String::new());
    for k in 1u64.. {
        let path = ev_dir.join(format!("log-{k}.jsonl"));
        if !path.is_file() { break; }
        let data = read_capped(&path, 64 << 20, "evidence log")?;
        ensure(!data.is_empty() && data.last() == Some(&b'\n'), "evidence log has a cut line")?;
        for raw in data[..data.len() - 1].split(|&b| b == b'\n') {
            let row = json::parse(raw).map_err(|_| bad("damaged JSON in evidence log"))?;
            let torn_ok = row.get("torn").is_none_or(|t| t.as_array().is_some_and(|a| a.is_empty()));
            ensure(string(&row, "before")? == before && nat(&row, "n")? == rows.len() as u64 + 1 && torn_ok,
                "broken hash chain in evidence log")?;
            let mut h = Sha256::new();
            h.update(raw);
            h.update(b"\n");
            before = hex(&h.finish());
            rows.push(row);
        }
    }
    Ok(rows)
}

fn safe_rel(rel: &str) -> Result<&Path> {
    let p = Path::new(rel);
    ensure(!rel.is_empty() && !p.is_absolute() && !rel.contains(':') && !rel.starts_with(['/', '\\'])
        && p.components().all(|c| matches!(c, std::path::Component::Normal(_))), "invalid relative solve path")?;
    Ok(p)
}

fn check_seal(bytes: &[u8], seal: &Value, name: &str) -> Result<()> {
    let arr = seal.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(format!("invalid file seal for {name}")))?;
    let len = arr[0].as_i64().and_then(|n| u64::try_from(n).ok()).ok_or_else(|| bad(format!("invalid size seal for {name}")))?;
    let sha = arr[1].as_str().filter(|s| digest(s)).ok_or_else(|| bad(format!("invalid digest seal for {name}")))?;
    ensure(bytes.len() as u64 == len && sha256_hex(bytes) == sha, &format!("{name} is damaged, cut, or altered"))
}

fn check_imported(report: &Value) -> Result<()> {
    let entries = field(report, "entries")?.as_array().ok_or_else(|| bad("invalid replay entries"))?;
    let rows: Vec<&Value> = entries.iter().filter(|e| e.get("row").is_some()).collect();
    if rows.len() as u64 != nat(report, "actions")? { return Err(missing("replay report does not cover all actions")); }
    let mut logs = BTreeSet::new();
    for r in &rows {
        match r.get("import") {
            Some(Value::Null) => {}
            Some(Value::String(s)) if s == "whole" || s == "parts" => {}
            _ => return Err(missing("replay report lacks import attribution")),
        }
        if string(r, "row")? == "file.log.import" { logs.insert(nat(r, "number")?); }
    }
    for r in &rows {
        let num = nat(r, "number")?;
        let back = matches!(string(r, "row")?, "session.undo" | "session.redo")
            && r.get("target").and_then(Value::as_i64).and_then(|t| u64::try_from(t).ok()).is_some_and(|t| logs.contains(&t));
        ensure(r.get("import") == Some(&Value::Null) || logs.contains(&num) || back, "unit used an imported macro")?;
    }
    Ok(())
}

fn prefix_map(bytes: &[u8]) -> Result<BTreeMap<(u64, String), u64>> {
    let (mut map, mut at, mut count, mut hasher) = (BTreeMap::from([((0u64, sha256_hex(b"")), 0u64)]), 0usize, 0u64, Sha256::new());
    while bytes.len() >= at + 40 {
        let (n, c) = (u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()), u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()));
        ensure(n ^ c == u32::MAX, "damaged journal frame length")?;
        let end = at.checked_add(40).and_then(|v| v.checked_add(n as usize)).ok_or_else(|| bad("journal frame overflow"))?;
        ensure(end <= bytes.len(), "cut journal frame")?;
        hasher.update(&bytes[at..end]);
        count += 1;
        map.insert((end as u64, hex(&hasher.clone().finish())), count);
        at = end;
    }
    ensure(at == bytes.len(), "trailing bytes in journal")?;
    Ok(map)
}

fn general_commits(report: &Value, rows: &[Value], choices: &[Value], prepared: u64) -> m1::Outcome {
    use m1::Outcome::*;
    let Some(entries) = report.get("entries").and_then(Value::as_array) else { return Unprovable };
    fn kind(r: &Value) -> Option<&str> { string(r, "kind").ok() }
    if rows.iter().any(|r| kind(r) == Some("end") && string(r, "fate").ok() == Some("unknown_outcome")
        || kind(r) == Some("exit") && nat(r, "code").ok() != Some(0)
        || kind(r) == Some("stop") && nat(r, "lost").ok() != Some(0))
        || choices.iter().any(|r| matches!(string(r, "outcome").ok(), Some("unknown" | "unknown_outcome")))
    { return Unprovable; }
    if rows.iter().any(|r| kind(r) == Some("refused") && nat(r, "actions").ok() != Some(0)) { return Failed; }
    let (mut used, mut rollback) = (BTreeSet::new(), None::<(String, u64)>);
    for e in entries.iter().filter(|e| nat(e, "number").is_ok_and(|num| num > prepared)) {
        let (Ok(order), Ok(row_id), Ok(epoch)) = (nat(e, "number"), string(e, "row"), nat(e, "epoch")) else { return Unprovable };
        if string(e, "caller").ok() != Some("shell") { return Failed; }
        let Some(open) = rows.iter().find(|r| kind(r) == Some("opening") && nat(r, "epoch").ok() == Some(epoch)) else { return Unprovable };
        let Ok(launch) = nat(open, "launch") else { return Unprovable };
        let lr: Vec<&Value> = rows.iter().filter(|r| nat(r, "launch").ok() == Some(launch)).collect();
        let Some(act) = lr.iter().copied().find(|r| kind(r) == Some("action") && nat(r, "order").ok() == Some(order)) else { return Unprovable };
        if act.get("state") != e.get("after") { return Failed; }
        if e.get("before") == e.get("after") && !matches!(kind(e), Some("turn"|"word"|"undo"|"redo"|"partial_undo"|"rollback_step"|"jumble_on"|"jumble_off"|"protection"|"layout_change")) { continue; }
        let by_id = (string(act, "work").ok() == Some("dispatch")).then(|| lr.iter().copied().find(|d| kind(d) == Some("dispatch") && d.get("id") == act.get("id"))).flatten();
        let by_cmd = lr.iter().copied().find(|b| kind(b) == Some("begin") && b.get("work") == act.get("work") && b.get("id") == act.get("id"))
            .and_then(|b| lr.iter().copied().find(|d| kind(d) == Some("begin") && string(d, "work").ok() == Some("dispatch") && d.get("command") == b.get("command")))
            .and_then(|b| lr.iter().copied().find(|d| kind(d) == Some("dispatch") && d.get("id") == b.get("id")));
        let Some(route) = by_id.or(by_cmd) else { return Unprovable };
        if string(route, "row").ok() != Some(&sha256_hex(row_id.as_bytes())) { return Failed; }
        if let Some(g) = e.get("rollback").and_then(|r| r.get("gesture")).and_then(Value::as_str) {
            let key = (g.to_owned(), nat(route, "id").unwrap_or(0));
            if rollback.as_ref() == Some(&key) { continue; }
            rollback = Some(key);
        }
        let ticket = nat(route, "events").unwrap_or(0);
        let pid = if ticket == 0 { nat(route, "press").unwrap_or(0) } else {
            lr.iter().copied().find(|r| kind(r) == Some("pressed") && nat(r, "id").ok() == Some(ticket)).and_then(|r| nat(r, "press").ok()).unwrap_or(0)
        };
        if pid == 0 || !used.insert((launch, pid)) { return Failed; }
        if !lr.iter().any(|r| kind(r) == Some("press") && nat(r, "id").ok() == Some(pid)) { return Unprovable; }
    }
    Passed
}

fn evaluate(unit_folder: &Path, start_path: &Path, opts: &UnitOptions<'_>, scratch: &Path) -> Verdict {
    let mut v = Verdict {
        unit: None, task: None, verdict: "Unprovable", general: "Unprovable", task_judge: "none",
        lines: vec![], reasons: vec![], missing: vec![], statement: Value::Null,
    };
    let run = |v: &mut Verdict| -> Result<()> {
        let start = read_json(start_path, 1 << 20, "start facts")?;
        ensure(string(&start, "format")? == "m600-k2-fixture/1", "unknown start facts format")?;
        let (start_task, start_digest) = (string(&start, "task")?.to_owned(), required(&start, "state_digest")?.clone());
        let (start_files, prepared) = (string(&start, "files_digest")?, nat(&start, "history")?);
        ensure(start_digest.as_str().is_some_and(digest) && digest(start_files), "invalid start digests")?;
        v.task = Some(start_task.clone());

        let ev_dir = if unit_folder.join("evidence/log-1.jsonl").is_file() { unit_folder.join("evidence") } else { unit_folder.to_path_buf() };
        let log = read_log(&ev_dir)?;
        let began = log.iter().find(|r| string(r, "kind").ok() == Some("began")).ok_or_else(|| missing("missing began row"))?;
        let (unit_name, prog) = (string(field(began, "pins")?, "unit")?.to_owned(), string(field(began, "pins")?, "program")?);
        v.unit = Some(unit_name.clone());
        let parts: Vec<&str> = unit_name.split('/').collect();
        ensure(parts.len() == 3 && !parts[0].is_empty() && !parts[2].is_empty(), "invalid unit name")?;
        let task = parts[1].to_owned();
        ensure(task == start_task || (task == "EJ" && start_task.starts_with("EJ")), "unit task disagrees with start facts")?;
        v.task = Some(task.clone());
        if let Some(ru) = log.iter().rev().find(|r| string(r, "kind").ok() == Some("result")).and_then(|r| r.get("unit")).and_then(Value::as_str) {
            ensure(ru == unit_name, "result row belongs to another unit")?;
        }
        if log.iter().any(|r| string(r, "kind").ok() == Some("record") && string(r, "state").ok() == Some("lost")) { return Err(missing("private record was lost")); }
        let sealed_row = log.iter().rev().find(|r| string(r, "kind").ok() == Some("sealed")).ok_or_else(|| missing("missing closing sealed row"))?;
        let kept = log.iter().rev().find(|r| string(r, "kind").ok() == Some("record") && string(r, "state").ok() == Some("kept"))
            .ok_or_else(|| missing("missing kept private record row"))?;
        let seg = nat(kept, "segment")?;
        if seg != 1 { return Err(missing("private record is not a single unbroken segment")); }
        let solve_names = field(kept, "solves")?.as_array().ok_or_else(|| bad("invalid kept solves list"))?;
        ensure(!solve_names.is_empty(), "kept record lists no solves")?;

        let cfg = unit_folder.join("unit.json").is_file().then(|| read_json(&unit_folder.join("unit.json"), 1 << 20, "unit.json").ok()).flatten();
        let world = opts.world.map(PathBuf::from)
            .or_else(|| cfg.as_ref().and_then(|c| c.get("world")).and_then(Value::as_str).map(PathBuf::from))
            .unwrap_or_else(|| if unit_folder.join("world").is_dir() { unit_folder.join("world") } else { unit_folder.to_path_buf() });
        let rec_dir = opts.record.map(PathBuf::from).or_else(|| {
            let base = cfg.as_ref()?.get("record")?.get("folder")?.as_str()?;
            let pref = format!("{}.evidence-{seg}-", unit_name.replace('/', "."));
            fs::read_dir(base).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&pref)))
        }).unwrap_or_else(|| if unit_folder.join("record").is_dir() { unit_folder.join("record") } else { unit_folder.to_path_buf() });

        let (ends_p, stream_p, choices_p) = (ev_dir.join(format!("ends-{seg}.json")), rec_dir.join("stream.jsonl"), rec_dir.join("choices.jsonl"));
        let (ends_b, stream_b, choices_b) = (read_capped(&ends_p, 1 << 20, "ends file")?, read_capped(&stream_p, 256 << 20, "private stream")?, read_capped(&choices_p, 256 << 20, "private choices")?);
        let kept_f = field(kept, "files")?;
        check_seal(&ends_b, field(kept_f, "ends")?, "ends file")?;
        check_seal(&stream_b, field(kept_f, "stream")?, "private stream")?;
        check_seal(&choices_b, field(kept_f, "choices")?, "private choices")?;

        let ends = json::parse(&ends_b).map_err(|_| bad("invalid JSON in ends file"))?;
        ensure(string(&ends, "format")? == "c600-k2-ends-1", "unknown ends format")?;
        let (shdr, sbodies) = read_chain(&stream_b, "c600-k2-evidence-1", "private stream")?;
        let (chdr, cbodies) = read_chain(&choices_b, "c600-k2-choices-1", "private choices")?;
        ensure(field(&ends, "header")? == &shdr && ["attempt", "build", "fixture", "unit"].iter().all(|k| field(&chdr, k).ok() == field(&shdr, k).ok()), "header mismatch across record files")?;
        let want_att = sha256_hex(format!("{}.evidence-{seg}", unit_name.replace('/', ".")).as_bytes());
        ensure(string(&shdr, "unit")? == unit_name && string(&shdr, "attempt")? == want_att, "private record belongs to another unit or attempt")?;
        ensure(string(&shdr, "fixture")? == start_files && string(&shdr, "build")? == prog, "private record belongs to another start state or run")?;
        for l in field(&ends, "launches")?.as_array().ok_or_else(|| bad("invalid launches in ends"))? {
            let w = field(l, "works")?;
            if l.get("exit").is_none_or(|x| *x == Value::Null) || w.get("dispatch") == Some(&Value::Null) || w.get("job") == Some(&Value::Null) || w.get("research") == Some(&Value::Null) {
                return Err(missing("launch exit or work count is null"));
            }
        }

        let end_solves = field(&ends, "solves")?.as_array().ok_or_else(|| bad("invalid solves in ends"))?;
        ensure(end_solves.len() == solve_names.len(), "kept solves count disagrees with ends")?;
        let sealed_f = field(sealed_row, "files")?;
        let (mut folders, mut rels) = (Vec::new(), Vec::new());
        for (i, rv) in solve_names.iter().enumerate() {
            let rel = rv.as_str().ok_or_else(|| bad("invalid solve name"))?;
            let folder = world.join(safe_rel(rel)?);
            if !folder.join("journal").is_file() { return Err(missing("missing solve journal")); }
            let sj = sealed_f.get(&format!("{rel}/journal")).and_then(Value::as_array).and_then(|a| a.get(1)).and_then(Value::as_str)
                .ok_or_else(|| missing("closing sealed row lacks solve journal digest"))?;
            ensure(sj == string(&end_solves[i], "journal")?, "closing sealed journal disagrees with ends")?;
            folders.push(folder);
            rels.push(rel);
        }
        let ev_out = evidence(&stream_p, &ends_p, &folders)?;
        if field(&ev_out, "works")?.get("dispatch") == Some(&Value::Null) || field(&ev_out, "works")?.get("job") == Some(&Value::Null) {
            return Err(missing("unconfirmed work counts in evidence"));
        }

        let main_idx = rels.iter().position(|&r| r == "session").or_else(|| rels.iter().position(|r| r.ends_with("/session"))).unwrap_or(0);
        let (mut main_rep, pid) = (Value::Null, std::process::id());
        for (i, (folder, seal)) in folders.iter().zip(end_solves.iter()).enumerate() {
            let mut expect = seal.clone();
            if task == "M3" && i == main_idx {
                let ops = required(&start, "operands")?;
                if let Value::Object(ref mut m) = expect { m.insert("pieces".into(), Value::Array(vec![required(ops, "X")?.clone(), required(ops, "Z")?.clone()])); }
            }
            let (te, tr) = (scratch.join(format!(".k2-unit-exp-{pid}-{i}.json")), scratch.join(format!(".k2-unit-rep-{pid}-{i}.json")));
            let _ = fs::remove_file(&te);
            let _ = fs::remove_file(&tr);
            fs::write(&te, expect.canonical()).map_err(|_| missing("cannot write temporary expectation"))?;
            let res = replay(folder, &te, &tr);
            let _ = fs::remove_file(&te);
            let rb = fs::read(&tr).ok();
            let _ = fs::remove_file(&tr);
            res?;
            let rep = json::parse(&rb.ok_or_else(|| missing("missing temporary replay output"))?).map_err(|_| bad("unreadable replay output"))?;
            check_imported(&rep)?;
            if i == main_idx { main_rep = rep; }
        }

        let entries = field(&main_rep, "entries")?.as_array().ok_or_else(|| bad("invalid replay entries"))?;
        let base_e = if prepared == 0 { entries.first() } else { entries.iter().find(|e| nat(e, "number").ok() == Some(prepared)) }
            .ok_or_else(|| bad("start prepared entry missing in replay"))?;
        ensure(base_e.get("after") == Some(&start_digest), "start state digest disagrees with replay")?;
        for e in entries.iter().filter(|e| nat(e, "number").is_ok_and(|num| num > prepared)) {
            let hit = |x: Option<&Value>| x.and_then(Value::as_i64).is_some_and(|t| t >= 1 && (t as u64) <= prepared);
            ensure(!hit(e.get("target")) && !hit(e.get("partial").and_then(|p| p.get("entry"))), "action targeted a prepared entry")?;
        }

        let judged = matches!(task.as_str(), "M1" | "M2" | "M3" | "M4" | "M7" | "M8");
        let hp = opts.handoff.map(PathBuf::from).unwrap_or_else(|| unit_folder.join("handoff.json"));
        let (mut pictures, mut unm) = (Vec::new(), Vec::new());
        if hp.is_file() {
            let ho = read_json(&hp, 32 << 20, "handoff file")?;
            ensure(string(&ho, "format")? == "c600-k2-handoff-1" && string(&ho, "unit")? == unit_name, "handoff format or unit mismatch")?;
            v.statement = ho.get("statement").cloned().unwrap_or(Value::Null);
            let pmap = prefix_map(&read_capped(&folders[main_idx].join("journal"), 256 << 20, "solve journal")?)?;
            for pic in field(&ho, "pictures")?.as_array().ok_or_else(|| bad("invalid pictures in handoff"))? {
                let (look, img) = (nat(pic, "look")?, field(pic, "image")?);
                ensure(img.as_str().is_some_and(digest), "invalid picture image digest")?;
                let jp = field(pic, "journal")?.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad("invalid picture journal prefix"))?;
                let jlen = jp[0].as_i64().and_then(|n| u64::try_from(n).ok()).ok_or_else(|| bad("invalid picture journal length"))?;
                let jsha = jp[1].as_str().filter(|s| digest(s)).ok_or_else(|| bad("invalid picture journal digest"))?;
                let pref = *pmap.get(&(jlen, jsha.to_owned())).ok_or_else(|| bad("picture journal prefix disagrees with solve journal"))?;
                let f = field(pic, "frame")?;
                if *f == Value::Null {
                    unm.push(format!("look {look}: {}", pic.get("reason").and_then(Value::as_str).unwrap_or("unmatched picture")));
                } else {
                    pictures.push((look, img.clone(), [nat(f, "device")?, nat(f, "surface")?, nat(f, "generation")?, nat(f, "sequence")?], pref));
                }
            }
        } else if judged { return Err(missing("missing matched pictures handoff")); }

        if !judged {
            let gen = general_commits(&main_rep, &sbodies, &cbodies, prepared);
            v.general = label(gen);
            match gen {
                m1::Outcome::Passed => { v.verdict = "Unprovable"; v.missing.push(format!("task {task} has no task-specific judge yet")); }
                m1::Outcome::Unprovable => { v.verdict = "Unprovable"; v.missing.extend(["general commit or press evidence is incomplete".into(), format!("task {task} has no task-specific judge yet")]); }
                _ => { v.verdict = "Failed"; v.reasons.push("general commit, refusal, or solver-press check failed".into()); }
            }
            return Ok(());
        }

        v.general = "Passed";
        let (overall, lines): (m1::Outcome, Vec<m1::Outcome>) = match task.as_str() {
            "M1" => { v.task_judge = "M1"; (m1::judge(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest), true), vec![]) }
            "M2" => { v.task_judge = "M2"; let (o, l) = m1::m2(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M3" => { v.task_judge = "M3"; let (o, l) = m1::m3(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest), required(&start, "operands")?); (o, l.to_vec()) }
            "M4" => { v.task_judge = "M4"; let (o, l) = m1::m4(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M7" => { v.task_judge = "M7"; let (o, l) = m1::m7(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            "M8" => { v.task_judge = "M8"; let (o, l) = m1::m8(&main_rep, &sbodies, &cbodies, &pictures, Ok(&start_digest)); (o, l.to_vec()) }
            _ => unreachable!(),
        };
        v.lines = lines.iter().map(|&o| text(label(o))).collect();
        match overall {
            m1::Outcome::Passed => v.verdict = "Passed",
            m1::Outcome::Failed => {
                v.verdict = "Failed";
                let bad_l: Vec<String> = lines.iter().enumerate().filter(|(_, o)| matches!(o, m1::Outcome::Failed | m1::Outcome::Contradiction)).map(|(i, _)| format!("line {}", i + 1)).collect();
                v.reasons.push(if bad_l.is_empty() { format!("task {task} check failed") } else { format!("task {task} failed at {}", bad_l.join(", ")) });
            }
            m1::Outcome::Contradiction => { v.verdict = "Failed"; v.general = "Failed"; v.reasons.push(format!("contradictory evidence in task {task}")); }
            m1::Outcome::Unprovable => { v.verdict = "Unprovable"; if unm.is_empty() { v.missing.push(format!("incomplete evidence for task {task}")); } else { v.missing.extend(unm); } }
        }
        Ok(())
    };
    if let Err(f) = run(&mut v) {
        if f.exit == 2 { v.verdict = "Failed"; v.general = "Failed"; v.reasons.push(f.detail); }
        else { v.verdict = "Unprovable"; v.general = "Unprovable"; v.missing.push(f.detail); }
    }
    v
}

/// Judge one played unit and write the canonical JSON verdict to `out` (outside the unit folder).
pub fn unit(unit_folder: &Path, start: &Path, out: &Path, opts: UnitOptions<'_>) -> Result<Value> {
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()
        .map_err(|_| bad("output directory does not exist"))?;
    let file = out.file_name().ok_or_else(|| bad("missing output file name"))?;
    ensure(!file.to_string_lossy().contains(':'), "invalid output file name")?;
    if let Ok(uf) = unit_folder.canonicalize() { ensure(!parent.starts_with(&uf), "output lies inside unit folder")?; }
    if let Some(w) = opts.world.and_then(|p| p.canonicalize().ok()) { ensure(!parent.starts_with(&w), "output lies inside world folder")?; }
    let mut out_file = File::create_new(parent.join(file)).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => bad("output file already exists"),
        k => missing(format!("cannot create output file ({k:?})")),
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
