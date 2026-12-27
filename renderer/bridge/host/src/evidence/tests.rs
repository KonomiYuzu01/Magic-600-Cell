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
fn recorded() -> (&'static Record, PipeReader) {
    let (reader, writer) = pipe().unwrap();
    let record = Record::over(File::from(Owned::from(writer)), 3).unwrap();
    (Box::leak(Box::new(record)), reader)
}

fn solve(record: &'static Record, epoch: u64) -> Solve {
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

fn kinds(rows: &[Value]) -> Vec<String> {
    let word = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = |row: &Value| match row.get("opening").or(row.get("id")).or(row.get("lost")) {
        Some(of) => format!("{} {}{}", word(row, "kind"), of.canonical(), word(row, "fate")),
        None => String::new(),
    };
    rows.iter().map(name).collect()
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
    let asked = Instant::now();
    record.stop();
    assert!(asked.elapsed() < Duration::from_secs(2), "{:?}", asked.elapsed());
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
    record.stop();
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
    let asked = Instant::now();
    record.stop();
    assert!(asked.elapsed() < PATIENCE[0], "nobody is waited for");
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
        assert!(!open.ends(&[], work, Some(&receipt), after).is_told());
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
    assert!(Host::new().0.is_none() && matches!(RECORD.get(), Some(None)));
    assert!(Host::new().1.is_none());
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
