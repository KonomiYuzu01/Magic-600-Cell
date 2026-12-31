//! J1: the private stream of a run against ends that were kept apart from it. The rows are written here as the program
//! and the driver would write them, beside real solves; the counts of the ends come from the work itself.
mod support;
mod attack;
mod m1;
mod joint;
use c600_digest::sha256_hex;
use c600_k2_judge::{evidence, Failure};
use c600_session::journal::scan;
use std::path::PathBuf;
use std::{fs, process::Command};
use support::*;

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}

fn row<const N: usize>(launch: usize, kind: &str, own: [(&str, Value); N]) -> Value {
    let from = if matches!(kind, "launch" | "exit") { "driver" } else { "host" };
    let Value::Object(mut fields) = object(own) else { panic!() };
    fields.extend([("from", text(from)), ("kind", text(kind)), ("launch", int(launch))].map(|(k, v)| (k.into(), v)));
    Value::Object(fields)
}

/// The program's word of what is in force: `laid` and `file` stand for the digests, and a file that is there is used.
fn customised(launch: usize, laid: Option<&str>, file: Option<&str>) -> Value {
    let digest = |name: Option<&str>| text(&name.map_or("0".repeat(64), |name| sha256_hex(name.as_bytes())));
    let look = int(usize::from(file.is_some()));
    row(launch, "overlay", [("last", digest(file)), ("look", look), ("rows", int(0)), ("state", digest(laid))])
}

fn set(row: &mut Value, k: &str, to: Value) {
    let Value::Object(fields) = row else { panic!() };
    fields.insert(k.into(), to);
}

fn is(row: &Value, kind: &str) -> bool {
    v(row, "kind") == &text(kind)
}

/// Four solves and two launches: `a` is made, worked on, opened again and worked on, and opened again for nothing. `b`
/// and `c` are made, with equal heads. `d` is a backup of `b` that was restored, and both are opened once more.
struct Run {
    copy: Copy,
    seals: Vec<Value>,
    folders: Vec<PathBuf>,
    rows: Vec<Value>,
    /// What began in each launch, counted where it began: commands and jobs.
    works: Vec<[Value; 2]>,
}

/// Tells a launch: each opening of a solve in turn with its actions, a job that fails and a command that is refused.
fn tell(launch: usize, openings: &[(&[Value], usize)]) -> (Vec<Value>, [Value; 2]) {
    tell_pauses(launch, openings, |first| first)
}

/// A pause is a command of its own where `own` says so, given whether it is the first action of its opening. Otherwise it
/// belongs to the command after it.
fn tell_pauses(launch: usize, openings: &[(&[Value], usize)], own: fn(bool) -> bool) -> (Vec<Value>, [Value; 2]) {
    let mut rows = vec![row(launch, "launch", [("nonce", text(&sha256_hex(&[launch as u8])))])];
    let (mut dispatches, mut jobs) = (0, 0);
    let mut work = |rows: &mut Vec<Value>, of: usize, name: &str, command: &str, fate: &str, landed: &[&Value]| {
        let count = if name == "job" { &mut jobs } else { &mut dispatches };
        *count += 1;
        let own = [("id", int(*count)), ("work", text(name))];
        let [id, kind] = own.clone();
        let command = ("command", text(&sha256_hex(command.as_bytes())));
        rows.push(row(launch, "begin", [id, kind, command, ("opening", int(of))]));
        for tx in landed {
            let [id, kind] = own.clone();
            rows.push(row(
                launch,
                "action",
                [id, kind, ("order", v(tx, "order").clone()), ("state", v(tx, "post").clone())],
            ));
        }
        let [id, kind] = own;
        rows.push(row(launch, "end", [id, kind, ("fate", text(fate))]));
    };
    for (i, (frames, nth)) in openings.iter().enumerate() {
        let of = i + 1;
        let genesis = text(&sha256_hex(frames[0].canonical().as_bytes()));
        let starts: Vec<_> = (0..frames.len()).filter(|&i| frames[i].get("epoch").is_some()).collect();
        let end = starts.get(nth + 1).copied().unwrap_or(frames.len());
        let epoch = v(&frames[starts[*nth]], "epoch").clone();
        rows.push(row(launch, "opening", [("opening", int(of)), ("epoch", epoch), ("genesis", genesis)]));
        // A rollback is one command with an action for each step.
        let mut commands: Vec<(&str, Vec<&Value>)> = Vec::new();
        let mut paused = None;
        for tx in frames[starts[*nth]..end].iter().filter_map(|frame| frame.get("transaction")) {
            let id = v(tx, "command").as_str().unwrap();
            if id.starts_with("pause/") && !own(commands.is_empty()) {
                paused = Some(tx);
                continue;
            }
            let id = if v(tx, "row") == &text("session.rollback") { id.rsplit_once('#').unwrap().0 } else { id };
            match commands.last_mut() {
                Some((last, steps)) if *last == id => steps.push(tx),
                _ => commands.push((id, paused.take().into_iter().chain([tx]).collect())),
            }
        }
        for (id, steps) in commands {
            // A command that started a job is answered before the job's action lands.
            if id.starts_with("pause/") || v(steps[steps.len() - 1], "job") == &Value::Null {
                work(&mut rows, of, "dispatch", id, "completed", &steps);
            } else {
                work(&mut rows, of, "dispatch", id, "running", &[]);
                work(&mut rows, of, "job", id, "completed", &steps);
            }
        }
        if end - starts[*nth] > 1 {
            work(&mut rows, of, "job", "look", "failed", &[]);
            work(&mut rows, of, "dispatch", "no", "refused", &[]);
            work(&mut rows, of, "job", "script", "failed", &[]);
        }
        rows.push(row(launch, "closing", [("opening", int(of))]));
    }
    rows.push(row(launch, "stop", [("lost", int(0))]));
    rows.push(row(launch, "exit", [("code", int(0))]));
    (rows, [int(dispatches), int(jobs)])
}

fn header() -> Value {
    let [attempt, build, fixture] =
        ["attempt", "build", "fixture"].map(|name| (name, text(&sha256_hex(name.as_bytes()))));
    object([attempt, build, fixture, ("format", text("c600-k2-evidence-1")), ("unit", text("M4"))])
}

/// The stream of these rows as its one writer makes it, and what each launch's driver and program kept of its end.
fn written(rows: &[Value]) -> (Vec<u8>, Vec<Value>) {
    let mut bytes = header().canonical() + "\n";
    let mut prev = sha256_hex(header().canonical().as_bytes());
    let (mut ends, mut heads) = (Vec::new(), [(0, String::new()), (0, String::new())]);
    for (n, body) in rows.iter().enumerate() {
        let Value::Object(mut body) = body.clone() else { panic!() };
        let head = &mut heads[usize::from(body["from"] == text("host"))];
        body.insert("seq".into(), int(head.0 + 1));
        body.insert("at".into(), int(1000 + n));
        let exit = body.get("code").cloned();
        let body = Value::Object(body);
        *head = (head.0 + 1, sha256_hex(body.canonical().as_bytes()));
        let line = object([("body", body), ("n", int(n + 1)), ("prev", text(&prev))]).canonical();
        prev = sha256_hex(line.as_bytes());
        bytes += &(line + "\n");
        if let Some(exit) = exit {
            let [driver, host] =
                std::mem::take(&mut heads).map(|(n, last)| object([("rows", int(n)), ("last", text(&last))]));
            let producers = object([("driver", driver), ("host", host)]);
            let nonce = text(&sha256_hex(&[ends.len() as u8 + 1]));
            ends.push(object([
                ("nonce", nonce),
                ("exit", exit),
                ("rows", int(n + 1)),
                ("last", text(&prev)),
                ("producers", producers),
            ]));
        }
    }
    (bytes.into_bytes(), ends)
}

