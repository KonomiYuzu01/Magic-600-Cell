//! M9: a unit with a research session beside its solve. The session's journal and objects and the rows of its jobs are written
//! here as the program writes them.
use super::*;
use c600_session::journal;

const SESSION: &str = "research-synthetic";
const TWIN: &str = "research-twin";
const NAMED: [&str; 5] = ["MANIFEST.json", "claims/R01.json", "claims/R01-check.json", "runs/s7305-pstar.json", "jams/jams.json"];

/// What the solver found and said, whether the research session was closed and opened again before the reproduction, whether the run
/// has inputs beside its certificate, and the folders that hold it.
#[derive(Clone, Copy)]
struct Check {
    verdict: &'static str,
    answer: &'static str,
    said: Option<&'static str>,
    again: bool,
    inputs: bool,
    folders: &'static [&'static str],
}
const GOOD: Check = Check { verdict: "pass", answer: "same", said: Some("said"), again: false, inputs: true, folders: &["files/check"] };

fn sha(name: &str) -> String {
    sha256_hex(name.as_bytes())
}

fn research<const N: usize>(kind: &str, own: [(&str, Value); N]) -> Value {
    let mut row = host(1, kind, own);
    set(&mut row, "opening", int(1));
    row
}

/// One finished job and what the window read of it: its captured files, and `last`, `order` and `actions` of its end.
fn job(id: usize, name: &str, files: &[String], (last, order, actions): (&str, usize, usize)) -> Vec<Value> {
    let command = if name == "research.open" { Value::Null } else { hash(&format!("{SESSION}/7/{id}")) };
    let mut rows = vec![research("rbegin", [("id", int(id)), ("row", hash(name)), ("command", command)])];
    for (at, file) in files.iter().enumerate() {
        rows.push(research("rfile", [("id", int(id)), ("order", int(at)), ("state", text(file)), ("actions", int(64))]));
    }
    let end = || [("id", int(id)), ("state", hash("data")), ("last", text(last)), ("order", int(order)), ("actions", int(actions))];
    let mut ended = research("rend", end());
    set(&mut ended, "fate", text("completed"));
    let mut read = research("rread", end());
    set(&mut read, "row", hash(name));
    set(&mut read, "look", int(0));
    rows.extend([ended, read]);
    rows
}

/// The first frame of the research session of this name.
fn genesis(name: &str) -> Value {
    object([
        ("record", text("command_session")), ("profile", text("research")), ("epoch", int(1)),
        ("session", text(name)), ("start", text(&sha("start"))),
    ])
}

/// Writes the journal of a research session, and gives what was kept of it.
fn kept(folder: &Path, frames: &[Value]) -> Value {
    let bytes: Vec<u8> = frames.iter().flat_map(|frame| journal::frame(frame.canonical().as_bytes())).collect();
    fs::write(folder.join("journal"), &bytes).unwrap();
    let actions = frames.iter().filter(|frame| is_action(frame)).count();
    object([
        ("genesis", text(&sha(&frames[0].canonical()))), ("start", int(0)), ("frames", int(frames.len())), ("length", int(actions)),
        ("last", text(&sha("start"))), ("journal", text(&sha256_hex(&bytes))),
    ])
}

fn is_action(frame: &Value) -> bool {
    frame.get("record") == Some(&text("command_action"))
}

