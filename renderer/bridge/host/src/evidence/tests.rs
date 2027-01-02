//! The queue, the pairs and the last row, over a record of the test's own. What the host tells into it is in
//! `tests/evidence`.

use super::*;
use c600_command::{CommitRecord, Revision};
use std::io::{pipe, PipeReader};

#[cfg(unix)]
type Owned = std::os::fd::OwnedFd;
#[cfg(windows)]
type Owned = std::os::windows::io::OwnedHandle;

/// A record that lives as long as this test program, and the reader of its pipe.
pub(crate) fn recorded() -> (&'static Record, PipeReader) {
    let (reader, writer) = pipe().unwrap();
    let record = Record::over(File::from(Owned::from(writer)), 3).unwrap();
    (Box::leak(Box::new(record)), reader)
}

pub(crate) fn solve(record: &'static Record, epoch: u64) -> Solve {
    let mut solve = Solve { record: Some(record), genesis: Some([epoch as u8; 32]), opening: 0, told: 0 };
    solve.open(epoch);
    solve
}

fn rows(mut reader: PipeReader) -> Vec<Value> {
    let mut all = String::new();
    reader.read_to_string(&mut all).unwrap();
    all.lines().map(|line| json::parse(line.as_bytes()).unwrap()).collect()
}

fn number(row: &Value, name: &str) -> i64 {
    row.get(name).unwrap_or_else(|| panic!("no {name} in {}", row.canonical())).as_i64().unwrap()
}

/// Ends `record` and gives the kinds of its rows.
pub(crate) fn told(record: &Record, reader: PipeReader) -> Vec<String> {
    record.stop();
    kinds(&rows(reader))
}

fn kinds(rows: &[Value]) -> Vec<String> {
    let word = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = |row: &Value| match row.get("opening").or(row.get("id")).or(row.get("lost")) {
        Some(of) => format!("{} {}{}", word(row, "kind"), of.canonical(), word(row, "fate")),
        None => String::new(),
    };
    rows.iter().map(name).collect()
}

/// Ends `record` by a clock that only its own pauses move; how long it waited by that clock, on a busy machine or not.
fn waited(record: &Record) -> Duration {
    let begun = Instant::now();
    let at = std::cell::Cell::new(begun);
    record.stop_by(
        || at.get(),
        |pause| {
            std::thread::sleep(pause);
            at.set(at.get() + pause);
        },
    );
    at.get() - begun
}

/// Never 1: nobody reads, and more is told than the pipe and the queue hold. A call that waited would never return.
#[test]
fn a_full_queue_loses_the_record_and_keeps_nobody_waiting() {
    let (record, reader) = recorded();
    let open = solve(record, 1);
    for _ in 0..WAITING {
        open.dispatch(Some("c")).end(Fate::Completed);
    }
    drop(open);
    assert!(record.state().lost > 0);
    // An end that waited for a reader would never come back, and one that comes back waited for its patience at most.
    let (tell, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || tell.send(waited(record)));
    let waited = ended.recv_timeout(Duration::from_secs(300)).expect("the end waits for a reader");
    assert!((PATIENCE[0]..=PATIENCE[0] + PATIENCE[1] + 2 * REST).contains(&waited), "{waited:?}");
    let (mut reader, mut all) = (reader, String::new());
    reader.read_to_string(&mut all).unwrap();
    assert!(!all.contains("lost") && !all.contains("works"), "a last row, though the queue was full to the end");
    // The writer has ended and does not go on once the pipe is read.
    assert!(cfg!(not(windows)) || all.len() < 1 << 18, "{} bytes came after the end", all.len());
}