impl Run {
    fn new(name: &str) -> Self {
        let copy = Copy::new(name);
        fs::create_dir(&copy.folder).unwrap();
        let folders: Vec<_> = ["a", "b", "c", "d"].iter().map(|name| copy.folder.join(name)).collect();
        let mut s = Solve::new(&folders[0]);
        for i in 1..=3 {
            s.word(&[i]);
        }
        let mut s = s.reopen();
        s.record("Quiet corner", |s| s.turn(4));
        s.layout();
        s.rollback(1, false);
        let mut seals = vec![s.reopen().close()];
        drop(Solve::named(&folders[1], "proof-b"));
        fs::create_dir(&folders[3]).unwrap();
        for file in tree(&folders[1]).into_keys() {
            let to = folders[3].join(file.strip_prefix(&folders[1]).unwrap());
            if file.is_dir() {
                fs::create_dir_all(to).unwrap();
            } else {
                fs::copy(file, to).unwrap();
            }
        }
        seals.push(Solve::open(&folders[1]).close());
        seals.push(Solve::named(&folders[2], "proof-c").close());
        seals.push(Solve::open(&folders[3]).close());
        for (seal, start) in seals.iter_mut().zip([0, 0, 0, 1]) {
            let Value::Object(fields) = seal else { panic!() };
            fields.insert("start".into(), int(start));
        }
        for name in ["last", "length", "frames", "genesis"] {
            assert_eq!(v(&seals[1], name), v(&seals[3], name));
        }
        assert_eq!(v(&seals[1], "last"), v(&seals[2], "last"));
        let frames: Vec<Vec<Value>> = folders
            .iter()
            .map(|folder| scan(&fs::read(folder.join("journal")).unwrap()).payloads)
            .map(|payloads| payloads.iter().map(|payload| json::parse(payload).unwrap()).collect())
            .collect();
        let (mut rows, first) = tell(1, &[(&frames[0], 0), (&frames[1], 0), (&frames[2], 0)]);
        let (second, last) = tell(2, &[(&frames[3], 1), (&frames[1], 1), (&frames[0], 1), (&frames[0], 2)]);
        rows.extend(second);
        // The first launch finds no customisation file, and the second one has its own.
        for (launch, file) in [(1, None), (2, Some("file"))] {
            let at = rows.iter().position(|r| is(r, "launch") && v(r, "launch") == &int(launch)).unwrap() + 1;
            rows.splice(at..at, [customised(launch, None, file), customised(launch, Some("laid"), file)]);
        }
        Self { copy, seals, folders, rows, works: vec![first, last] }
    }

    /// The ends of a run whose stream has these rows. What began comes from where it began.
    fn ends(&self, rows: &[Value]) -> Value {
        let mut launches = written(rows).1;
        for (launch, [dispatch, job]) in launches.iter_mut().zip(&self.works) {
            let Value::Object(fields) = launch else { panic!() };
            fields.insert("works".into(), object([("dispatch", dispatch.clone()), ("job", job.clone())]));
        }
        for (launch, file) in launches.iter_mut().zip([Value::Null, text(&sha256_hex(b"file"))]) {
            let Value::Object(fields) = launch else { panic!() };
            fields.insert("overlay".into(), file);
        }
        object([
            ("format", text("c600-k2-ends-1")),
            ("header", header()),
            ("launches", Value::Array(launches)),
            ("solves", Value::Array(self.seals.clone())),
        ])
    }

    fn read(&self, bytes: &[u8], ends: &Value, folders: &[PathBuf]) -> Result<Value, Failure> {
        let paths = ["stream", "ends"].map(|name| self.copy.root.join(name));
        fs::write(&paths[0], bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        let before = tree(&self.copy.root);
        let read = evidence(&paths[0], &paths[1], folders);
        assert_eq!(before, tree(&self.copy.root), "evidence changed");
        let said = read.as_ref().map_or_else(|f| f.detail.clone(), Value::canonical);
        let private = self.copy.root.file_name().unwrap().to_str().unwrap();
        for name in [private, "proof-", "corner", "test-"] {
            assert!(!said.contains(name), "{name} in {said}");
        }
        read
    }

    /// Reads these rows, written whole, against ends that a part of the run may not agree with.
    fn told(&self, rows: &[Value]) -> Result<Value, Failure> {
        self.read(&written(rows).0, &self.ends(rows), &self.folders)
    }
}

/// The stream proves nothing, and says so: never that nothing happened.
fn unprovable(read: Result<Value, Failure>, what: &str) {
    let failure = read.expect_err(what);
    assert_eq!(failure.exit, 4, "{what}: {}", failure.detail);
    assert!(failure.detail.starts_with("unprovable: ") && failure.detail.contains(what), "{what}: {}", failure.detail);
}

fn refused(read: Result<Value, Failure>, what: &str) {
    let failure = read.expect_err(what);
    assert!(failure.exit == 2 && failure.detail.contains(what), "{what}: {}", failure.detail);
}

#[test]
fn j5c_past() {
    let run = Run::new("j5c-past");
    let id = [("epoch",int(2)), ("id",int(3)), ("row",int(4)), ("frame",int(5))];
    let ack = row(1,"delivery",id.clone());
    let [a,b,c,d] = id;
    let frame = row(1,"frame",[a.clone(),b.clone(),c.clone(),d.clone(),("order",int(7)),
        ("previews",int(0)),("state",text(&sha256_hex(b"view"))),("actions",int(1))]);
    let past = |order, state| row(1,"past",[a.clone(),b.clone(),c.clone(),d.clone(),("order",int(order)),("state",state)]);
    let first = run.rows.iter().find(|r|is(r,"action")).unwrap();
    let here = past(1,v(first,"state").clone());
    let start = past(0,v(&run.seals[1],"last").clone());
    let read = |extra: Vec<Value>| {
        let mut rows = run.rows.clone();
        let at = rows.iter().position(|r|is(r,"closing")).unwrap();
        rows.splice(at..at,extra);
        run.told(&rows)
    };
    read(vec![frame.clone(),ack.clone(),start.clone()]).unwrap();
    read(vec![frame.clone(),ack.clone(),here.clone()]).unwrap();
    let mut future = run.rows.clone();
    future.insert(2,frame.clone());
    let at = future.iter().position(|r|is(r,"closing")).unwrap();
    future.splice(at..at,[ack.clone(),here.clone()]);
    unprovable(run.told(&future),"past");
    for bad in [vec![frame.clone(),here.clone(),ack.clone()],vec![frame.clone(),ack.clone(),here.clone(),here],
                vec![frame.clone(),ack.clone(),past(1,v(&start,"state").clone())],
                vec![frame,ack,past(4,v(first,"state").clone())]] {
        unprovable(read(bad),"past");
    }
}

/// The rows of what was counted, checked, saved, found and shown need no row before them, and each of them has one form.
#[test]
fn k2_what_was_found_shown_and_saved_reads() {
    let run = Run::new("found");
    let (one, sha) = (|name| (name, int(1)), |name| (name, text(&sha256_hex(b"a digest"))));
    let rows = [
        row(1, "counted", [one("id"), sha("row"), sha("state"), one("rows"), one("events"), sha("last")]),
        row(1, "checked", [one("id"), sha("last"), one("actions")]),
        row(1, "saved", [one("id"), sha("row"), sha("last")]),
        row(1, "located", [one("id"), one("look"), one("order"), sha("state"), one("press")]),
        row(1, "help", [one("press"), sha("row")]),
        row(1, "view", [sha("row"), one("look")]),
        row(1, "density", [one("press"), one("was"), one("now")]),
    ];
    let read = |own: &[Value]| {
        let mut all = run.rows.clone();
        let at = all.iter().position(|r| is(r, "closing")).unwrap();
        all.splice(at..at, own.iter().cloned());
        run.told(&all)
    };
    read(&rows).unwrap();
    for own in &rows {
        for name in own.as_object().unwrap().keys().filter(|name| !["at", "from", "kind", "launch", "seq"].contains(&name.as_str())) {
            let mut other = own.clone();
            let number = v(&other, name).as_i64().is_some();
            set(&mut other, name, if number { text("one") } else { int(1) });
            refused(read(&[other]), &format!("invalid {name}"));
        }
    }
}

#[test]
fn j4_reader_needs_causes() {
    let run = Run::new("j4-causes");
    let twins = [
        row(1, "done", [("id", int(7)), ("state", text(&sha256_hex(b"state")))]),
        row(1, "delivery", [("epoch", int(2)), ("id", int(3)), ("row", int(4)), ("frame", int(5))]),
        row(1, "pressed", [("id", int(1)), ("press", int(10))]),
    ];
    let mut accepted = Vec::new();
    for orphan in twins {
        let mut rows = run.rows.clone();
        rows.insert(2, orphan.clone());
        match run.told(&rows) {
            Ok(_) => accepted.push(v(&orphan,"kind").clone()),
            Err(error) => assert_eq!(error.exit, 4, "{}", error.detail),
        }
    }
    assert!(accepted.is_empty(), "orphans accepted: {accepted:?}");
}

#[test]
fn j1_a_whole_stream() {
    let run = Run::new("stream");
    let facts = run.told(&run.rows).unwrap();
    assert_eq!(v(&facts, "launches"), &int(2));
    let never = ["works.said", "openings.order"].map(text);
    assert_eq!(v(&facts, "unprovable"), &Value::Array(never.to_vec()));
    let solves = v(&facts, "solves").as_array().unwrap();
    let read = |i: usize, name: &str| v(&solves[i], name).clone();
    assert_eq!([0, 1, 2, 3].map(|i| read(i, "openings")), [3, 2, 1, 1].map(int));
    assert_eq!([read(0, "actions"), read(1, "actions")], [v(&run.seals[0], "length").clone(), int(0)]);
    let jobs = v(v(&facts, "works"), "job");
    assert_eq!((v(jobs, "began"), v(v(jobs, "said"), "failed")), (&int(5), &int(4)));
    assert_eq!(v(v(v(v(&facts, "works"), "dispatch"), "said"), "refused"), &int(2));

    // The program gives the same answer, and nothing but a reason when it refuses.
    let judge = |stream: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_c600-k2-judge"));
        command.arg("evidence").arg(run.copy.root.join(stream)).arg("--ends").arg(run.copy.root.join("ends"));
        let result = command.args(&run.folders).output().unwrap();
        (result.status.code(), String::from_utf8(result.stdout).unwrap(), String::from_utf8(result.stderr).unwrap())
    };
    assert_eq!(judge("stream"), (Some(0), facts.canonical() + "\n", String::new()));
    let (code, out, said) = judge("nothing");
    assert_eq!((code, out.as_str(), said.trim()), (Some(4), "", "I/O failure (NotFound)"));