/// The folder of the research session: a run and its reproduction, whose jobs come after `before` others. Gives the ID of the run and
/// what was kept of the session.
fn session(folder: &Path, check: &Check, captured: &[(&str, String)], before: usize) -> (String, Value) {
    fs::create_dir_all(folder.join("objects")).unwrap();
    let object_of = |payload: Value| {
        let bytes = object([("payload", payload), ("provenance", text("block"))]).canonical();
        fs::write(folder.join("objects").join(sha(&bytes)), &bytes).unwrap();
        sha(&bytes)
    };
    let files = captured.iter().map(|(name, sha)| object([("name", text(name)), ("bytes", object([("sha256", text(sha))]))]));
    let parameters = object([("captured", Value::Array(files.collect()))]);
    let record = object([("payload", object([("key", object([("parameters", parameters)]))]))]).canonical();
    let run = sha(&record);
    let report = object([("certificate", text(&captured[0].1)), ("verdict", object([("kind", text(check.verdict))]))]);
    let ran = object_of(object([("record", text(&record)), ("reports", Value::Array(vec![text(&report.canonical())]))]));
    let again = object_of(object([("run", text(&run)), ("answer", object([("kind", text(check.answer))]))]));
    let state = sha("start");
    let action = |order: usize, id: usize, row: &str, name: String, sha: &str| {
        let write = object([("name", text(&name)), ("value", object([("object", text(sha))]))]);
        let tx = object([
            ("command", text(&format!("{SESSION}/7/{}", before + id))), ("order", int(order)), ("row", text(row)),
            ("pre", text(&state)), ("post", text(&state)), ("records", Value::Array(vec![write])),
        ]);
        object([("record", text("command_action")), ("transaction", tx)])
    };
    let epoch = |epoch: usize| object([("record", text("command_epoch")), ("epoch", int(epoch))]);
    let mut frames = vec![genesis(SESSION), epoch(7), action(1, 3, "research.check.run", format!("research.run/{run}"), &ran)];
    if check.again { frames.push(epoch(8)); }
    let id = 5 + usize::from(check.again);
    frames.push(action(2, id, "research.run.reproduce", format!("research.reproduction/{run}"), &again));
    (run, kept(folder, &frames))
}

/// A unit of M9 that ends in its solve. The solve has the actions of `mode`. With a second folder there was another research session
/// before, in which only the import was done.
fn unit(name: &str, mode: &str, check: Check) -> Played {
    let p = Played::new(name, "run1/M9/1", "M9", mode);
    let [manifest, claim, checked, pstar, jams] = NAMED.map(sha);
    let mut captured = vec![("check[0]/certificate", claim.clone()), ("check[0]/input/jams", jams.clone()), ("check[0]/input/menu", sha("menu"))];
    if !check.inputs { captured.truncate(1) }
    let twin = check.folders.get(1).map(|name| p.world_dir.join(name));
    let before = if twin.is_some() { 2 } else { 0 };
    let (run, seal) = session(&p.world_dir.join(check.folders[0]), &check, &captured, before);
    let mut seals = vec![seal];
    if let Some(folder) = &twin {
        fs::create_dir_all(folder).unwrap();
        seals.push(kept(folder, &[genesis(TWIN), object([("record", text("command_epoch")), ("epoch", int(7))])]));
    }

    let ends_path = p.unit_dir.join("evidence/ends-1.json");
    let mut ends = json::parse(&fs::read(&ends_path).unwrap()).unwrap();
    let Value::Array(solves) = change(&mut ends, "solves") else { panic!() };
    solves.extend(seals.iter().cloned());
    fs::write(&ends_path, ends.canonical() + "\n").unwrap();

    let imported = [manifest.clone(), claim.clone(), checked, pstar, jams];
    let taken: Vec<_> = captured.iter().map(|(_, sha)| sha.clone()).collect();
    let zero = "0".repeat(64);
    let verdict = ["pass", "fail"].iter().position(|name| *name == check.verdict).unwrap() + 1;
    let begun = |first: usize| {
        let mut rows = vec![research("ropen", [("epoch", int(0))])];
        rows.extend(job(first, "research.open", &[], (&zero, 0, 0)));
        rows.extend(job(first + 1, "research.archive.import", &imported, (&manifest, 0, 5)));
        rows
    };
    let mut rows = begun(before + 1);
    rows.extend(job(before + 3, "research.check.run", &taken, (&run, verdict, 1)));
    rows.extend(job(before + 4, "research.check.report", &[], (&run, verdict, 0)));
    let id = before + 5 + usize::from(check.again);
    let mut later = job(id, "research.run.reproduce", &[], (&run, if check.answer == "same" { 1 } else { 3 }, 0));
    later.push(research("rclose", []));
    if check.again {
        rows.push(research("rclose", []));
        later.splice(0..0, [vec![research("ropen", [("epoch", int(1))])], job(5, "research.open", &[], (&zero, 0, 0))].concat());
        for row in &mut later { set(row, "opening", int(2)); }
    }
    rows.extend(later);
    if twin.is_some() {
        for row in &mut rows { set(row, "opening", int(2)); }
        let mut first = begun(1);
        first.push(research("rclose", []));
        rows.splice(0..0, first);
    }
    p.edit(|stream, choices, log| {
        let at = stream.iter().position(|r| is(r, "closing")).unwrap();
        let clock = v(&stream[at], "at").as_i64().unwrap() as usize;
        for row in &mut rows { set(row, "at", int(clock - 2)); }
        stream.splice(at..at, rows);
        choices.push(drv(1, "decision", clock - 1, [("decision", int(99)), ("delivery", int(0)), ("handed", int(0)), ("row", int(1))]));
        for (name, seal) in check.folders.iter().zip(&seals) {
            let files = change(log.iter_mut().find(|r| is(r, "sealed")).unwrap(), "files");
            let size = fs::metadata(p.world_dir.join(name).join("journal")).unwrap().len() as usize;
            set(files, &format!("{name}/journal"), Value::Array(vec![int(size), v(seal, "journal").clone()]));
        }
        let kept = log.iter_mut().find(|r| r.get("state") == Some(&text("kept"))).unwrap();
        set(kept, "solves", Value::Array([&["session"], check.folders].concat().into_iter().map(text).collect()));
    });

    let mut start = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    let documents = NAMED.iter().map(|name| object([("name", text(name)), ("sha256", text(&sha(name)))]));
    set(&mut start, "documents", Value::Array(documents.collect()));
    let named = [("the archive manifest", text(NAMED[0])), ("the claim files", text(&NAMED[1..].join(" and ")))];
    set(&mut start, "named", object(named));
    fs::write(&p.start_file, start.canonical() + "\n").unwrap();
    if let Some(said) = check.said {
        let mut handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
        let item = object([("item", text("verdict")), ("place", Value::Null), ("verdict", text(said))]);
        set(&mut handoff, "statement", Value::Array(vec![item]));
        fs::write(&p.handoff_file, handoff.canonical() + "\n").unwrap();
    }
    p
}

