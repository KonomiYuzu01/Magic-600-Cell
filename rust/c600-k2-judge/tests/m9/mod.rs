//! M9: a unit with a research session beside its solve. The session's journal and objects and the rows of its jobs are written
//! here as the program writes them.
use super::*;
use c600_session::journal;

const SESSION: &str = "research-synthetic";
const NAMED: [&str; 5] = ["MANIFEST.json", "claims/R01.json", "claims/R01-check.json", "runs/s7305-pstar.json", "jams/jams.json"];

/// What the solver found and said, whether the research session was closed and opened again before the reproduction, and the
/// folders that hold it.
struct Check {
    verdict: &'static str,
    answer: &'static str,
    said: Option<&'static str>,
    again: bool,
    folders: &'static [&'static str],
}
const GOOD: Check = Check { verdict: "pass", answer: "same", said: Some("said"), again: false, folders: &["files/check"] };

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

/// The folder of the research session: a run and its reproduction. Gives the ID of the run and what was kept of the session.
fn session(folder: &Path, check: &Check, captured: &[(&str, String)]) -> (String, Value) {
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
            ("command", text(&format!("{SESSION}/7/{id}"))), ("order", int(order)), ("row", text(row)),
            ("pre", text(&state)), ("post", text(&state)), ("records", Value::Array(vec![write])),
        ]);
        object([("record", text("command_action")), ("transaction", tx)])
    };
    let genesis = object([
        ("record", text("command_session")), ("profile", text("research")), ("epoch", int(1)),
        ("session", text(SESSION)), ("start", text(&state)),
    ]);
    let epoch = |epoch: usize| object([("record", text("command_epoch")), ("epoch", int(epoch))]);
    let mut frames = vec![genesis.clone(), epoch(7), action(1, 3, "research.check.run", format!("research.run/{run}"), &ran)];
    if check.again { frames.push(epoch(8)); }
    let id = 5 + usize::from(check.again);
    frames.push(action(2, id, "research.run.reproduce", format!("research.reproduction/{run}"), &again));
    let bytes: Vec<u8> = frames.iter().flat_map(|frame| journal::frame(frame.canonical().as_bytes())).collect();
    fs::write(folder.join("journal"), &bytes).unwrap();
    let seal = object([
        ("genesis", text(&sha(&genesis.canonical()))), ("start", int(0)), ("frames", int(frames.len())), ("length", int(2)),
        ("last", text(&state)), ("journal", text(&sha256_hex(&bytes))),
    ]);
    (run, seal)
}

/// A unit of M9 that ends in its solve. The solve has the actions of `mode`.
fn unit(name: &str, mode: &str, check: Check) -> Played {
    let p = Played::new(name, "run1/M9/1", "M9", mode);
    let [manifest, claim, checked, pstar, jams] = NAMED.map(sha);
    let captured = [("check[0]/certificate", claim.clone()), ("check[0]/input/jams", jams.clone()), ("check[0]/input/menu", sha("menu"))];
    let folders = check.folders.iter().map(|name| p.world_dir.join(name));
    let made: Vec<_> = folders.map(|folder| session(&folder, &check, &captured)).collect();
    let (run, seal) = made[0].clone();
    let journal = fs::metadata(p.world_dir.join(check.folders[0]).join("journal")).unwrap().len() as usize;
    let journal = Value::Array(vec![int(journal), v(&seal, "journal").clone()]);

    let ends_path = p.unit_dir.join("evidence/ends-1.json");
    let mut ends = json::parse(&fs::read(&ends_path).unwrap()).unwrap();
    let Value::Array(solves) = change(&mut ends, "solves") else { panic!() };
    solves.extend(check.folders.iter().map(|_| seal.clone()));
    fs::write(&ends_path, ends.canonical() + "\n").unwrap();

    let imported = [manifest.clone(), claim.clone(), checked, pstar, jams];
    let taken = captured.map(|(_, sha)| sha);
    let zero = "0".repeat(64);
    let verdict = ["pass", "fail"].iter().position(|name| *name == check.verdict).unwrap() + 1;
    let mut rows = vec![research("ropen", [("epoch", int(0))])];
    rows.extend(job(1, "research.open", &[], (&zero, 0, 0)));
    rows.extend(job(2, "research.archive.import", &imported, (&manifest, 0, 5)));
    rows.extend(job(3, "research.check.run", &taken, (&run, verdict, 1)));
    rows.extend(job(4, "research.check.report", &[], (&run, verdict, 0)));
    let id = 5 + usize::from(check.again);
    let mut later = job(id, "research.run.reproduce", &[], (&run, if check.answer == "same" { 1 } else { 3 }, 0));
    later.push(research("rclose", []));
    if check.again {
        rows.push(research("rclose", []));
        later.splice(0..0, [vec![research("ropen", [("epoch", int(1))])], job(5, "research.open", &[], (&zero, 0, 0))].concat());
        for row in &mut later { set(row, "opening", int(2)); }
    }
    rows.extend(later);
    p.edit(|stream, choices, log| {
        let at = stream.iter().position(|r| is(r, "closing")).unwrap();
        let clock = v(&stream[at], "at").as_i64().unwrap() as usize;
        for row in &mut rows { set(row, "at", int(clock - 2)); }
        stream.splice(at..at, rows);
        choices.push(drv(1, "decision", clock - 1, [("decision", int(99)), ("delivery", int(0)), ("handed", int(0)), ("row", int(1))]));
        for name in check.folders {
            let files = change(log.iter_mut().find(|r| is(r, "sealed")).unwrap(), "files");
            set(files, &format!("{name}/journal"), journal.clone());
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