    // The solve that the run was given had its first opening and its actions before.
    let (mut given, start) = (Run::new("fixture"), 4);
    *change(&mut given.seals[0], "start") = int(start);
    let first = given.rows.iter().position(|row| is(row, "closing")).unwrap();
    given.rows.drain(1..=first);
    for row in given.rows.iter_mut().filter(|row| v(row, "launch") == &int(1) && row.get("opening").is_some()) {
        let Value::Int(n) = change(row, "opening") else { panic!() };
        *n -= 1;
    }
    given.works[0] = [int(0), int(0)];
    let facts = given.told(&given.rows).unwrap();
    let a = &v(&facts, "solves").as_array().unwrap()[0];
    let run_only = v(&given.seals[0], "length").as_i64().unwrap() - 3;
    assert_eq!((v(a, "openings"), v(a, "actions")), (&int(2), &Value::Int(run_only)));
}

#[test]
fn attack_empty_backup_twin() {
    let mut run = Run::new("empty-twin");
    let twin = run.copy.folder.join("twin");
    fs::create_dir(&twin).unwrap();
    let journal = fs::read(run.folders[3].join("journal")).unwrap();
    fs::write(twin.join("journal"), &journal).unwrap();
    let mut seal = run.seals[3].clone();
    let count = v(&seal,"frames").clone();
    set(&mut seal,"start",count);
    run.seals.push(seal);
    run.folders.push(twin);
    assert!(run.told(&run.rows).is_err());
}

/// The run says which customisations were in force in each launch, and never others than those of the file that the driver
/// saw there: another file, one that the program does not tell of and one that it tells of alone prove nothing. A launch
/// that opened a solve and says nothing of them, or whose driver did not look, is named.
#[test]
fn k2_c5_the_customisations_of_a_run_are_those_of_its_files() {
    let run = Run::new("customised");
    let facts = run.told(&run.rows).unwrap();
    let digest = |name: &str| text(&sha256_hex(name.as_bytes()));
    let none = || text(&"0".repeat(64));
    let one = |launch: usize, state: Value, last: Value, look: usize| {
        object([("last", last), ("launch", int(launch)), ("look", int(look)), ("rows", int(0)), ("state", state)])
    };
    let wanted = vec![
        one(1, none(), none(), 0),
        one(1, digest("laid"), none(), 0),
        one(2, none(), digest("file"), 1),
        one(2, digest("laid"), digest("file"), 1),
    ];
    assert_eq!(v(&facts, "customisations"), &Value::Array(wanted));

    let at = |launch: usize| run.rows.iter().position(|r| is(r, "overlay") && v(r, "launch") == &int(launch)).unwrap();
    let edited = |edit: &dyn Fn(&mut Vec<Value>)| {
        let mut rows = run.rows.clone();
        edit(&mut rows);
        run.told(&rows)
    };
    unprovable(edited(&|rows| rows[at(2)] = customised(2, None, Some("other"))), "customisation file");
    unprovable(edited(&|rows| rows[at(2)] = customised(2, None, None)), "customisation file");
    unprovable(edited(&|rows| rows[at(1)] = customised(1, None, Some("file"))), "customisation file");
    // A file that is there and not used: set aside, unreadable, or not looked at in safe mode.
    let unused = |row: &mut Value, laid: Option<&str>, look: usize| {
        *row = customised(2, laid, None);
        *change(row, "look") = int(look);
    };
    for look in [2, 3, 4] {
        assert!(edited(&|rows| unused(&mut rows[at(2)], None, look)).is_ok(), "{look}");
    }
    // The program reads the file again when it lays it, so what was laid counts as what was found does: another file, or
    // one that could be used and then not, is not the driver's.
    unprovable(edited(&|rows| rows[at(2) + 1] = customised(2, Some("laid"), Some("other"))), "customisation file");
    unprovable(edited(&|rows| rows[at(1) + 1] = customised(1, Some("laid"), Some("file"))), "customisation file");
    for look in [2, 3] {
        unprovable(edited(&|rows| unused(&mut rows[at(2) + 1], Some("laid"), look)), "customisation file");
        let twice = |rows: &mut Vec<Value>| {
            unused(&mut rows[at(2)], None, look);
            unused(&mut rows[at(2) + 1], Some("laid"), look);
        };
        assert!(edited(&twice).is_ok(), "{look}");
    }
    refused(edited(&|rows| *change(&mut rows[at(2)], "look") = int(5)), "customisations");

    let named = |facts: Value| v(&facts, "unprovable").as_array().unwrap()[2..].to_vec();
    let silent = |rows: &mut Vec<Value>| rows.retain(|r| !is(r, "overlay") || v(r, "launch") != &int(1));
    assert_eq!(named(edited(&silent).unwrap()), [text("customisations.1")]);
    // What was found is no word of what was laid. Safe mode lays nothing, and says so at once.
    let found_only = |rows: &mut Vec<Value>| drop(rows.remove(at(2) + 1));
    assert_eq!(named(edited(&found_only).unwrap()), [text("customisations.2")]);
    let safe = |rows: &mut Vec<Value>| {
        found_only(rows);
        unused(&mut rows[at(2)], None, 4);
    };
    assert!(named(edited(&safe).unwrap()).is_empty());
    // Said only after the solve was opened, it is no word of what it was opened with.
    let late = |rows: &mut Vec<Value>| {
        let told = [rows.remove(at(1)), rows.remove(at(1))];
        let opened = rows.iter().position(|r| is(r, "opening")).unwrap() + 1;
        rows.splice(opened..opened, told);
    };
    assert_eq!(named(edited(&late).unwrap()), [text("customisations.1")]);
    let mut ends = run.ends(&run.rows);
    let Value::Array(launches) = change(&mut ends, "launches") else { panic!() };
    let Value::Object(fields) = &mut launches[1] else { panic!() };
    fields.remove("overlay");
    let read = run.read(&written(&run.rows).0, &ends, &run.folders).unwrap();
    assert_eq!(named(read), [text("customisations.2")]);
}