/// Never 1: the reader comes back before the end, and the last row says that rows were lost. No later row pretends to
/// follow, and the host's own counts are those of the work and not of the rows.
#[test]
fn a_reader_that_comes_late_hears_that_rows_were_lost() {
    let (record, reader) = recorded();
    let open = solve(record, 1);
    for _ in 0..WAITING {
        open.dispatch(Some("c")).end(Fate::Completed);
    }
    let reads = std::thread::spawn(move || rows(reader));
    while record
        .state()
        .out
        .as_ref()
        .unwrap()
        .0
        .try_send(Line { seq: 0, at: 0, row: Row::Closing { opening: 0 } })
        .is_err()
    {
        std::thread::sleep(REST);
    }
    open.dispatch(None).end(Fate::Refused);
    drop(open);
    // The reader is there, however late the machine lets it read: the end's patience stands still, and only a guard ends it.
    let (asked, rests) = (Instant::now(), std::cell::Cell::new(Duration::ZERO));
    record.stop_by(
        || asked,
        |pause| {
            rests.set(rests.get() + pause);
            assert!(rests.get() < Duration::from_secs(300), "the last row found no place though the reader reads");
            std::thread::sleep(pause);
        },
    );
    let mut rows = reads.join().unwrap();
    rows.retain(|row| row.get("seq") != Some(&Value::Int(0)));
    let [.., before, stop, last] = &rows[..] else { panic!("{} rows", rows.len()) };
    assert!(number(stop, "lost") > 0);
    assert!(number(stop, "seq") > number(before, "seq") + 1, "the gap shows");
    assert_eq!(number(last.get("works").unwrap(), "dispatch"), WAITING as i64 + 1);
    assert_eq!(number(last, "rows"), number(stop, "seq"));
}

/// Never 1: nobody holds the other end any more.
#[test]
fn a_dead_pipe_loses_the_record_and_ends_the_writer() {
    let (record, reader) = recorded();
    drop(reader);
    let open = solve(record, 1);
    while record.state().lost == 0 {
        open.dispatch(None).end(Fate::Completed);
    }
    let waited = waited(record);
    assert!(waited < PATIENCE[0], "nobody is waited for: {waited:?}");
}