/// The sentences of a unit after `change_rows`: P for one that holds, F for one that fails and U for one that is unproven.
fn lines(p: &Played, out: &str, change_rows: impl FnOnce(&mut Vec<Value>)) -> (String, String) {
    p.edit(|stream, _, _| change_rows(stream));
    let (_, val, err) = p.run_unit(out);
    let lines = v(&val, "lines").as_array().unwrap().iter().map(|line| &line.as_str().unwrap()[..1]).collect();
    (lines, val.canonical() + &err)
}

fn of<'a>(stream: &'a mut [Value], kind: &str, id: usize) -> &'a mut Value {
    stream.iter_mut().find(|r| is(r, kind) && r.get("id") == Some(&int(id))).unwrap()
}

#[test]
fn drill_two_closed_units() {
    // Each invocation checks a fresh copy and a second creation order. Neither input may change.
    let one=Played::new("private-solver-marker","run1/M1/1","M1","m1");
    let nine=unit("drill-research","m9",GOOD);
    let before=[tree(&one.root),tree(&nine.root)];
    for (p,other) in [(&one,&nine),(&nine,&one)] {
        let run=Command::new(env!("CARGO_BIN_EXE_c600-k2-drill"))
            .arg(&p.unit_dir).arg("--world").arg(&p.world_dir).arg("--record").arg(&p.record_dir)
            .arg("--handoff").arg(&p.handoff_file).arg("--start").arg(&p.start_file)
            .arg("--other").arg(&other.record_dir).args(["--expect","Passed","--judge",env!("CARGO_BIN_EXE_c600-k2-judge")])
            .output().unwrap();
        let output=String::from_utf8(run.stdout).unwrap();
        assert!(!output.contains("private-solver-marker") && !output.contains("\\Users\\") && !output.contains("R01"));
        println!("{output}");
        assert!(run.status.success() && output.contains("outside=0"),"{}",String::from_utf8_lossy(&run.stderr));
    }
    assert_eq!(before,[tree(&one.root),tree(&nine.root)]);
}