/// A piece of work begins and fails before its row is queued. The rows that are there are whole and agree with
/// themselves. Only the count that was taken where the work began says that one is missing.
#[test]
fn j1_omitted_start() {
    let run = Run::new("omitted");
    let of = |name: &str| run.rows.iter().filter(|row| is(row, "begin") && v(row, "work") == &text(name)).count();
    assert_eq!((of("dispatch"), of("job")), (run.rows.iter().filter(|r| is(r, "end")).count() - 5, 5));
    for (launch, jobs) in [(1, 2), (2, 3)] {
        let missing = format!("began {jobs} of the kind job, and {} have rows", jobs - 1);
        let mine = |row: &&Value| v(row, "launch") == &int(launch) && row.get("work") == Some(&text("job"));
        // The last job of the launch.
        let without = |id: usize| -> Vec<Value> {
            run.rows.iter().filter(|row| !(mine(row) && v(row, "id") == &int(id))).cloned().collect()
        };
        unprovable(run.told(&without(jobs)), &missing);
        // An earlier one: its number is missing, if it took one, and otherwise the others moved up.
        let mut rows = without(jobs - 1);
        unprovable(run.told(&rows), "a job of launch");
        let late = |row: &&mut Value| mine(&&**row) && v(row, "id") == &int(jobs);
        rows.iter_mut().filter(late).for_each(|row| *change(row, "id") = int(jobs - 1));
        unprovable(run.told(&rows), &missing);
    }
    // Where nothing counted the jobs, no source can show that one is missing. Then their number is not known.
    let mut ends = run.ends(&run.rows);
    let Value::Array(launches) = change(&mut ends, "launches") else { panic!() };
    *change(change(&mut launches[1], "works"), "job") = Value::Null;
    let facts = run.read(&written(&run.rows).0, &ends, &run.folders).unwrap();
    assert_eq!(v(v(&facts, "works"), "job"), &Value::Null);
    assert_eq!(v(&facts, "unprovable").as_array().unwrap().last(), Some(&text("works.job")));
}

/// The last whole rows are missing, however many.
#[test]
fn j1_clean_suffix() {
    let run = Run::new("suffix");
    let (bytes, ends) = (written(&run.rows).0, run.ends(&run.rows));
    let lines: Vec<_> = bytes.split_inclusive(|&b| b == b'\n').collect();
    assert_eq!(lines.len(), run.rows.len() + 1);
    for end in 1..lines.len() {
        unprovable(run.read(&lines[..end].concat(), &ends, &run.folders), "has no last row");
    }
    // The stream of a shorter run, whole by itself.
    let first: Vec<Value> = run.rows.iter().filter(|row| v(row, "launch") == &int(1)).cloned().collect();
    unprovable(run.read(&written(&first).0, &ends, &run.folders), "launch 2 has no last row");
    unprovable(run.told(&first), "solve 1 holds an opening or an action without a row");
    // A launch that the driver has not on its list.
    let ends = run.ends(&first);
    unprovable(run.read(&bytes, &ends, &run.folders), "a launch that the driver does not know");
    // Every end that was kept says where the rows stop, and each alone finds a difference.
    let ends = run.ends(&run.rows);
    for (name, value) in [("rows", int(9)), ("last", text("")), ("nonce", text(&sha256_hex(b""))), ("exit", int(1))] {
        let mut wrong = ends.clone();
        let Value::Array(launches) = change(&mut wrong, "launches") else { panic!() };
        *change(&mut launches[1], name) = value.clone();
        assert_eq!(run.read(&bytes, &wrong, &run.folders).unwrap_err().exit, 4, "{name}");
        for producer in ["driver", "host"].into_iter().filter(|_| ["rows", "last"].contains(&name)) {
            let mut wrong = ends.clone();
            let Value::Array(launches) = change(&mut wrong, "launches") else { panic!() };
            *change(change(change(&mut launches[1], "producers"), producer), name) = value.clone();
            unprovable(run.read(&bytes, &wrong, &run.folders), &format!("the {producer} of launch 2"));
        }
    }
    // The program was stopped before its last row, or says that it lost some.
    let mut rows = run.rows.clone();
    let stop = rows.iter().position(|row| is(row, "stop")).unwrap();
    *change(&mut rows[stop], "lost") = int(1);
    unprovable(run.told(&rows), "lost rows");
    rows.remove(stop);
    unprovable(run.told(&rows), "no last row of the program");
}

/// The order of the openings is that of the journals, which have a frame for every one, also for an empty one.
#[test]
fn j1_foreign_opening() {
    let run = Run::new("foreign");
    let mut rows = run.rows.clone();
    let empty = rows.iter().rposition(|row| is(row, "opening")).unwrap();
    assert!(is(&rows[empty + 1], "closing"));
    rows.drain(empty..=empty + 1);
    unprovable(run.told(&rows), "solve 1 holds an opening or an action without a row");
    // An empty solve that nobody wrote about, whether the driver found its folder or not.
    let mut rows = run.rows.clone();
    let left = rows.iter().position(|row| is(row, "opening") && v(row, "opening") == &int(3)).unwrap();
    let practice: Vec<Value> = rows.drain(left..=left + 1).collect();
    unprovable(run.told(&rows), "solve 3 holds an opening or an action without a row");
    rows.splice(left..left, practice);
    let mut two = run.ends(&rows);
    let Value::Array(seals) = change(&mut two, "solves") else { panic!() };
    seals.remove(2);
    let folders = [0, 1, 3].map(|i| run.folders[i].clone());
    unprovable(run.read(&written(&rows).0, &two, &folders), "a solve that was not handed in");
    // Two folders with equal heads change places, also those of a solve and its restored backup.
    for (order, what) in [([0, 2, 1, 3], "solve 2 is another one"), ([0, 3, 2, 1], "solve 2 is not as the run left it")]
    {
        let swapped = order.map(|i| run.folders[i].clone());
        unprovable(run.read(&written(&rows).0, &run.ends(&rows), &swapped), what);
    }
    // Two openings of one solve change places, and one has the epoch of another solve.
    let openings: Vec<_> = (0..rows.len()).filter(|&at| is(&rows[at], "opening")).collect();
    let [.., b, third, last] = openings[..] else { panic!() };
    for (one, two) in [(third, last), (last, third), (b, last)] {
        let mut rows = run.rows.clone();
        *change(&mut rows[one], "epoch") = v(&run.rows[two], "epoch").clone();
        unprovable(run.told(&rows), "no journal goes on with opening");
    }
}

/// The journal and the rows tell the same actions, each from the command that the journal names.
#[test]
fn j1_actions_in_both_directions() {
    let run = Run::new("actions");
    let nth = |kind: &str, n: usize| run.rows.iter().enumerate().filter(|(_, row)| is(row, kind)).nth(n).unwrap().0;
    let without = |at: usize| {
        let mut rows = run.rows.clone();
        rows.remove(at);
        rows
    };
    unprovable(run.told(&without(nth("action", 0))), "solve 1 does not go on with this action");
    let last = run.rows.iter().rposition(|row| is(row, "action")).unwrap();
    unprovable(run.told(&without(last)), "no journal goes on with opening 4 of launch 2");
    for (kind, name) in [("action", "order"), ("action", "state"), ("begin", "command")] {
        let mut rows = run.rows.clone();
        *change(&mut rows[nth(kind, 0)], name) = v(&run.rows[nth(kind, 1)], name).clone();
        unprovable(run.told(&rows), "solve 1 does not go on with this action");
    }
    let fate = |at: usize, name: &str| {
        let mut rows = run.rows.clone();
        *change(&mut rows[at], "fate") = text(name);
        run.told(&rows)
    };
    let refusal = run.rows.iter().position(|row| row.get("fate") == Some(&text("refused"))).unwrap();
    unprovable(fate(nth("end", 0), "refused"), "does not fit what it did");
    unprovable(fate(refusal, "committed"), "does not fit what it did");
    unprovable(run.told(&without(refusal)), "without an end");
}