/// Never 2 and 3: an end belongs to the work that it was given to, comes once, and comes in any case.
#[test]
fn every_work_ends_once_whatever_becomes_of_it() {
    let (record, reader) = recorded();
    let open = solve(record, 1);
    let (first, second) = (open.dispatch(Some("a")), open.dispatch(Some("b")));
    second.end(Fate::Completed);
    first.end(Fate::Failed);
    drop(open.dispatch(None));
    let closed = open.dispatch(Some("c"));
    let other = solve(record, 2);
    let (stopped, left) = (other.dispatch(None), open.dispatch(Some("d")));
    drop(open);
    // The solve ended it, so this says nothing more.
    closed.end(Fate::Committed);
    record.stop();
    drop((left, stopped, other));
    let rows = rows(reader);
    let told = [
        "opening 1",
        "begin 1",
        "begin 1",
        "end 2completed",
        "end 1failed",
        "begin 1",
        "end 3unknown_outcome",
        "begin 1",
        "opening 2",
        "begin 2",
        "begin 1",
        "end 4unknown_outcome",
        "end 6unknown_outcome",
        "closing 1",
        "end 5unknown_outcome",
        "closing 2",
        "stop 0",
        "",
    ];
    assert_eq!(kinds(&rows), told);
    assert_eq!(rows[rows.len() - 1].get("works").unwrap().canonical(), r#"{"dispatch":6,"job":0}"#);
}

/// Never 3: a receipt that is given again tells of no second action, and one that does not follow loses the record.
#[test]
fn a_receipt_acts_once_and_in_its_order() {
    let (record, reader) = recorded();
    let mut open = solve(record, 1);
    let named = |text: &str| text.to_owned();
    let revision = Revision {
        session: named("s"),
        epoch: 1,
        identity: named("i"),
        mode: "",
        head: named("e1"),
        state: 1,
        workspace: 0,
        protection: 0,
        digest: hex(&[1; 32]),
    };
    let mut answers = |event: &str, after: u64| {
        let (pre, post, revision) = (hex(&[0; 32]), hex(&[1; 32]), revision.clone());
        let commit = CommitRecord { event: named(event), pre, post, revision };
        let status = Status::Committed(commit);
        let receipt = Receipt { command: named("c"), request: named("r"), job: None, status };
        let work = open.dispatch(Some("c"));
        assert!(!open.ends(None, &[], work, Some(&receipt), after).is_told());
        open.stands(after);
        record.state().lost > 0
    };
    assert_eq!([answers("e1", 1), answers("e1", 1), answers("e3", 3)], [false, false, true]);
    drop(open);
    record.stop();
    let told = ["opening 1", "begin 1", "action 1", "end 1committed", "begin 1", "end 2completed", "begin 1"];
    assert_eq!(kinds(&rows(reader))[..7], told);
}

/// Never 6: two hosts at once, each with a solve and a thread of its own.
#[test]
fn two_hosts_share_the_numbers_of_their_launch() {
    let (record, reader) = recorded();
    let reads = std::thread::spawn(move || rows(reader));
    std::thread::scope(|scope| {
        for epoch in [1, 2] {
            scope.spawn(move || {
                for _ in 0..200 {
                    let open = solve(record, epoch);
                    open.dispatch(Some("a")).end(Fate::Completed);
                    open.begin(Kind::Job, Some("a")).end(Fate::Completed);
                }
            });
        }
    });
    record.stop();
    let mut rows = reads.join().unwrap();
    rows.pop();
    assert!(rows.iter().zip(1..).all(|(row, n)| number(row, "seq") == n && number(row, "launch") == 3));
    assert!(rows.windows(2).all(|two| number(&two[0], "at") <= number(&two[1], "at")));
    for (kind, name, work, count) in
        [("opening", "opening", None, 400), ("begin", "id", Some("dispatch"), 400), ("begin", "id", Some("job"), 400)]
    {
        let is = |row: &&Value, name: &str, of: &str| row.get(name).and_then(Value::as_str) == Some(of);
        let mine = rows.iter().filter(|row| is(row, "kind", kind) && work.is_none_or(|work| is(row, "work", work)));
        assert_eq!(mine.map(|row| number(row, name)).collect::<Vec<_>>(), (1..=count).collect::<Vec<_>>(), "{kind}");
    }
}

/// Without the variable there is no record, so none of the calls here has a queue, a thread or a clock to use: those
/// are made in [`Record::over`] alone, and the clock is read by a [`State`] and at its end alone.
#[test]
fn without_the_variable_nothing_is_built() {
    let host = || Host::new().expect("no record is wanted");
    assert!(host().0.is_none() && matches!(RECORD.get(), Some(Ok(None))));
    assert!(host().1.is_none());
    eprintln!("J4 enabled: {} bytes per queue slot, {} slots", std::mem::size_of::<Line>(), WAITING);
    let mut solve = Solve::of(Path::new("nowhere"), 0);
    solve.open(1);
    let work = solve.dispatch(Some("a"));
    assert!(solve.record.is_none() && solve.genesis.is_none() && solve.opening == 0 && !work.is_told());
    assert!(!Solve::job(None).is_told());
}

/// Every whole number of the format is exact in the driver's reader, and the clock is the one that it reads.
#[test]
fn a_digest_is_read_as_it_is_written() {
    let of = sha256(b"a");
    assert_eq!(digest(&hex(&of)), Some(of));
    assert_eq!([digest("ab"), digest(&"g".repeat(64)), digest(&"é".repeat(32))], [None; 3]);
    let (first, second) = (os::now(), os::now());
    assert!(0 < first && first <= second);
}

/// What a test of its own program is told: that it is the one that plays.
#[cfg(windows)]
const PLAYS: &str = "M600_EVIDENCE_TEST";

/// Plays `play` in the program that [`own_rows`] started for it, with a host over it. In this one the test does nothing.
#[cfg(windows)]
pub(crate) fn own_program(name: &str, play: impl FnOnce()) {
    use std::os::windows::io::AsRawHandle;
    if std::env::var(PLAYS).is_ok_and(|plays| plays.ends_with(name)) {
        if std::env::var_os(VARIABLE).is_none() {
            std::env::set_var(VARIABLE, format!("7 {}", io::stdin().as_raw_handle() as usize));
        }
        let host = Host::new().expect("a record");
        play();
        drop(host);
    }
}

/// The rows of the test `name`, which this program plays again in one of its own. It gets the pipe as its input, or by the
/// `variable` that the handle of the pipe makes.
#[cfg(windows)]
pub(crate) fn own_rows(name: &str, variable: Option<fn(usize) -> String>) -> Vec<Value> {
    use std::os::windows::io::AsRawHandle;
    let (reader, writer) = pipe().unwrap();
    let mut program = std::process::Command::new(std::env::current_exe().unwrap());
    program.args(["--exact", name, "--nocapture", "--test-threads=1"]).env(PLAYS, name).stdout(std::process::Stdio::null());
    let writer = match variable {
        Some(of) => {
            program.env(VARIABLE, of(writer.as_raw_handle() as usize)).stdin(std::process::Stdio::null());
            Some(writer)
        }
        None => {
            program.stdin(writer);
            None
        }
    };
    let child = program.stderr(std::process::Stdio::piped()).spawn().unwrap();
    // The command has a copy of the pipe.
    drop(program);
    // A pipe holds few rows, and the program waits for its reader.
    let reads = std::thread::spawn(move || rows(reader));
    let ended = child.wait_with_output().unwrap();
    drop(writer);
    let rows = reads.join().unwrap();
    assert!(ended.status.success(), "{name}: {}: {}: {rows:?}", ended.status, String::from_utf8_lossy(&ended.stderr));
    rows
}

#[cfg(windows)]
#[test]
fn fetched_pipe() {
    own_program("fetched_pipe", || Solve::job(None).end(Fate::Completed));
}

/// Never: a copy has the pipe by a handle that another child of its parent could inherit too. It takes it from its parent by itself.
#[cfg(windows)]
#[test]
fn a_copy_fetches_the_pipe_from_its_parent() {
    let rows = own_rows("evidence::tests::fetched_pipe", Some(|pipe| format!("30064771073 {pipe} {}", std::process::id())));
    let last = rows.last().unwrap();
    assert_eq!((number(last, "launch"), number(last, "rows")), (7 << 32 | 1, 3));
}

#[cfg(windows)]
#[test]
fn ended_copies() {
    own_program("ended_copies", || {
        for (copy, fate, code) in [(1, Fate::Completed, 0), (2, Fate::Cancelled, 0), (3, Fate::Failed, 0xC000_0005), (4, Fate::Refused, 0)] {
            m6h_evidence(12, 7 << 32 | copy, 0);
            m6h_evidence(16, 7 << 32 | copy, fate as u64 | code << 8);
        }
    });
}

#[cfg(windows)]
#[test]
fn presses_behind_runs() {
    own_program("presses_behind_runs", || {
        let mut open = Solve { genesis: Some([1; 32]), ..Solve::default() };
        open.open(1);
        let run = |command: &str, ticket: Option<u64>, repeat: bool, row: &str| {
            let work = open.dispatch(Some(command));
            let key = crate::results::KeyInput { chord: "F6".to_owned(), repeat, ticket };
            work.route(ticket.map(|_| &key), None, row, &Value::Null, Some(command));
            work.end(Fate::Completed);
        };
        // The window names the ticket's press after the run was sent, or before it; the presses since then are of other acts.
        run("late", Some(5), false, "tool.a.b");
        assert_eq!(behind("late"), 0, "a ticket that nobody named yet has no press");
        m6h_evidence(1, 77, 0);
        m6h_evidence(2, 41, 5);
        m6h_evidence(2, 42, 6);
        run("early", Some(6), false, "tool.a.b");
        run("button", None, false, "tool.a.b");
        m6h_evidence(8, 0, 0);
        run("nobody", None, false, "tool.a.b");
        run("held", Some(6), true, "tool.a.b");
        run("another row", Some(6), false, "filter.apply");
        let told = ["late", "early", "button", "nobody", "held", "another row", "unknown"].map(behind);
        assert_eq!(told, [41, 42, 77, 0, 0, 0, 0]);
    });
}

/// Never: what a script asks the window for is told as the act of nobody, or of another press than the one that ran the script.
#[cfg(windows)]
#[test]
fn a_run_keeps_the_press_that_began_it() {
    let rows = own_rows("evidence::tests::presses_behind_runs", None);
    assert_eq!(rows.iter().filter(|row| row.get("kind") == Some(&text("dispatch"))).count(), 6);
}

/// What the window tells of an arrangement before it stores it: the press that changed it, and the sum of what that changed.
#[cfg(windows)]
#[test]
fn told_arrangements() {
    own_program("told_arrangements", || {
        let mut open = Solve { genesis: Some([1; 32]), ..Solve::default() };
        open.open(1);
        let sends = |row: &str, args: Value| {
            let work = open.dispatch(Some("c"));
            work.route(None, None, row, &args, Some("c"));
            work.end(Fate::Completed);
        };
        let layout = |body: Value| json::object([("layout", body)]);
        let stores = || sends("work.layout.set", layout(json::object([("hand1", text("AAAAYWJj"))])));
        let tells = |press: u64, parts: u64| m6h_evidence(17, press, parts);
        for (press, parts) in [1, 2, 4, 8, 16, 36, 0].into_iter().enumerate() {
            tells(press as u64 + 11, parts);
            stores();
        }
        // Nobody told of this one.
        stores();
        // No press is known of this one, and what it changed is.
        tells(0, 4);
        stores();
        // Another row comes between, and the word before the last one was of an arrangement that never went out.
        tells(21, 1);
        tells(22, 36);
        sends("timer.pause", Value::Null);
        stores();
        // A change that was prepared says by itself what it is, and takes nothing that was told of an arrangement.
        tells(23, 8);
        sends(
            "work.layout.set",
            layout(json::object([("digest", text("d")), ("id", Value::Int(1)), ("revision", Value::Int(1))])),
        );
        stores();
    });
}

/// Never: a part that the window told and no row has, a press or a part of an earlier arrangement in the row of a later one or in any
/// other row, and a part of an arrangement of which nobody told.
#[cfg(windows)]
#[test]
fn each_stored_arrangement_has_its_own_parts() {
    let rows = own_rows("evidence::tests::told_arrangements", None);
    let has = |row: &Value, name: &str| row.get(name).map(|_| number(row, name));
    let (parts, press) = ("layout_parts", "layout_press");
    let routes = rows.iter().filter(|row| row.get("kind") == Some(&text("dispatch")));
    let told: Vec<_> = routes.map(|row| (has(row, press), has(row, parts))).collect();
    let each = [1, 2, 4, 8, 16, 36, 0].into_iter().enumerate().map(|(at, parts)| (Some(at as i64 + 11), Some(parts)));
    let then = [(None, None), (None, Some(4)), (None, None), (Some(22), Some(36)), (None, None), (None, None)];
    assert_eq!(told, each.chain(then).collect::<Vec<_>>());
    let others = rows.iter().filter(|row| row.get("kind") != Some(&text("dispatch")));
    assert!(others.into_iter().all(|row| has(row, parts).is_none() && has(row, press).is_none()));
    assert_eq!(rows.iter().find_map(|row| row.get("lost")), Some(&Value::Int(0)));
}

/// Never: a copy that died, was asked to close with the program or never started stands in the record as one that the solver closed.
#[cfg(windows)]
#[test]
fn the_record_tells_how_each_copy_ended() {
    let rows = own_rows("evidence::tests::ended_copies", None);
    let ends: Vec<_> = rows.iter().filter(|row| row.get("kind") == Some(&text("outcome"))).map(|row| {
        (number(row, "id") & 0xFFFF_FFFF, row.get("fate").and_then(Value::as_str).unwrap(), number(row, "code"))
    }).collect();
    assert_eq!(ends, [(1, "completed", 0), (2, "cancelled", 0), (3, "failed", 0xC000_0005), (4, "refused", 0)]);
    assert_eq!(rows.iter().find_map(|row| row.get("lost")), Some(&Value::Int(0)));
}

/// Never: a program that was told to keep a record goes on without one, or a later host of a program whose record is closed.
#[test]
fn no_host_stands_without_the_record_that_it_was_told_to_keep() {
    for given in ["", "7", "7 x", "x 7", "7 0", "7 5 x", "7 5 0", "7 5 4 4"] {
        assert!(matches!(begin(given), None), "{given:?}");
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        // A number that means another thing by now: the rows would go into that file.
        let mut file = File::open(std::env::current_exe().unwrap()).unwrap();
        let number = file.as_raw_handle() as usize;
        for given in [format!("7 {number} {}", std::process::id()), format!("7 {number}")] {
            assert!(begin(&given).is_none(), "{given:?}: a file is taken for the pipe");
            assert_eq!(file.read(&mut [0; 2]).ok(), Some(2), "{given:?}: a file that is not the record's was closed");
        }
    }
    let (record, reader) = recorded();
    let first = Host::over(Some(record)).expect("the first host");
    drop(Host::over(Some(record)).expect("one beside it"));
    drop(first);
    assert!(Host::over(Some(record)).is_err(), "a host after the last row");
    assert_eq!(told(record, reader), ["stop 0", ""]);
    assert!(Host::over(None).is_ok_and(|host| host.0.is_none()));
}

/// Part 1: two writers sharing one pipe never tear a row, every write fits in one pipe buffer, and a copy's launch
/// carries its launch ID on its summary line; without M600_EVIDENCE `m6h_evidence(12, ...)` does nothing.
#[test]
fn two_writers_share_one_pipe_without_tearing_rows() {
    assert!(PART <= 4096, "PART ({PART}) exceeds PIPE_BUF so concurrent writes can interleave mid-row");
    let (mut reader, writer) = pipe().unwrap();
    let writer2 = writer.try_clone().unwrap();
    let main = Box::leak(Box::new(Record::over(File::from(Owned::from(writer)), 1).unwrap()));
    let copy_launch = (1u64 << 32) | 1;
    let copy = Box::leak(Box::new(Record::over(File::from(Owned::from(writer2)), copy_launch).unwrap()));
    let drain = std::thread::spawn(move || {
        let mut all = String::new();
        reader.read_to_string(&mut all).unwrap();
        all
    });
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let s = solve(main, 1);
            for _ in 0..400 {
                s.dispatch(Some("m")).end(Fate::Completed);
            }
            drop(s);
            main.stop();
        });
        scope.spawn(|| {
            let s = solve(copy, 2);
            for _ in 0..400 {
                s.dispatch(Some("c")).end(Fate::Completed);
            }
            drop(s);
            copy.stop();
        });
    });
    let all = drain.join().unwrap();
    assert!(all.ends_with('\n'));
    let parsed: Vec<Value> = all.lines().map(|l| {
        let v = json::parse(l.as_bytes()).unwrap_or_else(|_| panic!("torn line: {l}"));
        assert_eq!(v.canonical(), l);
        v
    }).collect();
    let summaries: Vec<&Value> = parsed.iter().filter(|v| v.get("works").is_some()).collect();
    assert_eq!(summaries.len(), 2);
    assert!(summaries.iter().any(|v| v.get("launch") == Some(&Value::Int(copy_launch as i64))),
        "copy summary line must carry its launch id");
    // Without M600_EVIDENCE, reporting a copy launch does nothing.
    m6h_evidence(12, copy_launch, 0);
}

