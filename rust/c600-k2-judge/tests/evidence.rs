//! J1: the private stream of a run against ends that were kept apart from it. The rows are written here as the program
//! and the driver would write them, beside real solves; the counts of the ends come from the work itself.
mod support;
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
        for tx in frames[starts[*nth]..end].iter().filter_map(|frame| frame.get("transaction")) {
            let id = v(tx, "command").as_str().unwrap();
            let id = if v(tx, "row") == &text("session.rollback") { id.rsplit_once('#').unwrap().0 } else { id };
            match commands.last_mut() {
                Some((last, steps)) if *last == id => steps.push(tx),
                _ => commands.push((id, vec![tx])),
            }
        }
        for (id, steps) in commands {
            // A command that started a job is answered before the job's action lands.
            if v(steps[0], "job") == &Value::Null {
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
        Self { copy, seals, folders, rows, works: vec![first, last] }
    }

    /// The ends of a run whose stream has these rows. What began comes from where it began.
    fn ends(&self, rows: &[Value]) -> Value {
        let mut launches = written(rows).1;
        for (launch, [dispatch, job]) in launches.iter_mut().zip(&self.works) {
            let Value::Object(fields) = launch else { panic!() };
            fields.insert("works".into(), object([("dispatch", dispatch.clone()), ("job", job.clone())]));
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
    let twice = |rows: &mut Vec<Value>| rows.insert(3, rows[2].clone());
    let mut rows = run.rows.clone();
    twice(&mut rows);
    refused(run.told(&rows), "begins twice");
    // The bounds: the work that goes on at once, the solves, and the whole, before a byte of it is read.
    let mut rows = run.rows.clone();
    let begun = |id| [("command", Value::Null), ("id", int(id)), ("opening", int(0)), ("work", text("job"))];
    rows.splice(1..1, (1..=4097).map(|id| row(1, "begin", begun(id))));
    refused(run.told(&rows), "more work at once");
    let mut many = ends.clone();
    *change(&mut many, "solves") = Value::Array(vec![run.seals[0].clone(); 65]);
    refused(run.read(&whole, &many, &vec![run.folders[0].clone(); 65]), "more solves");
    let path = run.copy.root.join("long");
    fs::File::create(&path).unwrap().set_len((256 << 20) + 1).unwrap();
    refused(evidence(&path, &run.copy.root.join("ends"), &run.folders), "the whole stream is too long");
}