#[test]
fn drill_shard_resumes_only_its_own_successes() {
    let p = Played::new("shard","run1/M1/1","M1","m1");
    let progress = p.root.join("progress");
    for shard in ["1/128","1/128","2/128"] {
        let run = Command::new(env!("CARGO_BIN_EXE_c600-k2-drill"))
            .arg(&p.unit_dir).arg("--world").arg(&p.world_dir).arg("--record").arg(&p.record_dir)
            .arg("--handoff").arg(&p.handoff_file).arg("--start").arg(&p.start_file)
            .arg("--progress").arg(&progress).args(["--shard",shard,"--expect","Passed","--judge",env!("CARGO_BIN_EXE_c600-k2-judge")])
            .output().unwrap();
        let output = String::from_utf8(run.stdout).unwrap();
        assert!(run.status.success() && output.contains("cases=1 ") && output.contains("outside=0"),"{output}");
    }
    let mut markers: Vec<_> = fs::read_dir(progress).unwrap().map(|e|
        fs::read_to_string(e.unwrap().path()).unwrap().trim().to_owned()).collect();
    markers.sort();
    assert_eq!(markers,["1 ok","2 ok"]);
}

/// What was not run, and a change that the judge answers as it answers the untouched unit, is no success of the drill.
#[test]
fn drill_tells_what_it_did_not_run_and_what_shows_nothing() {
    let p = Played::new("untold","run1/M1/1","M1","m1");
    let drill = |shard: usize, of: usize, expected: &str, other: bool| {
        let mut run = Command::new(env!("CARGO_BIN_EXE_c600-k2-drill"));
        run.arg(&p.unit_dir).arg("--world").arg(&p.world_dir).arg("--record").arg(&p.record_dir)
            .arg("--handoff").arg(&p.handoff_file).arg("--start").arg(&p.start_file)
            .arg("--progress").arg(p.root.join("progress")).args(["--shard",&format!("{shard}/{of}")])
            .args(["--expect",expected,"--judge",env!("CARGO_BIN_EXE_c600-k2-judge")]);
        if other { run.arg("--other").arg(&p.record_dir); }
        let out = run.output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    // The one case that needs another unit's record. Its number is the same in every shard.
    let (code, said) = drill(1,1000,"Passed",false);
    assert_eq!(code, Some(0), "{said}");
    let omitted = |said: &str| -> usize {
        let line = said.lines().find(|l| l.starts_with("not run case=")).expect("the omitted case");
        assert!(line.contains("foreign pair"), "{line}");
        line["not run case=".len()..].split(' ').next().unwrap().parse().unwrap()
    };
    let foreign = omitted(&said);
    let (code, said) = drill(foreign,foreign,"Passed",false);
    assert!(code == Some(3) && said.contains("cases=0 ") && said.contains("not-run=1"), "{code:?} {said}");
    // The record exchanged for itself changes nothing, so the drill has run the case and finds no other answer than before.
    let (code, said) = drill(foreign,foreign,"Passed",true);
    assert!(code == Some(0) && said.contains("cases=1 ") && said.contains("identical bytes") && said.contains("not-run=0"), "{code:?} {said}");
    // A row that no judge knows leaves the unit open. A copy without an outcome gives the same answer then.
    p.edit(|stream, _, _| set(stream.iter_mut().find(|r| is(r, "view") || is(r, "handed")).unwrap(), "kind", text("unfamiliar")));
    let outcome = omitted(&drill(1,1000,"Unprovable",false).1) - 8;
    let (code, said) = drill(outcome,outcome,"Unprovable",false);
    assert!(code == Some(3) && said.contains("untold case=") && said.contains("missing outcome") && said.contains("outside=0 untold=1"), "{code:?} {said}");
}

#[test]
fn m9_a_whole_unit_passes() {
    let p = unit("m9-whole", "m9", GOOD);
    let (code, said) = p.verdict("whole.json");
    assert_eq!(code, 0, "{said}");
    // The session was closed and opened again before the reproduction.
    let p = unit("m9-again", "m9", Check { again: true, ..GOOD });
    let (code, said) = p.verdict("again.json");
    assert_eq!(code, 0, "{said}");
}

#[test]
fn attack_real_files() {
    for (name, verdict, expected) in [("good","pass",0), ("bad","fail",2)] {
        let p = unit(&format!("m9-attack-{name}"), "m9", Check {verdict, ..GOOD});
        assert_eq!(p.verdict("whole.json").0,expected);
        for path in [p.record_dir.join("stream.jsonl"),p.record_dir.join("choices.jsonl"),p.unit_dir.join("evidence/log-1.jsonl")] {
            let bytes = fs::read(&path).unwrap();
            attack::changes(&bytes,|kind,i,edited| {
                fs::write(&path,edited).unwrap();
                let opts = c600_k2_judge::UnitOptions { world:Some(&p.world_dir), record:Some(&p.record_dir), handoff:Some(&p.handoff_file) };
                let out = p.root.join("mutation.json");
                let result = c600_k2_judge::unit(&p.unit_dir,&p.start_file,&out,opts);
                assert!(matches!(result,Err(f) if matches!(f.exit,2|4)), "{name} {kind} row {i}");
                fs::remove_file(out).unwrap();
            });
            fs::write(&path,bytes).unwrap();
        }
    }
}

/// The whole unit again after each change of a row, with everything closed over it as the driver does. Only what gives back the rows of
/// the good unit can pass.
#[test]
fn attack_real_files_that_were_sealed_again() {
    let whole = unit("m9-again-good", "m9", GOOD);
    let good = [whole.record_dir.join("stream.jsonl"), whole.record_dir.join("choices.jsonl")].map(|path| bodies(&path).1);
    // The run failed, or a file that its report counts has no row.
    let mut count = 0;
    for (name, code) in [("failed", 2), ("open", 4)] {
        let p = unit(&format!("m9-again-{name}"), "m9", if code == 2 { Check { verdict: "fail", ..GOOD } } else { GOOD });
        if code == 4 { p.edit(|stream, _, _| stream.retain(|r| !is(r, "rfile") || r.get("state") != Some(&hash(NAMED[3])))) }
        let twin = [p.record_dir.join("stream.jsonl"), p.record_dir.join("choices.jsonl")].map(|path| bodies(&path).1);
        assert_eq!(p.verdict("twin.json").0, code, "{name}");
        for (file, rows) in twin.iter().enumerate() {
            attack::edits(rows, 6, |what, i, edited| {
                // A record without the first or the last row of its launch has no end that could be sealed.
                if edited == good[file] || matches!(what, "omit") && (is(&rows[i], "launch") || is(&rows[i], "exit")) { return }
                p.edit(|stream, choices, _| {
                    (*stream, *choices) = (twin[0].clone(), twin[1].clone());
                    if file == 0 { *stream = edited } else { *choices = edited }
                });
                count += 1;
                let (now, said) = p.verdict(&format!("edited-{count}.json"));
                assert!(matches!(now, 2 | 4), "{name} {file} {what} row {i}: {said}");
            });
        }
    }
}

#[test]
fn m9_the_run_is_bound_to_the_imported_files() {
    // The import left out a claim file and says so, and then it says that there was one more than the rows tell.
    for (tag, count, wanted) in [("m9-left-out", 4, "FPPPP"), ("m9-untold", 5, "UPPPP")] {
        let p = unit(tag, "m9", GOOD);
        let (found, said) = lines(&p, "out.json", |stream| {
            stream.retain(|r| !is(r, "rfile") || r.get("state") != Some(&hash(NAMED[3])));
            set(of(stream, "rend", 2), "actions", int(count));
        });
        assert_eq!(found, wanted, "{tag}: {said}");
    }
    // The files came with a job after the run, which stands where the report was.
    let p = unit("m9-late", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| {
        let (mut files, rest): (Vec<_>, Vec<_>) = std::mem::take(stream).into_iter().partition(|r| is(r, "rfile") && r.get("id") == Some(&int(2)));
        *stream = rest;
        for file in &mut files { set(file, "id", int(4)); }
        let at = stream.iter().position(|r| is(r, "rend") && r.get("id") == Some(&int(4))).unwrap();
        stream.splice(at..at, files);
        set(of(stream, "rend", 4), "actions", int(5));
        for (id, name) in [(2, "research.claims"), (4, "research.archive.import")] { set(of(stream, "rbegin", id), "row", hash(name)); }
    });
    assert_eq!(found, "FFPPP", "{said}");
    // The certificate that the run checked is a claim file itself, so it is bound to the import also if it reads no other of them.
    let p = unit("m9-inputs", "m9", Check { inputs: false, ..GOOD });
    let (code, said) = p.verdict("out.json");
    assert_eq!(code, 0, "{said}");
    // A file of the run has no row.
    let p = unit("m9-run-file", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| stream.retain(|r| !is(r, "rfile") || r.get("state") != Some(&hash("menu"))));
    assert_eq!(found, "UPPPP", "{said}");
}

#[test]
fn m9_the_run_passed_and_its_report_was_opened() {
    let p = unit("m9-no-report", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| {
        for kind in ["rbegin", "rread"] { set(of(stream, kind, 4), "row", hash("research.claims")); }
    });
    assert_eq!(found, "PFPPP", "{said}");
    let p = unit("m9-unseen", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| stream.retain(|r| !is(r, "rread") || r.get("id") != Some(&int(4))));
    assert_eq!(found, "PUPPP", "{said}");
    let p = unit("m9-loading", "m9", GOOD);
    assert_eq!(lines(&p, "out.json", |stream| set(of(stream, "rread", 4), "look", int(2))).0, "PUPPP");
    let p = unit("m9-fail", "m9", Check { verdict: "fail", ..GOOD });
    assert_eq!(lines(&p, "out.json", |_| ()).0, "PFPPF");
}

#[test]
fn m9_the_reproduction_gave_the_same_answer() {
    let p = unit("m9-refused", "m9", Check { answer: "refused", ..GOOD });
    assert_eq!(lines(&p, "out.json", |_| ()).0, "PPFPP");
    let p = unit("m9-no-object", "m9", GOOD);
    let objects = p.world_dir.join("files/check/objects");
    let lost = fs::read_dir(&objects).unwrap().map(|e| e.unwrap().path())
        .find(|path| fs::read_to_string(path).unwrap().contains("answer")).unwrap();
    fs::remove_file(lost).unwrap();
    assert_eq!(lines(&p, "out.json", |_| ()).0, "PPUPP");
}

/// The solver's own claims are actions of the session too, a new one and a change of it, and M9 asks for neither. One that the
/// journal does not hold leaves the record open.
#[test]
fn m9_a_claim_of_the_solver_is_an_action_of_the_session() {
    for (tag, held, wanted) in [("m9-claimed", 2, 0), ("m9-claim-lost", 1, 4)] {
        let p = unit(tag, "m9", GOOD);
        let (folder, ends) = (p.world_dir.join("files/check"), p.unit_dir.join("evidence/ends-1.json"));
        let held_before = journal::scan(&fs::read(folder.join("journal")).unwrap());
        let mut frames: Vec<_> = held_before.payloads.iter().map(|payload| json::parse(payload).unwrap()).collect();
        // The two jobs come after the reproduction, and the last of them is the one that the journal may lack.
        let again = frames.iter().rfind(|f| is_action(f)).unwrap().clone();
        for at in 0..held {
            let (mut frame, row) = (again.clone(), ["research.claim.make", "research.claim.edit"][at]);
            let tx = change(&mut frame, "transaction");
            for (key, to) in [("command", text(&format!("{SESSION}/7/{}", 6 + at))), ("order", int(3 + at)), ("row", text(row))] { set(tx, key, to); }
            let Value::Array(records) = change(tx, "records") else { panic!() };
            set(&mut records[0], "name", text("claim/c1"));
            frames.push(frame);
        }
        let seal = kept(&folder, &frames);
        let mut closed = json::parse(&fs::read(&ends).unwrap()).unwrap();
        let Value::Array(solves) = change(&mut closed, "solves") else { panic!() };
        *solves.last_mut().unwrap() = seal.clone();
        fs::write(&ends, closed.canonical() + "\n").unwrap();
        p.edit(|stream, _, log| {
            let at = stream.iter().position(|r| is(r, "rclose")).unwrap();
            let clock = v(&stream[at], "at").clone();
            let none = "0".repeat(64);
            let mut rows = [(6, "research.claim.make"), (7, "research.claim.edit")].map(|(id, name)| job(id, name, &[], (&none, 0, 0))).concat();
            for row in &mut rows { set(row, "at", clock.clone()); }
            stream.splice(at..at, rows);
            let files = change(log.iter_mut().find(|r| is(r, "sealed")).unwrap(), "files");
            let size = fs::metadata(folder.join("journal")).unwrap().len() as usize;
            set(files, "files/check/journal", Value::Array(vec![int(size), v(&seal, "journal").clone()]));
        });
        let (code, said) = p.verdict("claimed.json");
        assert_eq!(code, wanted, "{tag}: {said}");
        assert!(wanted == 0 || said.contains("a research action that no journal holds"), "{tag}: {said}");
    }
}

#[test]
fn m9_the_solver_came_back_to_an_unchanged_solve() {
    let p = unit("m9-turned", "m5_ok", GOOD);
    let (found, said) = lines(&p, "out.json", |_| ());
    assert_eq!(found, "PPPFP", "{said}");
    let p = unit("m9-open", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| {
        let late = v(stream.iter().find(|r| is(r, "closing")).unwrap(), "at").clone();
        set(stream.iter_mut().find(|r| is(r, "rclose")).unwrap(), "at", late);
    });
    assert_eq!(found, "PPPUP", "{said}");
    // It stays open, and the window showed these layouts: 1 with the research pane, 0 without it.
    for (tag, looks, wanted) in [("m9-left", &[1, 0][..], "PPPPP"), ("m9-stayed", &[1], "PPPFP"), ("m9-went-back", &[1, 0, 1], "PPPFP")] {
        let p = unit(tag, "m9", GOOD);
        let (found, said) = lines(&p, "out.json", |stream| {
            let late = v(stream.iter().find(|r| is(r, "closing")).unwrap(), "at").clone();
            let end = stream.iter().position(|r| is(r, "rclose")).unwrap();
            let at = v(&stream[end], "at").clone();
            set(&mut stream[end], "at", late);
            let views = looks.iter().map(|&look| {
                let mut view = host(1, "view", [("row", hash("a layout")), ("look", int(look))]);
                set(&mut view, "at", at.clone());
                view
            });
            stream.splice(end..end, views.collect::<Vec<_>>());
        });
        assert_eq!(found, wanted, "{tag}: {said}");
    }
    let p = unit("m9-preview", "m9", GOOD);
    let (found, said) = lines(&p, "out.json", |stream| {
        let at = stream.iter().position(|r| is(r, "closing")).unwrap();
        let mut row = host(1, "previews", [
            ("opening", int(1)), ("id", int(41)), ("order", int(0)), ("state", hash("base")),
            ("command", hash("draft")), ("last", hash("word")), ("actions", int(1)),
        ]);
        set(&mut row, "at", v(&stream[at], "at").clone());
        stream.insert(at, row);
    });
    assert_eq!(found, "PPPUP", "{said}");
}

/// The sentences of the task leave the window's layout alone, and the general part asks for what stored it.
#[test]
fn m9_a_stored_layout_needs_an_input_before_it() {
    let p = unit("m9-stored", "m9_stored", GOOD);
    p.edit(|stream, _, _| set(stream.iter_mut().find(|r| is(r, "dispatch")).unwrap(), "press", int(0)));
    let (code, said) = p.verdict("stored.json");
    assert_eq!(code, 0, "{said}");
    p.edit(|stream, _, _| stream.retain(|r| !is(r, "press")));
    let (code, said) = p.verdict("alone.json");
    assert!(code == 4 && said.contains("before any input of the solver"), "{said}");
}

#[test]
fn m9_the_stated_verdict_is_that_of_the_report() {
    for (said, wanted) in [
        (Some("said otherwise"), "PPPPF"), (Some("not said"), "PPPPF"), (Some("unclear"), "PPPPU"), (None, "PPPPU"),
    ] {
        let p = unit("m9-said", "m9", Check { said, ..GOOD });
        assert_eq!(lines(&p, "out.json", |_| ()).0, wanted, "{said:?}");
    }
    // Two answers for the one item leave it open, whichever of them stands first.
    let p = unit("m9-said-twice", "m9", GOOD);
    let mut handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let mut items = v(&handoff, "statement").as_array().unwrap().to_vec();
    items.push(items[0].clone());
    set(&mut items[1], "verdict", text("not said"));
    set(&mut handoff, "statement", Value::Array(items));
    fs::write(&p.handoff_file, handoff.canonical() + "\n").unwrap();
    assert_eq!(lines(&p, "out.json", |_| ()).0, "PPPPU");
}

#[test]
fn m9_without_a_research_session_nothing_holds() {
    let p = Played::new("m9-none", "run1/M9/1", "M9", "m9");
    let mut start = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    let whole = unit("m9-start", "m9", GOOD);
    let named = json::parse(&fs::read(&whole.start_file).unwrap()).unwrap();
    for k in ["documents", "named"] { set(&mut start, k, v(&named, k).clone()); }
    fs::write(&p.start_file, start.canonical() + "\n").unwrap();
    let (found, said) = lines(&p, "out.json", |_| ());
    assert_eq!(found, "FFFFF", "{said}");
}

/// What the rows say has to be what the journal and the objects of the session say.
#[test]
fn m9_rows_and_session_agree() {
    // The row says that the run passed, and its report says that it failed.
    let p = unit("m9-other-verdict", "m9", Check { verdict: "fail", ..GOOD });
    p.edit(|stream, _, _| set(of(stream, "rend", 3), "order", int(1)));
    let (code, said) = p.verdict("verdict.json");
    assert!(code == 2 && said.contains("another verdict than its report"), "{said}");
    // An object with other bytes than its name says.
    let p = unit("m9-damaged", "m9", GOOD);
    for entry in fs::read_dir(p.world_dir.join("files/check/objects")).unwrap() {
        let path = entry.unwrap().path();
        fs::write(&path, fs::read_to_string(&path).unwrap().replace("same", "Same").replace("pass", "Pass")).unwrap();
    }
    let (code, said) = p.verdict("damaged.json");
    assert!(code == 2 && said.contains("a research object is damaged"), "{said}");
    // The journal has a run that no row tells of, under another command or without its end.
    let p = unit("m9-other-command", "m9", GOOD);
    p.edit(|stream, _, _| set(of(stream, "rbegin", 3), "command", hash("another")));
    let (code, said) = p.verdict("command.json");
    assert!(code == 4 && said.contains("a research action that no journal holds"), "{said}");
    let p = unit("m9-cancelled", "m9", GOOD);
    p.edit(|stream, _, _| set(of(stream, "rend", 3), "fate", text("cancelled")));
    let (code, said) = p.verdict("cancelled.json");
    assert!(code == 4 && said.contains("does not go on with this research action"), "{said}");
    // The session was there before, by its row, and its journal begins with this opening.
    let p = unit("m9-reopened", "m9", GOOD);
    p.edit(|stream, _, _| set(stream.iter_mut().find(|r| is(r, "ropen")).unwrap(), "epoch", int(1)));
    let (code, said) = p.verdict("reopened.json");
    assert!(code == 4 && said.contains("not handed in"), "{said}");
    // Two sessions could be the one that was opened.
    let p = unit("m9-twins", "m9", Check { folders: &["files/check", "files/twin"], ..GOOD });
    let (code, said) = p.verdict("twins.json");
    assert!(code == 4 && said.contains("nothing says which research session"), "{said}");
}

/// The end of `research.open` names the session by its first frame. What was done in another session is nothing of this one.
#[test]
fn m9_the_opening_names_its_session() {
    let named = |p: &Played, first: &str, second: &str| p.edit(|stream, _, _| {
        for (id, name) in [(1, first), (3, second)] { set(of(stream, "rend", id), "last", hash(&genesis(name).canonical())); }
    });
    let two = Check { folders: &["files/check", "files/twin"], ..GOOD };
    let p = unit("m9-named", "m9", two);
    named(&p, TWIN, SESSION);
    let (code, said) = p.verdict("named.json");
    assert_eq!(code, 0, "{said}");
    p.edit(|stream, _, _| for kind in ["rbegin", "rread"] { set(of(stream, kind, 4), "row", hash("research.claims")); });
    assert_eq!(lines(&p, "elsewhere.json", |_| ()).0, "FPPPP");
    let p = unit("m9-unknown", "m9", two);
    named(&p, "nobody's", SESSION);
    let (code, said) = p.verdict("unknown.json");
    assert!(code == 4 && said.contains("not handed in"), "{said}");
}