/// Part 2 (Never 6 & 7): research never unconditionally loses the record in lib.rs, gates all extra work on
/// evidence::active(), and never hashes files on the frame thread.
#[test]
fn research_evidence_no_work_without_variable_and_no_frame_hashing() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let lib = std::fs::read_to_string(dir.join("lib.rs")).unwrap();
    assert!(
        !lib.contains("research::revision(&shell.research).is_some()"),
        "lib.rs still unconditionally loses the record whenever a research session is open"
    );
    let research = std::fs::read_to_string(dir.join("research.rs")).unwrap();
    let prod = research.split("#[cfg(test)]").next().unwrap();
    assert!(prod.contains("evidence::active()"), "research.rs must gate evidence file gathering on evidence::active()");
    assert!(!prod.contains("std::fs::read"), "research.rs must never read files directly on the frame thread");
    assert!(!prod.contains("c600_digest::sha256("), "research.rs must not re-hash files on the frame thread");
}

/// A document service for the exit row alone, which lets the solver leave or, for its unsaved text, does not.
struct Leave(bool);

macro_rules! not_here {
    ($($name:ident($($of:ty),*) -> $gives:ty;)*) => {
        $(fn $name(&mut self, $(_: $of),*) -> Result<$gives, LayerError> {
            Err(LayerError::new("test:not_here", "not in this test"))
        })*
    };
}