/// A run that made one solve and played `play` in it, with the pauses told as [`tell_pauses`] does.
fn alone(name: &str, play: impl FnOnce(Solve) -> Solve, own: fn(bool) -> bool) -> Run {
    let copy = Copy::new(name);
    fs::create_dir(&copy.folder).unwrap();
    let folder = copy.folder.join("a");
    let mut seal = play(Solve::named(&folder, "proof-a")).close();
    set(&mut seal, "start", int(0));
    let payloads = scan(&fs::read(folder.join("journal")).unwrap()).payloads;
    let frames: Vec<Value> = payloads.iter().map(|payload| json::parse(payload).unwrap()).collect();
    let epochs = frames.iter().filter(|frame| frame.get("epoch").is_some()).count();
    let openings: Vec<_> = (0..epochs).map(|nth| (&frames[..], nth)).collect();
    let (mut rows, works) = tell_pauses(1, &openings, own);
    rows.insert(1, customised(1, None, None));
    rows.insert(2, customised(1, Some("laid"), None));
    Run { copy, seals: vec![seal], folders: vec![folder], rows, works: vec![works] }
}

fn times(mut solve: Solve) -> Solve {
    solve.turn(1);
    solve.send("session.timer.start", object([]));
    solve.reset();
    solve
}

/// The program pauses a running time by itself before a command that ends the work, and tells both actions as that command's.
#[test]
fn k2_a_pause_belongs_to_the_command_that_it_came_with() {
    let run = alone("k2-pause", times, |first| first);
    run.told(&run.rows).unwrap();

    let actions: Vec<usize> = (0..run.rows.len()).filter(|&at| is(&run.rows[at], "action")).collect();
    let &[.., started, pause, reset] = &actions[..] else { panic!() };
    assert_eq!(pause + 1, reset, "one command has both");
    let without = |drop: usize| -> Vec<Value> {
        run.rows.iter().enumerate().filter(|(at, _)| *at != drop).map(|(_, row)| row.clone()).collect()
    };
    unprovable(run.told(&without(pause)), "journal of solve 1");
    unprovable(run.told(&without(reset)), "journal of solve 1");
    // Told twice, or as something that came after an action of its command.
    let mut twice = run.rows.clone();
    twice.insert(reset, run.rows[pause].clone());
    unprovable(run.told(&twice), "journal of solve 1");
    let mut late = run.rows.clone();
    let mut moved = late.remove(pause);
    for k in ["id", "work"] {
        set(&mut moved, k, v(&run.rows[started], k).clone());
    }
    late.insert(started + 1, moved);
    unprovable(run.told(&late), "journal of solve 1");
}

/// An opening pauses the time of a solve that was left with it running. Only there, before any other action, a pause has a
/// command of its own.
#[test]
fn k2_a_pause_of_its_own_stands_first_in_its_opening() {
    let left = |mut solve: Solve| {
        solve.turn(1);
        solve.send("session.timer.start", object([]));
        let mut solve = solve.reopen();
        solve.turn(3);
        solve
    };
    let run = alone("k2-opening-pause", left, |first| first);
    run.told(&run.rows).unwrap();
    let at = run.rows.iter().position(|r| is(r, "action") && v(r, "order") == &int(3)).unwrap();
    assert!(is(&run.rows[at - 2], "opening") && is(&run.rows[at + 1], "end"), "the pause is the opening's");
    let mut twice = run.rows.clone();
    twice.insert(at, run.rows[at].clone());
    unprovable(run.told(&twice), "journal of solve 1");
    let mut untold = run.rows.clone();
    untold.remove(at);
    unprovable(run.told(&untold), "journal of solve 1");

    let run = alone("k2-later-pause", times, |_| true);
    unprovable(run.told(&run.rows), "journal of solve 1");
}

/// A stream in a bad form is refused before anything is counted, whatever else is wrong with it.
#[test]
fn j1_a_bad_form_is_refused_first() {
    let run = Run::new("form");
    let (whole, ends) = (written(&run.rows).0, run.ends(&run.rows));
    // Every count of these ends is wrong, so a reader that counts first says something else.
    let mut wrong = ends.clone();
    *change(&mut wrong, "launches") = Value::Array(vec![]);
    let lines: Vec<String> =
        String::from_utf8(whole.clone()).unwrap().split_inclusive('\n').map(str::to_owned).collect();
    let line = |edit: &dyn Fn(&mut Vec<String>)| {
        let mut lines = lines.clone();
        edit(&mut lines);
        lines.concat().into_bytes()
    };
    let last = lines.len() - 1;
    let long = format!("{{\"body\":\"{}\"}}\n", "x".repeat(5000));
    for (name, bytes) in [
        ("cut", whole[..whole.len() - 1].to_vec()),
        ("cut", whole[..whole.len() - 40].to_vec()),
        ("does not read", line(&|l| l[last] = l[last][..90].to_owned() + "\n")),
        ("doubled or out of order", line(&|l| l.insert(5, l[4].clone()))),
        ("doubled or out of order", line(&|l| l.swap(4, 5))),
        ("doubled or out of order", line(&|l| drop(l.remove(5)))),
        ("does not follow", line(&|l| l[5] = l[5].replace("\"at\":1004", "\"at\":1005"))),
        ("does not read", line(&|l| l[5] = l[5].replace("{\"body\"", "{\"n\":5,\"body\""))),
        ("another form", line(&|l| l[5] = l[5].replace("\"n\":5", "\"n\": 5"))),
        ("too long", line(&|l| l[5] = long.clone())),
        ("unknown format", line(&|l| l[0] = l[0].replace("evidence-1", "evidence-2"))),
        ("header", line(&|l| l[0] = l[0].replace("\"unit\"", "\"name\":1,\"unit\""))),
        ("empty", Vec::new()),
    ] {
        assert_ne!(bytes, whole, "{name}");
        refused(run.read(&bytes, &wrong, &run.folders), name);
    }
    // In a chain that is whole: a kind and a field that the format has not, and a producer's row that comes twice.
    let edited = |edit: &dyn Fn(&mut Vec<Value>)| {
        let mut rows = run.rows.clone();
        edit(&mut rows);
        run.read(&written(&rows).0, &wrong, &run.folders)
    };
    refused(edited(&|rows| *change(&mut rows[3], "kind") = text("thought")), "unknown kind");
    refused(edited(&|rows| *change(&mut rows[3], "from") = text("driver")), "fields of a row");
    refused(edited(&|rows| rows[3] = row(1, "stop", [("lost", int(0)), ("note", text("x"))])), "fields of a row");
    let twice = |rows: &mut Vec<Value>| {
        let begin = rows.iter().position(|row| is(row, "begin")).unwrap();
        rows.insert(begin, rows[begin].clone());
    };
    let mut rows = run.rows.clone();
    twice(&mut rows);
    refused(run.told(&rows), "begins twice");
    // The bounds: the work that goes on at once and the solves. The length of the whole is none.
    let mut rows = run.rows.clone();
    let begun = |id| [("command", Value::Null), ("id", int(id)), ("opening", int(0)), ("work", text("job"))];
    rows.splice(1..1, (1..=4097).map(|id| row(1, "begin", begun(id))));
    refused(run.told(&rows), "more work at once");
    let mut many = ends.clone();
    *change(&mut many, "solves") = Value::Array(vec![run.seals[0].clone(); 65]);
    refused(run.read(&whole, &many, &vec![run.folders[0].clone(); 65]), "more solves");
    let path = run.copy.root.join("long");
    fs::write(&path, &whole).unwrap();
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len((256 << 20) + 1).unwrap();
    refused(evidence(&path, &run.copy.root.join("ends"), &run.folders), "a row of the stream is too long");
}