impl c600_command::Documents for Leave {
    not_here! {
        create(c600_command::DocumentKind) -> Value;
        open(&str) -> Value;
        save(&str) -> Value;
        save_as(&str, &str) -> Value;
        compile(&str) -> Value;
        close(&str, bool) -> Value;
        check(&str) -> Value;
        reserve(c600_command::LogFormat, &str) -> c600_command::Reserved;
        export_reserved(&c600_command::Reserved) -> Value;
        import_plan(&c600_command::CheckedFile) -> c600_command::ImportPlan;
        checkpoint() -> String;
    }

    fn exit(&mut self) -> Result<Value, LayerError> {
        self.0.then(|| json::object([])).ok_or_else(|| LayerError::new("test:unsaved", "unsaved text"))
    }
}

/// The seconds of the solve's clock, which its own worker reads too.
struct Watch(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl c600_command::Clock for Watch {
    fn now(&self) -> Duration {
        Duration::from_secs(self.0.load(std::sync::atomic::Ordering::Relaxed))
    }
}

struct Timed {
    turns: crate::turns::Turns,
    seconds: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Timed {
    fn send(&mut self, row: &str) {
        let _ = self.turns.send(row, json::object([])).unwrap();
    }

    fn refuses_exits(&mut self) {
        self.turns.layer().unwrap().set_documents(Box::new(Leave(false)));
    }

    /// Whether the next exit is the end of the session, as the host's own close says it ([`c600_command::CommandLayer::leave`]).
    fn leaves(&mut self, leaves: bool) {
        self.turns.layer().unwrap().leave(leaves);
    }

    fn runs(&mut self) -> bool {
        self.turns.layer().unwrap().timer_open()
    }
}

/// Plays a solve of its own, whose exits end the session, and gives how its record tells every command: the actions and the
/// end, and for a refusal whether it changed something. The record lost nothing, and its actions are those of the journal, each once.
fn timed(name: &str, play: impl FnOnce(&mut Timed)) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let (assets, menu) = (root.join("assets"), root.join("research/jumbling/fixtures/wj-I_a.json"));
    let folder = std::env::current_exe().unwrap().with_file_name(format!("j9-{name}-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let kernel = std::sync::Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    let turns = crate::turns::Turns::open(kernel, &assets, &folder, &menu, crate::turns::Puzzle::JumbleOff).unwrap();
    let mut timed = Timed { turns, seconds: Default::default() };
    let (record, reader) = recorded();
    timed.turns.solve = solve(record, 1);
    let layer = timed.turns.layer().unwrap();
    layer.set_clock(Box::new(Watch(timed.seconds.clone())));
    layer.set_documents(Box::new(Leave(true)));
    timed.leaves(true);
    play(&mut timed);
    drop(timed);
    record.stop();
    let rows = rows(reader);
    let word = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut actions = Vec::new();
    for row in rows.iter().filter(|row| word(row, "kind") == "action") {
        actions.push((number(row, "order"), word(row, "state")));
    }
    let frames = c600_session::journal::scan(&std::fs::read(folder.join("journal")).unwrap()).payloads;
    std::fs::remove_dir_all(folder).unwrap();
    let durable = frames.iter().map(|frame| json::parse(frame).unwrap()).filter_map(|frame| {
        let tx = frame.get("transaction")?;
        Some((number(tx, "order"), word(tx, "post")))
    });
    assert_eq!(rows.iter().find_map(|row| row.get("lost")?.as_i64()), Some(0), "{name}: the record lost something");
    assert_eq!(actions, durable.collect::<Vec<_>>(), "{name}: the rows and the journal");
    let of = |row: &Value| match &*word(row, "kind") {
        "action" => Some(format!("{} action {}", number(row, "id"), number(row, "order"))),
        "refused" => Some(format!("{} changed {}", number(row, "id"), number(row, "actions"))),
        "end" => Some(format!("{} {}", number(row, "id"), word(row, "fate"))),
        _ => None,
    };
    rows.iter().filter_map(of).collect()
}

const START: &str = "session.timer.start";
const EXIT: &str = "app.exit";

/// Never: a record that an exit loses, because it paused the running time and no row said so; and a pause that is told twice.
#[test]
fn an_exit_tells_once_that_it_paused_the_time() {
    let told = timed("exit", |solve| {
        for row in [START, EXIT, EXIT] {
            solve.send(row);
        }
    });
    assert_eq!(told, ["1 action 1", "1 completed", "2 action 2", "2 completed", "3 completed"]);
}

/// Never: a lost record, or a second pause, when the exit is refused after it paused the time. The pause is no change that the
/// refused exit made to the solve.
#[test]
fn an_exit_that_is_refused_after_its_pause_tells_the_pause_once() {
    let told = timed("refused", |solve| {
        solve.refuses_exits();
        for row in [START, EXIT, EXIT] {
            solve.send(row);
        }
        assert!(!solve.runs());
    });
    let (start, exit, again) = (["1 action 1", "1 completed"], ["2 changed 0", "2 action 2", "2 failed"], ["3 changed 0", "3 refused"]);
    assert_eq!(told, [&start[..], &exit, &again].concat());
}

/// Never: a pause that is told of an exit that paused nothing, because no time ran, because the exit was refused before the
/// pause, or because the pause could not be written.
#[test]
fn an_exit_that_paused_nothing_tells_no_pause() {
    let still = timed("still", |solve| {
        solve.refuses_exits();
        solve.send(EXIT);
    });
    assert_eq!(still, ["1 changed 0", "1 refused"]);
    let gate = timed("gate", |solve| {
        solve.send(START);
        let _ = solve.turns.send(EXIT, json::object([("now", Value::Bool(true))])).unwrap();
        assert!(solve.runs(), "refused for its form, before the pause");
    });
    assert_eq!(gate, ["1 action 1", "1 completed", "2 changed 0", "2 refused"]);
    let unwritten = timed("unwritten", |solve| {
        solve.send(START);
        c600_session::command_store::fail_journal_sync(1, false);
        solve.send(EXIT);
        assert!(solve.runs(), "the pause was not written");
    });
    assert_eq!(unwritten, ["1 action 1", "1 completed", "2 completed"]);
    let asked = timed("asked", |solve| {
        solve.leaves(false);
        solve.send(START);
        solve.send(EXIT);
        assert!(solve.runs(), "the solver may still stay");
    });
    assert_eq!(asked, ["1 action 1", "1 completed", "2 completed"]);
}

/// Never: a lost record of what the host does with the time by itself: it starts it again behind a close that is refused, and
/// stops it as it goes behind an exit that no close followed.
#[test]
fn the_time_that_the_host_starts_and_stops_by_itself_is_told() {
    let told = timed("again", |solve| {
        solve.refuses_exits();
        solve.send(START);
        solve.send(EXIT);
        solve.leaves(false);
        solve.turns.invoke(START, json::object([])).unwrap();
        assert!(solve.runs());
        solve.turns.invoke("session.timer.stop", json::object([])).unwrap();
    });
    let (start, exit) = (["1 action 1", "1 completed"], ["2 changed 0", "2 action 2", "2 failed"]);
    let (again, gone) = (["3 action 3", "3 completed"], ["4 action 4", "4 completed"]);
    assert_eq!(told, [&start[..], &exit, &again, &gone].concat());
}

/// Never: a lost record when a command pauses the time first and then lands an action of its own.
#[test]
fn a_pause_before_another_action_is_told_before_it() {
    let told = timed("before", |solve| {
        solve.send(START);
        // The clock stood still for longer than a run of the time may: the next start pauses the old stretch first.
        solve.seconds.store(3600, std::sync::atomic::Ordering::Relaxed);
        solve.send(START);
    });
    assert_eq!(told, ["1 action 1", "1 completed", "2 action 2", "2 action 3", "2 completed"]);
}