/// Writes a stream and ends that may contain practice-copy rows (`launch = (parent << 32) | copy`).
fn written_with_copies(rows: &[Value], seals: &[Value], works: &[[Value; 2]], copy_works: &[(u64, [Value; 2])]) -> (Vec<u8>, Value) {
    use std::collections::BTreeMap;
    let mut bytes = header().canonical() + "\n";
    let mut prev = sha256_hex(header().canonical().as_bytes());
    let (mut launches, mut driver, mut main) = (Vec::new(), (0usize, String::new()), (0usize, String::new()));
    let mut copies: BTreeMap<u64, (usize, String)> = BTreeMap::new();
    let mut expected: Vec<u64> = Vec::new();
    for (n, body) in rows.iter().enumerate() {
        let Value::Object(mut body) = body.clone() else { panic!() };
        let launch = body["launch"].as_i64().unwrap() as u64;
        let is_driver = body["from"] == text("driver");
        let is_copy = (launch >> 32) != 0;
        let head = if is_driver {
            &mut driver
        } else if is_copy {
            copies.entry(launch).or_insert((0, String::new()))
        } else {
            &mut main
        };
        if body["kind"] == text("copy") {
            let cid = body["id"].as_i64().unwrap() as u64;
            if !expected.contains(&cid) {
                expected.push(cid);
            }
        }
        if is_copy && !expected.contains(&launch) {
            expected.push(launch);
        }
        body.insert("seq".into(), int(head.0 + 1));
        body.insert("at".into(), int(1000 + n));
        let exit = body.get("code").filter(|_| is_driver).cloned();
        let body = Value::Object(body);
        *head = (head.0 + 1, sha256_hex(body.canonical().as_bytes()));
        let line = object([("body", body), ("n", int(n + 1)), ("prev", text(&prev))]).canonical();
        prev = sha256_hex(line.as_bytes());
        bytes += &(line + "\n");
        if let Some(exit) = exit {
            let [d_obj, h_obj] = [std::mem::take(&mut driver), std::mem::take(&mut main)]
                .map(|(cnt, last)| object([("rows", int(cnt)), ("last", text(&last))]));
            let [wd, wj] = &works[launches.len()];
            let mut fields = vec![
                ("nonce", text(&sha256_hex(&[launches.len() as u8 + 1]))),
                ("exit", exit),
                ("rows", int(n + 1)),
                ("last", text(&prev)),
                ("producers", object([("driver", d_obj), ("host", h_obj)])),
                ("works", object([("dispatch", wd.clone()), ("job", wj.clone())])),
            ];
            let seen_copies = std::mem::take(&mut copies);
            let mut exp = std::mem::take(&mut expected);
            exp.sort_unstable();
            if !exp.is_empty() {
                let copy_arr: Vec<Value> = exp
                    .into_iter()
                    .map(|cl| {
                        let (cnt, last) = seen_copies.get(&cl).cloned().unwrap_or((0, String::new()));
                        let cw = copy_works.iter().find(|(id, _)| *id == cl).map(|(_, w)| w);
                        let (cd, cj) = match cw {
                            Some([d, j]) => (d.clone(), j.clone()),
                            None => (Value::Null, Value::Null),
                        };
                        object([
                            ("launch", Value::Int(cl as i64)),
                            ("rows", int(cnt)),
                            ("last", text(&last)),
                            ("works", object([("dispatch", cd), ("job", cj)])),
                        ])
                    })
                    .collect();
                fields.push(("copies", Value::Array(copy_arr)));
            }
            launches.push(Value::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect()));
        }
    }
    let ends = object([
        ("format", text("c600-k2-ends-1")),
        ("header", header()),
        ("launches", Value::Array(launches)),
        ("solves", Value::Array(seals.to_vec())),
    ]);
    (bytes.into_bytes(), ends)
}

fn copy_fixture(name: &str) -> (Copy, Vec<PathBuf>, Vec<Value>, Vec<Vec<Value>>) {
    let copy = Copy::new(name);
    fs::create_dir(&copy.folder).unwrap();
    let folders = [copy.folder.join("solve"), copy.folder.join("copy")];
    // Solve has 0 actions in the run; copy is made and then opened in the practice process with 1 commit.
    let s0 = Solve::named(&folders[0], "main-solve");
    let s1 = Solve::named(&folders[1], "copy-solve");
    let mut s1_re = s1.reopen();
    s1_re.word(&[1, 3]);
    let mut seals = vec![s0.close(), s1_re.close()];
    for seal in &mut seals {
        let Value::Object(fields) = seal else { panic!() };
        fields.insert("start".into(), int(0));
    }
    let frames: Vec<Vec<Value>> = folders
        .iter()
        .map(|folder| scan(&fs::read(folder.join("journal")).unwrap()).payloads)
        .map(|payloads| payloads.iter().map(|payload| json::parse(payload).unwrap()).collect())
        .collect();
    (copy, folders.to_vec(), seals, frames)
}

/// Part 1 never 1 & 2: a commit of the copy is never counted as one of the solve, and interleaved copy rows never
/// break or reorder the solve's own order.
#[test]
fn k2_copy_commit_and_order_stay_apart_from_solve() {
    let (tmp, folders, seals, frames) = copy_fixture("k2-copy-apart");
    let copy_launch: u64 = (1u64 << 32) | 1;
    let g0 = text(&sha256_hex(frames[0][0].canonical().as_bytes()));
    let g1 = text(&sha256_hex(frames[1][0].canonical().as_bytes()));
    let tx = v(&frames[1][2], "transaction");
    let cmd = text(&sha256_hex(v(tx, "command").as_str().unwrap().as_bytes()));
    let rows = vec![
        row(1, "launch", [("nonce", text(&sha256_hex(&[1])))]),
        row(1, "opening", [("opening", int(1)), ("epoch", v(&frames[0][0], "epoch").clone()), ("genesis", g0)]),
        // Main makes copy's first epoch and announces the copy launch.
        row(1, "opening", [("opening", int(2)), ("epoch", v(&frames[1][0], "epoch").clone()), ("genesis", g1.clone())]),
        row(1, "closing", [("opening", int(2))]),
        row(1, "copy", [("id", Value::Int(copy_launch as i64))]),
        // Copy opens epoch 2 of the copy solve, commits a word, and closes — interleaved with a main press/dispatch.
        row(copy_launch as usize, "opening", [("opening", int(1)), ("epoch", v(&frames[1][1], "epoch").clone()), ("genesis", g1)]),
        row(1, "press", [("id", int(50))]),
        row(copy_launch as usize, "begin", [("id", int(1)), ("work", text("dispatch")), ("command", cmd), ("opening", int(1))]),
        row(copy_launch as usize, "action", [("id", int(1)), ("work", text("dispatch")), ("order", v(tx, "order").clone()), ("state", v(tx, "post").clone())]),
        row(1, "pressed", [("id", int(1)), ("press", int(50))]),
        row(copy_launch as usize, "end", [("id", int(1)), ("work", text("dispatch")), ("fate", text("committed"))]),
        row(copy_launch as usize, "closing", [("opening", int(1))]),
        row(copy_launch as usize, "stop", [("lost", int(0))]),
        row(1, "closing", [("opening", int(1))]),
        row(1, "stop", [("lost", int(0))]),
        row(1, "exit", [("code", int(0))]),
    ];
    let (bytes, ends) = written_with_copies(&rows, &seals, &[[int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
    let paths = ["stream", "ends"].map(|name| tmp.root.join(name));
    fs::write(&paths[0], &bytes).unwrap();
    fs::write(&paths[1], ends.canonical()).unwrap();
    assert_eq!(evidence(&paths[0], &paths[1], &folders).unwrap_err().exit, 4, "copy without any outcome");
    let mut complete = rows.clone();
    complete.insert(complete.len()-2, row(1, "outcome", [("id", int(copy_launch as usize)), ("fate", text("completed")), ("code", int(0))]));
    let (bytes, ends) = written_with_copies(&complete, &seals, &[[int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
    fs::write(&paths[0], bytes).unwrap();
    fs::write(&paths[1], ends.canonical()).unwrap();
    let facts = evidence(&paths[0], &paths[1], &folders).expect("whole stream with practice copy");
    let solves = v(&facts, "solves").as_array().unwrap();
    assert_eq!(v(&solves[0], "actions"), &int(0), "copy commit must not count for the solve");
    assert_eq!(v(&solves[1], "actions"), &int(1), "copy commit belongs to the copy");
    assert_eq!(v(v(v(&facts, "works"), "dispatch"), "began"), &int(0), "copy dispatch must not count for the solve");
    for (label, early, name, count) in [("duplicate press", false, "research", int(0)), ("duplicate posted key", false, "research", int(0)), ("unannounced", true, "research", int(0)),
        ("research", false, "research", int(1)), ("no count of its commands", false, "dispatch", Value::Null), ("no count of its jobs", false, "job", Value::Null)] {
        let mut changed = complete.clone();
        if label.starts_with("duplicate") {
            let at = changed.iter().position(|r| is(r,if label=="duplicate press" {"press"} else {"pressed"})).unwrap();
            changed.insert(at, changed[at].clone());
        }
        if early {
            let at = changed.iter().position(|r| is(r,"copy")).unwrap();
            changed.swap(at, at+1);
        }
        let (bytes, mut ends) = written_with_copies(&changed, &seals, &[[int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
        let Value::Array(launches) = change(&mut ends,"launches") else { panic!() };
        let Value::Array(copies) = change(&mut launches[0],"copies") else { panic!() };
        set(change(&mut copies[0],"works"), name, count);
        fs::write(&paths[0], bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        assert!(evidence(&paths[0], &paths[1], &folders).is_err(), "{label}");
    }
    assert_eq!(v(v(v(v(&facts, "works"), "dispatch"), "said"), "committed"), &int(0));
    // How the copy ended stands before the last row of the program that started it. A second copy never started and told nothing.
    let second = copy_launch + 1;
    let with = |by: u64, id: u64, fate: &str, code| row(by as usize, "outcome", [("id", int(id as usize)), ("fate", text(fate)), ("code", int(code))]);
    let ended = |by, id, fate: &str| with(by, id, fate, 0);
    let read = |own: &[Value], two: bool, early: bool| {
        let mut rows = rows.clone();
        let announced = rows.iter().position(|r| is(r, "copy")).unwrap();
        let last = rows.iter().rposition(|r| is(r, "closing")).unwrap() + 1;
        let at = if early { announced } else { last };
        rows.splice(at..at, own.iter().cloned());
        if two { rows.insert(announced, row(1, "copy", [("id", int(second as usize))])); }
        let (bytes, ends) = written_with_copies(&rows, &seals, &[[int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
        fs::write(&paths[0], bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        evidence(&paths[0], &paths[1], &folders)
    };
    for (fate, code) in [("completed", 0), ("completed", 4), ("cancelled", 0), ("cancelled", 4), ("failed", 1), ("failed", 5), ("unknown_outcome", 0)] {
        assert_eq!(read(&[with(1, copy_launch, fate, code)], false, false).expect(fate), facts, "{fate} {code}");
        assert_eq!(read(&[ended(1, second, "refused"), ended(1, copy_launch, fate)], true, false).expect(fate), facts, "{fate}");
    }
    // Nobody says how the copy ended that closed its solve and told its last row. That leaves one thing open and takes nothing from the
    // rows, so what a later row contradicts is found. Of a copy without its last row, or without any, nobody knows what it did.
    let then = |without: &str, two: bool| {
        let mut rows: Vec<_> = rows.iter().filter(|r| r.get("launch") != Some(&int(copy_launch as usize)) || !is(r, without)).cloned().collect();
        if two { rows.insert(rows.iter().position(|r| is(r, "copy")).unwrap(), row(1, "copy", [("id", int(second as usize))])); }
        rows.extend([row(2, "launch", [("nonce", text(&sha256_hex(&[2])))]), row(2, "closing", [("opening", int(1))]),
            row(2, "stop", [("lost", int(0))]), row(2, "exit", [("code", int(0))])]);
        let (bytes, ends) = written_with_copies(&rows, &seals, &[[int(0), int(0)], [int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
        fs::write(&paths[0], bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        evidence(&paths[0], &paths[1], &folders).unwrap_err()
    };
    let found = then("nothing", false);
    assert_eq!((found.exit, found.detail.as_str()), (2, "a closing without its opening"));
    assert_eq!([then("stop", false).exit, then("nothing", true).exit], [4, 4]);
    let whole = || ended(1, copy_launch, "completed");
    for (name, own, two, early, exit) in [
        ("refused, with rows", vec![ended(1, copy_launch, "refused")], false, false, 4),
        ("closed, with the code of a death", vec![with(1, copy_launch, "completed", 1)], false, false, 4),
        ("closed with the program, with the code of a copy that did not open", vec![with(1, copy_launch, "cancelled", 5)], false, false, 4),
        ("never started, with an exit code", vec![whole(), with(1, second, "refused", 1)], true, false, 4),
        ("a fate that no copy has", vec![ended(1, copy_launch, "running")], false, false, 2),
        ("an unknown copy", vec![whole(), ended(1, second, "completed")], false, false, 4),
        ("two ends", vec![whole(), whole()], false, false, 2),
        ("two ends that differ", vec![whole(), ended(1, copy_launch, "failed")], false, false, 2),
        ("before the copy", vec![whole()], false, true, 4),
        ("only one of two", vec![whole()], true, false, 4),
        ("nothing of a silent copy", vec![], true, false, 4),
        ("a silent copy that did not refuse", vec![whole(), ended(1, second, "completed")], true, false, 4),
    ] {
        assert_eq!(read(&own, two, early).expect_err(name).exit, exit, "{name}");
    }
    // The copy does not tell of itself.
    let mut own = rows.clone();
    let at = own.iter().position(|r| is(r, "copy")).unwrap() + 1;
    own.insert(at, ended(copy_launch, copy_launch, "completed"));
    let (bytes, ends) = written_with_copies(&own, &seals, &[[int(0), int(0)]], &[(copy_launch, [int(1), int(0)])]);
    fs::write(&paths[0], bytes).unwrap();
    fs::write(&paths[1], ends.canonical()).unwrap();
    assert_eq!(evidence(&paths[0], &paths[1], &folders).expect_err("of itself").exit, 2);
}

/// Part 1 never 3: a copy that ended by a crash (no stop, no rows at all, or no opening) never looks whole.
#[test]
fn k2_crashed_copy_never_looks_whole() {
    let (tmp, folders, seals, frames) = copy_fixture("k2-copy-crash");
    let copy_launch: u64 = (1u64 << 32) | 1;
    let g0 = text(&sha256_hex(frames[0][0].canonical().as_bytes()));
    let g1 = text(&sha256_hex(frames[1][0].canonical().as_bytes()));
    let tx = v(&frames[1][2], "transaction");
    let cmd = text(&sha256_hex(v(tx, "command").as_str().unwrap().as_bytes()));
    let check_unprovable = |tag: &str, rows: Vec<Value>, cw: &[(u64, [Value; 2])]| {
        let (bytes, ends) = written_with_copies(&rows, &seals, &[[int(0), int(0)]], cw);
        let paths = [format!("stream-{tag}"), format!("ends-{tag}")].map(|name| tmp.root.join(name));
        fs::write(&paths[0], &bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        let err = evidence(&paths[0], &paths[1], &folders).expect_err(tag);
        assert_eq!(err.exit, 4, "{tag}: {}", err.detail);
    };
    // Case A: copy opened and committed, then crashed without stop.
    check_unprovable("no-stop", vec![
        row(1, "launch", [("nonce", text(&sha256_hex(&[1])))]),
        row(1, "opening", [("opening", int(1)), ("epoch", v(&frames[0][0], "epoch").clone()), ("genesis", g0.clone())]),
        row(1, "opening", [("opening", int(2)), ("epoch", v(&frames[1][0], "epoch").clone()), ("genesis", g1.clone())]),
        row(1, "closing", [("opening", int(2))]),
        row(1, "copy", [("id", Value::Int(copy_launch as i64))]),
        row(copy_launch as usize, "opening", [("opening", int(1)), ("epoch", v(&frames[1][1], "epoch").clone()), ("genesis", g1.clone())]),
        row(copy_launch as usize, "begin", [("id", int(1)), ("work", text("dispatch")), ("command", cmd), ("opening", int(1))]),
        row(copy_launch as usize, "action", [("id", int(1)), ("work", text("dispatch")), ("order", v(tx, "order").clone()), ("state", v(tx, "post").clone())]),
        row(copy_launch as usize, "end", [("id", int(1)), ("work", text("dispatch")), ("fate", text("committed"))]),
        row(copy_launch as usize, "closing", [("opening", int(1))]),
        row(1, "closing", [("opening", int(1))]),
        row(1, "stop", [("lost", int(0))]),
        row(1, "exit", [("code", int(0))]),
    ], &[]);
    // Case B: copy announced, crashed before writing a single row (with single-epoch copy solve).
    let copy2 = Copy::new("k2-copy-crash-silent");
    fs::create_dir(&copy2.folder).unwrap();
    let f2 = [copy2.folder.join("s0"), copy2.folder.join("s1")];
    let mut seals2 = vec![Solve::named(&f2[0], "m").close(), Solve::named(&f2[1], "c").close()];
    for seal in &mut seals2 {
        let Value::Object(fields) = seal else { panic!() };
        fields.insert("start".into(), int(0));
    }
    let fr2: Vec<Vec<Value>> = f2.iter()
        .map(|f| scan(&fs::read(f.join("journal")).unwrap()).payloads.iter().map(|p| json::parse(p).unwrap()).collect())
        .collect();
    let (g0b, g1b) = (text(&sha256_hex(fr2[0][0].canonical().as_bytes())), text(&sha256_hex(fr2[1][0].canonical().as_bytes())));
    for (tag, extra, cw) in [
        ("silent", vec![], vec![]),
        ("no-opening", vec![row(copy_launch as usize, "stop", [("lost", int(0))])], vec![(copy_launch, [int(0), int(0)])]),
    ] {
        let mut rows = vec![
            row(1, "launch", [("nonce", text(&sha256_hex(&[1])))]),
            row(1, "opening", [("opening", int(1)), ("epoch", v(&fr2[0][0], "epoch").clone()), ("genesis", g0b.clone())]),
            row(1, "opening", [("opening", int(2)), ("epoch", v(&fr2[1][0], "epoch").clone()), ("genesis", g1b.clone())]),
            row(1, "closing", [("opening", int(2))]),
            row(1, "copy", [("id", Value::Int(copy_launch as i64))]),
        ];
        rows.extend(extra);
        rows.extend([
            row(1, "closing", [("opening", int(1))]),
            row(1, "stop", [("lost", int(0))]),
            row(1, "exit", [("code", int(0))]),
        ]);
        let (bytes, ends) = written_with_copies(&rows, &seals2, &[[int(0), int(0)]], &cw);
        let paths = [format!("stream-{tag}"), format!("ends-{tag}")].map(|name| copy2.root.join(name));
        fs::write(&paths[0], &bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        let err = evidence(&paths[0], &paths[1], &f2).expect_err(tag);
        assert_eq!(err.exit, 4, "{tag}: {}", err.detail);
    }
}

/// Part 2 never 1 & 5: a research session without its end never looks whole, an omitted research job fails the count
/// check, and valid research rows leave the solve's own order and counts completely untouched.
#[test]
fn k2_research_session_order_counts_and_unclosed_fail() {
    let copy = Copy::new("k2-research");
    fs::create_dir(&copy.folder).unwrap();
    let folder = copy.folder.join("solve");
    let mut seal = Solve::named(&folder, "main-solve").close();
    if let Value::Object(fields) = &mut seal {
        fields.insert("start".into(), int(0));
    }
    let frames: Vec<Value> = scan(&fs::read(folder.join("journal")).unwrap())
        .payloads
        .iter()
        .map(|p| json::parse(p).unwrap())
        .collect();
    let g0 = text(&sha256_hex(frames[0].canonical().as_bytes()));
    let h = |s: &str| text(&sha256_hex(s.as_bytes()));
    let base = vec![
        row(1, "launch", [("nonce", text(&sha256_hex(&[1])))]),
        row(1, "opening", [("opening", int(1)), ("epoch", v(&frames[0], "epoch").clone()), ("genesis", g0)]),
        row(1, "ropen", [("opening", int(1)), ("epoch", int(0))]),
        row(1, "rbegin", [("opening", int(1)), ("id", int(1)), ("row", h("research.archive.import")), ("command", h("c1"))]),
        row(1, "rfile", [("opening", int(1)), ("id", int(1)), ("order", int(0)), ("state", h("manifest")), ("actions", int(128))]),
        row(1, "rend", [("opening", int(1)), ("id", int(1)), ("fate", text("completed")), ("state", h("rd1")), ("last", h("manifest")), ("order", int(0)), ("actions", int(1))]),
        row(1, "rread", [("opening", int(1)), ("id", int(1)), ("row", h("research.check.report")), ("state", h("rd1")), ("last", h("run1")), ("look", int(0)), ("order", int(1)), ("actions", int(0))]),
        row(1, "rrefused", [("opening", int(1)), ("row", h("twist.apply")), ("command", h("LG3:capability.grant_mismatch"))]),
        row(1, "rclose", [("opening", int(1))]),
        row(1, "closing", [("opening", int(1))]),
        row(1, "stop", [("lost", int(0))]),
        row(1, "exit", [("code", int(0))]),
    ];
    let run_case = |tag: &str, rows: &[Value], research_count: Option<usize>| -> Result<Value, Failure> {
        let (bytes, mut ends) = written_with_copies(rows, &[seal.clone()], &[[int(0), int(0)]], &[]);
        if let Some(rc) = research_count {
            let Value::Array(launches) = change(&mut ends, "launches") else { panic!() };
            let Value::Object(works) = change(&mut launches[0], "works") else { panic!() };
            works.insert("research".into(), int(rc));
        }
        let paths = [format!("stream-{tag}"), format!("ends-{tag}")].map(|n| copy.root.join(n));
        fs::write(&paths[0], &bytes).unwrap();
        fs::write(&paths[1], ends.canonical()).unwrap();
        evidence(&paths[0], &paths[1], &[folder.clone()])
    };
    let facts = run_case("ok", &base, Some(1)).expect("whole research stream");
    let solves = v(&facts, "solves").as_array().unwrap();
    assert_eq!(v(&solves[0], "actions"), &int(0), "research rows must not shift solve actions");
    assert_eq!(v(v(v(&facts, "works"), "dispatch"), "began"), &int(0));
    // Never 1: research session without its close never looks whole.
    let no_close: Vec<Value> = base.iter().filter(|r| !is(r, "rclose")).cloned().collect();
    unprovable(run_case("no-close", &no_close, Some(1)), "research");
    // Unfinished research job at rclose never looks whole.
    let no_end: Vec<Value> = base.iter().filter(|r| !is(r, "rend")).cloned().collect();
    unprovable(run_case("no-end", &no_end, Some(1)), "research");
    // Omitted research job caught by whole count.
    unprovable(run_case("count-mismatch", &base, Some(2)), "research");
}
