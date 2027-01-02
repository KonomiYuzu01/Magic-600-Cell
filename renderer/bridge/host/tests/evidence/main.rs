//! K2 J3: the host's half of the private record of a run, as a driver reads it. Each scene runs in a program of its
//! own, this one started again, which inherits the writing end of a pipe; the rows are held against the receipts that the
//! scene saw and against the journals that it left. Fixture outcomes over the fake core: no window and no GPU.
#![cfg(windows)]

#[path = "../../../tests/common/mod.rs"]
mod common;
#[path = "../clock/mod.rs"]
mod clock;
#[path = "../../../tests/older/mod.rs"]
mod older;
mod scenes;

use std::collections::BTreeMap;
use std::io::{pipe, BufRead, BufReader, PipeReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};

/// What a scene is told by its parent.
const SCENE: &str = "M600_SCENE";
const ROOT: &str = "M600_SCENE_ROOT";
const RECORDED: &str = "M600_SCENE_RECORDED";
/// The line of the scene's output that holds a value for the parent.
const SAYS: &str = "@@ ";

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |v, k| v.get(k).unwrap_or_else(|| panic!("no {k} in {}", value.canonical())))
}

fn word<'a>(value: &'a Value, keys: &str) -> &'a str {
    at(value, keys).as_str().unwrap_or_else(|| panic!("{keys} is no text in {}", value.canonical()))
}

fn number(value: &Value, keys: &str) -> i64 {
    at(value, keys).as_i64().unwrap_or_else(|| panic!("{keys} is no number in {}", value.canonical()))
}

/// The program of the scene: this test program, with that one test.
#[test]
fn scene() {
    if let Ok(name) = std::env::var(SCENE) {
        scenes::play(&name, Path::new(&std::env::var_os(ROOT).expect("a place for the scene")));
    }
}

/// A folder of the build's own, gone at the end.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("j3-{name}-{}", std::process::id()));
        std::fs::create_dir(&place).expect("a new folder");
        Place(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Starts the scene `name`, with the writing end of a pipe if it is recorded.
fn start(name: &str, place: &Place, recorded: bool) -> (Child, Option<PipeReader>) {
    let mut program = Command::new(std::env::current_exe().expect("this program"));
    program.args(["--exact", "scene", "--nocapture", "--test-threads=1"]);
    program.env(SCENE, name).env(ROOT, &place.0).stdout(Stdio::piped()).stdin(Stdio::null());
    let reader = recorded.then(|| {
        let (reader, writer) = pipe().expect("a pipe");
        program.stdin(writer).env(RECORDED, "1");
        reader
    });
    (program.spawn().expect("the scene starts"), reader)
}

/// What came of a scene: the lines of its record, what it said, and how it ended.
struct Told {
    lines: Vec<Value>,
    said: Vec<Value>,
    code: Option<i32>,
}

fn heard(mut child: Child) -> (Vec<Value>, Option<i32>) {
    let mut said = Vec::new();
    for line in BufReader::new(child.stdout.take().expect("its output")).lines() {
        // The test harness may have begun the line.
        if let Some((_, value)) = line.expect("text").split_once(SAYS) {
            said.push(json::parse(value.as_bytes()).expect("a value"));
        }
    }
    (said, child.wait().expect("its end").code())
}

fn told(name: &str, place: &Place) -> Told {
    let (child, reader) = start(name, place, true);
    let mut reader = reader.expect("a pipe");
    let reads = std::thread::spawn(move || {
        let mut all = String::new();
        reader.read_to_string(&mut all).expect("the record");
        all
    });
    let (said, code) = heard(child);
    let all = reads.join().expect("the reader");
    assert!(all.is_empty() || all.ends_with('\n'), "a line is cut");
    let parse = |line: &str| {
        let value = json::parse(line.as_bytes()).expect("a line is JSON");
        assert_eq!(value.canonical(), line, "a line is canonical");
        value
    };
    Told { lines: all.lines().map(parse).collect(), said, code }
}

/// A piece of work, as the rows tell it.
#[derive(Clone, Debug, PartialEq)]
struct Work {
    kind: String,
    opening: i64,
    command: Option<String>,
    actions: Vec<(i64, String)>,
    fate: String,
}

/// The record without its last line, checked for its form: the numbers, the places and the words of the format, each
/// work with one begin and one end inside its opening, and the counts of the last line.
fn works(told: &Told) -> Vec<Work> {
    let (last, rows) = told.lines.split_last().expect("a record");
    let mut works: BTreeMap<(String, i64), Work> = BTreeMap::new();
    let (mut order, mut open, mut openings, mut clock) = (Vec::new(), Vec::new(), 0, 0);
    let mut begun = BTreeMap::from([("dispatch".to_owned(), 0), ("job".to_owned(), 0)]);
    for (seq, row) in rows.iter().enumerate() {
        let kind = word(row, "kind");
        let own: &[&str] = match kind {
            "opening" => &["epoch", "genesis", "opening"],
            "closing" => &["opening"],
            "begin" => &["command", "id", "opening", "work"],
            "action" => &["id", "order", "state", "work"],
            "end" => &["fate", "id", "work"],
            "stop" => &["lost"],
            "press" => &["id"],
            "pressed" => &["id", "press"],
            "dispatch" if row.get("layout_press").or(row.get("layout_parts")).is_some() => {
                assert_eq!(word(row, "row"), sha256_hex(b"work.layout.set"), "only a stored layout says what changed, and by which input");
                match row.get("layout_press") {
                    Some(_) => &["id", "press", "events", "row", "previews", "look", "decision", "layout_press", "layout_parts"],
                    None => &["id", "press", "events", "row", "previews", "look", "decision", "layout_parts"],
                }
            }
            "dispatch" => &["id", "press", "events", "row", "previews", "look", "decision"],
            "refused" => &["id", "work", "command", "press", "actions"],
            "previews" => &["opening", "id", "order", "state", "command", "last", "actions"],
            "look" => &["previews"],
            "handed" => &["opening", "order", "id"],
            "done" => &["id", "state"],
            "frame" => &["epoch", "id", "row", "frame", "order", "previews", "state", "actions"],
            "delivery" => &["epoch", "id", "row", "frame"],
            "past" => &["epoch", "id", "row", "frame", "order", "state"],
            "state" => &["opening", "end", "state"],
            "copy" => &["id"],
            "outcome" => &["id", "fate", "code"],
            "ropen" => &["opening", "epoch"],
            "rclose" => &["opening"],
            "rbegin" => &["opening", "id", "row", "command"],
            "rfile" => &["opening", "id", "order", "state", "actions"],
            "rend" => &["opening", "id", "fate", "state", "last", "order", "actions"],
            "rread" => &["opening", "id", "row", "state", "last", "look", "order", "actions"],
            "rrefused" => &["opening", "row", "command"],
            "overlay" => &["last", "look", "rows", "state"],
            "counted" => &["id", "row", "state", "rows", "events", "last"],
            "checked" => &["id", "last", "actions"],
            "saved" => &["id", "row", "last"],
            "located" => &["id", "look", "order", "state", "press"],
            "help" => &["press", "row"],
            "view" => &["row", "look"],
            "density" => &["press", "was", "now"],
            other => panic!("a row of the kind {other}"),
        };
        let mut names = [own, &["at", "from", "kind", "launch", "seq"]].concat();
        names.sort_unstable();
        assert_eq!(row.as_object().expect("a body").keys().collect::<Vec<_>>(), names);
        assert_eq!((number(row, "seq"), number(row, "launch"), word(row, "from")), (seq as i64 + 1, 7, "host"));
        assert!(number(row, "at") >= clock, "the clock runs back");
        clock = number(row, "at");
        let key = || (word(row, "work").to_owned(), number(row, "id"));
        match kind {
            "opening" => {
                openings += 1;
                assert_eq!(number(row, "opening"), openings);
                open.push(openings);
            }
            "closing" => {
                let of = number(row, "opening");
                assert!(
                    !order.iter().any(|key| works[key].opening == of && works[key].fate.is_empty()),
                    "work goes on"
                );
                open.remove(open.iter().position(|open| *open == of).expect("it is open"));
            }
            "begin" => {
                let (key, opening) = (key(), number(row, "opening"));
                let count = begun.get_mut(&key.0).expect("a kind of work");
                *count += 1;
                assert!(key.1 == *count && (opening == 0 || open.contains(&opening)), "{}", row.canonical());
                let command = at(row, "command").as_str().map(str::to_owned);
                let (actions, fate) = (Vec::new(), String::new());
                order.push(key.clone());
                works.insert(key.clone(), Work { kind: key.0, opening, command, actions, fate });
            }
            "action" => {
                let work = works.get_mut(&key()).expect("work that began");
                assert!(work.fate.is_empty() && work.opening != 0, "{}", row.canonical());
                work.actions.push((number(row, "order"), word(row, "state").to_owned()));
            }
            "end" => {
                let work = works.get_mut(&key()).expect("work that began");
                assert!(work.fate.is_empty(), "a second end: {}", row.canonical());
                work.fate = word(row, "fate").to_owned();
                let landed = !work.actions.is_empty();
                assert!(work.fate != "committed" || landed, "{work:?}");
                assert!(work.fate != "refused" || !landed, "{work:?}");
                assert!(work.fate != "running" || work.kind == "dispatch", "{work:?}");
            }
            "stop" => assert!(seq + 1 == rows.len() && open.is_empty(), "the last row"),
            _ => {}
        }
    }
    let end = rows.last().expect("a row");
    assert_eq!(word(end, "kind"), "stop");
    assert!(works.values().all(|work| !work.fate.is_empty()), "work without an end");
    assert_eq!(
        (number(last, "rows"), word(last, "last")),
        (rows.len() as i64, &*sha256_hex(end.canonical().as_bytes()))
    );
    let mut counts: BTreeMap<String, Value> =
        begun.into_iter().map(|(kind, count)| (kind, Value::Int(count))).collect();
    let r_begun = rows.iter().filter(|r| word(r, "kind") == "rbegin").count() as i64;
    if r_begun > 0 {
        counts.insert("research".to_owned(), Value::Int(r_begun));
    }
    assert_eq!(at(last, "works"), &Value::Object(counts), "what the host counted itself");
    order.into_iter().map(|key| works.remove(&key).expect("a work")).collect()
}

/// [`works`] of a record that lost nothing.
fn whole(told: &Told) -> Vec<Work> {
    assert_eq!(told.code, Some(0));
    let works = works(told);
    assert_eq!(number(&told.lines[told.lines.len() - 2], "lost"), 0);
    works
}

/// The frames of a journal, each with its digest.
fn frames(journal: &[u8]) -> Vec<(String, Value)> {
    let payloads = c600_session::journal::scan(journal).payloads.into_iter();
    payloads.map(|frame| (sha256_hex(&frame), json::parse(&frame).expect("a frame"))).collect()
}

/// Holds the openings and the actions of a record against the journal in `folder`, in both directions.
fn journal(told: &Told, folder: &Path) {
    let bytes = std::fs::read(folder.join("journal")).expect("a journal");
    let frames = frames(&bytes);
    let (genesis, mut found) = (&frames[0].0, Vec::new());
    for (_, frame) in &frames {
        if let Some(epoch) = frame.get("epoch") {
            found.push(format!("epoch {}", epoch.canonical()));
        } else if let Some(tx) = frame.get("transaction") {
            let command = word(tx, "command");
            let command = match word(tx, "row") {
                "session.rollback" => command.rsplit_once('#').unwrap().0,
                "file.box.set" => command.strip_suffix("#box").unwrap_or(command),
                _ => command,
            };
            let command = sha256_hex(command.as_bytes());
            found.push(format!("{} {command} {}", number(tx, "order"), word(tx, "post")));
        }
    }
    let (mut mine, mut commands, mut rows) = (Vec::new(), BTreeMap::new(), Vec::new());
    for row in &told.lines[..told.lines.len() - 1] {
        match word(row, "kind") {
            "opening" if word(row, "genesis") == genesis.as_str() => {
                mine.push(number(row, "opening"));
                rows.push(format!("epoch {}", number(row, "epoch")));
            }
            "begin" if mine.contains(&number(row, "opening")) => {
                commands.insert((word(row, "work"), number(row, "id")), at(row, "command").clone());
            }
            "action" => {
                if let Some(command) = commands.get(&(word(row, "work"), number(row, "id"))) {
                    let command = command.as_str().expect("an action of a command");
                    rows.push(format!("{} {command} {}", number(row, "order"), word(row, "state")));
                }
            }
            _ => {}
        }
    }
    assert_eq!(rows, found, "the record and the journal of {}", folder.file_name().unwrap().to_string_lossy());
}

/// Every receipt that names a command has the one work that ended with it, and that work's fate says the same.
fn receipts(told: &Told, works: &[Work]) -> usize {
    let mut seen = 0;
    for receipt in told.said.iter().filter(|said| said.get("sequence").is_some()) {
        let Some(command) = at(receipt, "command").as_str() else { continue };
        if word(receipt, "source") == "session" {
            continue;
        }
        seen += 1;
        let command = sha256_hex(command.as_bytes());
        let mine: Vec<_> = works.iter().filter(|work| work.command.as_ref() == Some(&command)).collect();
        assert_eq!(mine.iter().filter(|work| work.kind == "dispatch").count(), 1, "{}", receipt.canonical());
        let ended = mine.last().expect("a work");
        assert_eq!(mine.len(), 1 + usize::from(ended.kind == "job"), "{mine:?}");
        assert!(mine.len() == 1 || mine[0].fate == "running", "{mine:?}");
        let fates: &[&str] = match word(receipt, "outcome") {
            "committed" => &["committed", "completed"],
            "no_effect" => &["completed", "failed", "refused"],
            "refused" => &["refused", "failed"],
            "cancelled" => &["cancelled", "superseded"],
            _ => &["unknown_outcome"],
        };
        assert!(fates.contains(&&*ended.fate), "{} is told as {}", receipt.canonical(), ended.fate);
    }
    seen
}

/// The rows' words, for a scene whose works are few.
fn fates(works: &[Work], opening: i64) -> Vec<String> {
    let mine = works.iter().filter(|work| work.opening == opening);
    mine.map(|work| format!("{} {} {}", work.kind, work.fate, work.actions.len())).collect()
}

/// Never 2, 3 and 6: keys, rows, records and jobs, two turns before one draw, a key on the worker, two hosts at once, a
/// close, a second session in one host and a destroy with a job that still runs.
#[test]
fn every_command_begins_once_and_ends_once_and_the_journal_agrees() {
    let place = Place::new("commands");
    let told = told("commands", &place);
    let works = whole(&told);
    assert!(receipts(&told, &works) >= 14, "the scene saw its receipts");
    journal(&told, &place.0.join("a"));
    journal(&told, &place.0.join("b"));
    // Of `b` the making and the session, of `a` the making with `jumble.on` and the session, the reopening of each at
    // its close, and both in one host.
    assert_eq!([2, 3].map(|opening| fates(&works, opening)), [["dispatch committed 1"], ["dispatch committed 1"]]);
    assert_eq!([1, 5, 6].map(|opening| fates(&works, opening).len()), [0; 3]);
    assert_eq!(fates(&works, 7), ["dispatch refused 0"], "its orbit is protected");
    assert_eq!(fates(&works, 8)[..3], ["dispatch committed 1"; 3]);
    let own = [fates(&works, 4), fates(&works, 8)].concat();
    let count = |of: &str| own.iter().filter(|fate| *fate == of).count();
    assert_eq!(count("dispatch running 0"), 4, "{own:?}");
    assert_eq!([count("job completed 0"), count("job cancelled 0")], [1, 2], "{own:?}");
    assert_eq!(works.last().map(|work| (&*work.kind, &*work.fate)), Some(("job", "unknown_outcome")), "the destroy's");
}

/// Never 2: a rollback that the disk stops after one of three steps, and a command whose fate nobody knows.
#[test]
fn a_rollback_that_stops_and_an_unknown_fate_say_what_landed() {
    let place = Place::new("rollback");
    let told = told("rollback", &place);
    let works = whole(&told);
    receipts(&told, &works);
    journal(&told, &place.0.join("a"));
    let turns = ["dispatch committed 1"; 4];
    assert_eq!(fates(&works, 1), [&turns[..], &["dispatch unknown_outcome 0", "dispatch refused 0"]].concat());
}

/// A row that takes long is told as the act of the press that began it, whatever the solver pressed while it ran.
#[test]
fn an_act_beside_the_frame_belongs_to_the_press_that_began_it() {
    let place = Place::new("act");
    let told = told("act", &place);
    let works = whole(&told);
    receipts(&told, &works);
    journal(&told, &place.0.join("a"));
    let presses = told.lines.iter().filter(|row| row.get("kind").is_some_and(|kind| kind.as_str() == Some("dispatch")));
    let presses: Vec<_> = presses.map(|row| number(row, "press")).filter(|press| *press != 0).collect();
    assert_eq!(presses, [101, 102]);
    let fates = fates(&works, 2);
    assert_eq!(fates[fates.len() - 2..], ["dispatch committed 12", "dispatch committed 1"]);
}

/// Never 2: what a playback dispatches begins and ends as the solver's own commands do, and so does the playback.
#[test]
fn a_playbacks_children_are_told_one_by_one() {
    let place = Place::new("playback");
    let told = told("playback", &place);
    let works = whole(&told);
    receipts(&told, &works);
    journal(&told, &place.0.join("a"));
    let children = told.said.iter().filter(|said| said.get("source").is_some_and(|s| s.as_str() == Some("playback")));
    assert_eq!(children.count(), 2, "the playback dispatched its steps");
}

/// Never 2: the opening of a solve on the worker, taken over, stopped, with a thread that is lost, and going on at the
/// end of the host.
#[test]
fn an_opening_beside_the_frame_ends_once_whatever_becomes_of_its_worker() {
    let place = Place::new("openings");
    let told = told("openings", &place);
    let opened = |job: i64| Some(sha256_hex(format!("opening/{job}").as_bytes()));
    let works = whole(&told);
    journal(&told, &place.0.join("a"));
    journal(&told, &place.0.join("b"));
    let jobs: Vec<i64> = told.said.iter().filter_map(|said| said.get("opening")?.as_i64()).collect();
    let mine = jobs.iter().map(|job| {
        let mut mine = works.iter().filter(|work| work.command == opened(*job));
        let work = mine.next().expect("the opening's work");
        assert!(mine.next().is_none() && work.kind == "job" && work.opening == 0, "{work:?}");
        &*work.fate
    });
    assert_eq!(mine.collect::<Vec<_>>(), ["completed", "cancelled", "refused", "cancelled"]);
}

/// Never 2: a program of the solver's that runs beside the solve, whether it ends, is stopped, makes room for another
/// or goes on at the end of the host.
#[test]
fn a_view_run_is_a_job_that_ends_once() {
    let told = told("views", &Place::new("views"));
    let ends = ["completed", "cancelled", "superseded", "completed", "unknown_outcome"];
    assert_eq!(fates(&whole(&told), 0), ends.map(|fate| format!("job {fate} 0")));
}

/// Never 2: what is sent to a solve while a row makes it beside its place is told once the solve stands.
#[test]
fn a_solve_that_a_row_makes_has_every_command_of_its_first_epoch() {
    let place = Place::new("made");
    let told = told("made", &place);
    let works = whole(&told);
    receipts(&told, &works);
    ["a", "b", "c", "d", "fixture/session"].iter().for_each(|solve| journal(&told, &place.0.join(solve)));
}

/// Never: a pause that no row tells, or one that is told twice, when a solve that was left with its time running is opened
/// again. The program writes it before any command of that opening, and an opening that paused nothing tells nothing.
#[test]
fn an_opening_that_pauses_the_time_that_ran_tells_it_once() {
    let place = Place::new("left");
    let told = told("left", &place);
    let works = whole(&told);
    journal(&told, &place.0.join("a"));
    let (one, turn) = ("dispatch completed 1", "dispatch committed 1");
    // The making, the session and the check of its close. By the row, where nothing ran any more. Directly, then a turn
    // and a start. By the row, where the host stops the time.
    let wanted = [&[][..], &[one], &[one], &[one], &[one, turn, one], &[one]];
    assert_eq!(std::array::from_fn(|opening| fates(&works, opening as i64 + 1)), wanted);
}

/// A run record never names another customisation than the one that ran: each start says what it found, each change of what
/// is in force has one row, with the digest that the host answers and that of the file which it was laid from, and what
/// changes nothing in force has none.
#[test]
fn what_is_in_force_of_the_customisations_is_told_whenever_it_changes() {
    let place = Place::new("customised");
    let told = told("customised", &place);
    whole(&told);
    journal(&told, &place.0.join("a"));
    let (none, mut wanted) = ("0".repeat(64), Vec::new());
    for said in told.said.iter().filter(|said| said.get("step").is_some()) {
        let digest = at(said, "digest").as_str().unwrap_or(&none).to_owned();
        let file = at(said, "file").as_str().unwrap_or(&none).to_owned();
        wanted.push(match word(said, "step") {
            "opened" | "none" => (digest, none.clone(), 0, 0),
            "used" => (digest, file, 1, 1),
            "safe" => (digest, none.clone(), 4, 0),
            "aside" => (digest, none.clone(), 2, 0),
            "stays" => (digest, none.clone(), 3, 0),
            _ => continue,
        });
    }
    let rows = &told.lines[..told.lines.len() - 1];
    let told_of = |row: &Value| {
        (word(row, "state").to_owned(), word(row, "last").to_owned(), number(row, "look"), number(row, "rows"))
    };
    let found: Vec<_> = rows.iter().filter(|row| word(row, "kind") == "overlay").map(told_of).collect();
    assert_eq!(found, wanted);
    assert_eq!(found.len(), 9);
    let kinds = rows.iter().map(|row| word(row, "kind")).filter(|kind| ["overlay", "opening", "action"].contains(kind));
    let first: Vec<_> = kinds.take(6).collect();
    // A solve that is made is opened twice.
    assert_eq!(first, ["overlay", "overlay", "opening", "opening", "overlay", "action"], "the first start, up to its turn");
    // The last row of the customisations before a run's own row names the ones that it began under, whatever came while it ran.
    let go = sha256_hex(b"tool.m.go");
    let run = rows.iter().position(|row| word(row, "kind") == "dispatch" && word(row, "row") == go).expect("the run");
    let under = rows[..run].iter().rev().find(|row| word(row, "kind") == "overlay").expect("what it began under");
    assert_eq!(told_of(under), wanted[2], "the file with F8, and not the next one");
    let next = rows[run..].iter().find(|row| word(row, "kind") == "overlay").expect("the change after it");
    assert_eq!(told_of(next), wanted[3]);
}

/// Never 2: after a call that panicked, the record does not say that it is whole.
#[test]
fn what_has_no_row_loses_the_record() {
    let told = told("panics", &Place::new("panics"));
    assert_eq!(told.code, Some(0));
    assert!(number(&told.lines[told.lines.len() - 2], "lost") > 0, "panics");
}

/// Part 2 (M9): a research session is told in rows of its own without losing the record, keeps the solve untouched,
/// binds imported files only on a completed import, never tells an earlier verdict for a later failed/refused run,
/// never tells a run finished before it is, and holds no paths or texts.
#[test]
fn a_research_session_is_recorded_whole_and_keeps_the_solve_apart() {
    let place = Place::new("research");
    let told = told("research", &place);
    let works = whole(&told);
    journal(&told, &place.0.join("a"));
    // Solve has exactly 1 turn committed (in its live opening 2) and nothing from research.
    assert_eq!(works.len(), 1);
    assert_eq!(fates(&works, 2), ["dispatch committed 1"]);
    let rows = &told.lines[..told.lines.len() - 1];
    let of = |kind: &str| rows.iter().filter(|r| word(r, "kind") == kind).collect::<Vec<_>>();
    assert_eq!((of("ropen").len(), of("rclose").len()), (1, 1), "research session must open and close");
    assert!(!of("rrefused").is_empty(), "refused research call must be told as refused");
    // The end of the opening names the session by the first frame of its journal.
    let opened = of("rbegin").into_iter().find(|r| word(r, "row") == sha256_hex(b"research.open")).expect("an opening");
    let first = frames(&std::fs::read(place.0.join("research/journal")).expect("the session's journal")).remove(0).0;
    assert!(of("rend").iter().any(|r| at(r, "id") == at(opened, "id") && word(r, "last") == first));
    let import_h = sha256_hex(b"research.archive.import");
    let check_h = sha256_hex(b"research.check.run");
    let report_h = sha256_hex(b"research.check.report");
    let repro_h = sha256_hex(b"research.run.reproduce");
    let claims_h = sha256_hex(b"research.claims");
    let begins = of("rbegin");
    let ends = of("rend");
    let files = of("rfile");
    let reads = of("rread");
    // Never 4: failed import (missing file) emits 0 rfile rows and ends non-completed; succeeded import emits 5 files.
    let imports: Vec<i64> = begins.iter().filter(|r| word(r, "row") == import_h).map(|r| number(r, "id")).collect();
    assert_eq!(imports.len(), 2, "expected one failed import and one valid import");
    let end_of = |id: i64| *ends.iter().find(|r| number(r, "id") == id).expect("rend for rbegin");
    assert_ne!(word(end_of(imports[0]), "fate"), "completed");
    assert_eq!(files.iter().filter(|r| number(r, "id") == imports[0]).count(), 0, "refused import emitted rfile");
    assert_eq!(word(end_of(imports[1]), "fate"), "completed");
    let imported_digests: Vec<&str> = files.iter().filter(|r| number(r, "id") == imports[1]).map(|r| word(r, "state")).collect();
    assert_eq!(imported_digests.len(), 5, "manifest + 4 members");
    assert!(files.iter().filter(|r| number(r, "id") == imports[1]).all(|r| number(r, "actions") > 0));
    // The manifest names more members than were granted, and the end of the import says how many.
    let missing = told.said.iter().find_map(|said| said.get("missing")).and_then(Value::as_i64).expect("what the answer says");
    assert!(missing > 0, "no member is missing");
    assert_eq!(number(end_of(imports[1]), "order"), missing);
    // Check run: first passes (verdict=1), binds certificate in imported_digests; second fails/refused with verdict=0 (Never 3).
    let checks: Vec<i64> = begins.iter().filter(|r| word(r, "row") == check_h).map(|r| number(r, "id")).collect();
    assert_eq!(checks.len(), 2, "expected one passing check run and one refused/failed check run");
    let first_check_end = end_of(checks[0]);
    assert_eq!((word(first_check_end, "fate"), number(first_check_end, "order")), ("completed", 1));
    let run_sha = word(first_check_end, "last");
    let check_cert = files.iter().find(|r| number(r, "id") == checks[0] && number(r, "order") == 0).expect("check cert rfile");
    assert!(imported_digests.contains(&word(check_cert, "state")), "check certificate digest must match an imported file");
    let second_check_end = end_of(checks[1]);
    assert_ne!(word(second_check_end, "fate"), "completed");
    assert_eq!(number(second_check_end, "order"), 0, "earlier verdict must never be told for a later run");
    // Report & claims read by window (rread), and reproduction returns same (order=1) for the same run_sha.
    assert!(reads.iter().any(|r| word(r, "row") == claims_h && number(r, "look") == 0 && number(r, "order") > 0));
    assert!(reads.iter().any(|r| word(r, "row") == report_h && number(r, "look") == 0 && number(r, "order") == 1 && word(r, "last") == run_sha));
    let repro_id = begins.iter().find(|r| word(r, "row") == repro_h).map(|r| number(r, "id")).expect("reproduce");
    assert_eq!((word(end_of(repro_id), "fate"), number(end_of(repro_id), "order"), word(end_of(repro_id), "last")), ("completed", 1, run_sha));
    // Never 2: no rend appears before its rbegin.
    for end in &ends {
        let id = number(end, "id");
        let begin = begins.iter().find(|r| number(r, "id") == id).expect("matching rbegin");
        assert!(number(begin, "seq") < number(end, "seq"));
    }
    // No path or file name anywhere in stream lines.
    let raw = told.lines.iter().map(Value::canonical).collect::<Vec<_>>().join("\n");
    for forbidden in ["R01", "MANIFEST", "jams", "s15.macro", "pass", "same"] {
        assert!(!raw.contains(forbidden), "{forbidden} leaked into research stream");
    }
}

/// Never: the journal of a solve has an opening that no row tells. The undo over the start of a later solve wrote it, and the disk
/// stopped the rest.
#[test]
fn an_undo_over_a_start_that_the_disk_stops_tells_the_opening_that_it_made() {
    let place = Place::new("back");
    let told = told("back", &place);
    whole(&told);
    let failed = told.said.iter().filter_map(Value::as_str).any(|why| why.contains("the opening undo"));
    assert!(failed, "the disk stopped nothing: {:?}", told.said);
    let epochs = frames(&std::fs::read(place.0.join("a/journal")).expect("a journal"));
    assert!(epochs.iter().filter(|(_, frame)| frame.get("epoch").is_some()).count() > 1, "no opening came to nothing");
    journal(&told, &place.0.join("a"));
}

/// Never: a program that was told to keep a record goes on without one: its pipe is not there, or its record is closed.
#[test]
fn no_host_stands_without_the_record_that_the_program_was_told_to_keep() {
    for (scene, recorded) in [("again", true), ("damaged", false)] {
        let place = Place::new(scene);
        let (said, code) = if recorded {
            let told = told(scene, &place);
            whole(&told);
            (told.said, told.code)
        } else {
            heard(start(scene, &place, false).0)
        };
        assert_eq!(code, Some(0));
        assert_ne!(number(&said[0], "code"), 0, "{scene}: a host stands without its record");
    }
}

/// Never 4: no text of the program or of the solver, no path, no argument, no key.
#[test]
fn a_row_holds_numbers_digests_and_the_words_of_the_format() {
    let place = Place::new("words");
    let told = told("commands", &place);
    let words = [
        "action",
        "begin",
        "cancelled",
        "closing",
        "committed",
        "completed",
        "dispatch",
        "end",
        "failed",
        "host",
        "job",
        "opening",
        "refused",
        "running",
        "stop",
        "superseded",
        "unknown_outcome",
        "press", "pressed", "previews", "look", "handed", "done", "frame", "delivery", "past", "state",
        "copy", "ropen", "rclose", "rbegin", "rfile", "rend", "rread", "rrefused",
    ];
    let digest =
        |text: &str| text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    for row in &told.lines[..told.lines.len() - 1] {
        for (name, value) in row.as_object().expect("a body") {
            let fits = match value {
                Value::Int(_) => true,
                Value::Null => name == "command",
                Value::String(text) => digest(text) || words.contains(&&**text),
                _ => false,
            };
            assert!(fits, "{name} in {}", row.canonical());
        }
    }
}

/// Never: a count, a check or a save whose row names another job, other places or another text than its answer, a found object that
/// names the press of a later input or a state that nobody saw, and a name in place of its digest.
#[test]
fn what_was_found_shown_and_saved_has_a_row() {
    let place = Place::new("found");
    let told = told("found", &place);
    whole(&told);
    let rows = &told.lines[..told.lines.len() - 1];
    let of = |kind: &str| rows.iter().filter(|row| word(row, "kind") == kind).collect::<Vec<_>>();
    // The end of the job, or of the command that ran at once, that did this row.
    let end = |row: &str| -> Vec<&Value> {
        let own = of("dispatch").into_iter().filter(|r| word(r, "row") == sha256_hex(row.as_bytes()));
        let begun = |work: &str, key: &str, value: &Value| of("begin").into_iter().find(|b| word(b, "work") == work && at(b, key) == value);
        own.map(|route| {
            let (id, command) = (at(route, "id"), at(begun("dispatch", "id", at(route, "id")).unwrap(), "command"));
            let (work, id) = begun("job", "command", command).map_or(("dispatch", id), |job| ("job", at(job, "id")));
            of("end").into_iter().find(|end| word(end, "work") == work && at(end, "id") == id).unwrap()
        }).collect()
    };
    let one = |kind: &str| match of(kind)[..] { [row] => row, ref all => panic!("{} rows of the kind {kind}", all.len()) };

    let kernel = c600_kernel::Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets")).unwrap();
    let layer = kernel.layer_members(0, 2).unwrap();
    let places = Value::Array(layer.pieces.iter().map(|&place| Value::Int(place as i64)).collect());
    let (counted, count) = (one("counted"), end("filter.preview"));
    assert_eq!((at(counted, "id"), number(counted, "rows"), number(counted, "events")),
        (at(count[0], "id"), layer.pieces.len() as i64, layer.slots.len() as i64));
    assert_eq!((word(counted, "last"), word(counted, "state")), (&*sha256_hex(places.canonical().as_bytes()), kernel.solved().digest()));
    let checked = one("checked");
    assert_eq!((at(checked, "id"), word(checked, "last"), number(checked, "actions")), (at(end("file.log.check")[0], "id"), &*sha256_hex(b"no log"), 0));

    let (saved, name) = (of("saved"), sha256_hex(b"files/plan.6cs"));
    let text = sha256_hex(&std::fs::read(place.0.join("files/plan.6cs")).expect("the saved text"));
    let ids: Vec<_> = saved.iter().map(|row| at(row, "id")).collect();
    assert_eq!(ids, [at(end("file.document.save_as")[0], "id"), at(end("file.document.save")[0], "id")]);
    assert!(saved.iter().all(|row| (word(row, "row"), word(row, "last")) == (&*name, &*text)));

    let located = one("located");
    let numbers = ["id", "order", "look", "press"].map(|name| number(located, name));
    assert_eq!((numbers, word(located, "state")), ([177_119, 7_415, 3, 501], kernel.solved().digest()));
    let help = one("help");
    assert_eq!((number(help, "press"), word(help, "row")), (502, &*sha256_hex(b"protection.orbit.unlock")));
    let views: Vec<_> = of("view").iter().map(|row| (word(row, "row").to_owned(), number(row, "look"))).collect();
    assert_eq!(views, [(sha256_hex(b"analyse"), 1), (sha256_hex(b"solve"), 0)]);
    assert_eq!(["press", "was", "now"].map(|name| number(one("density"), name)), [502, 1, 0]);

    // Never: the record is lost because a file came into the box, an action of its own that the receipt does not name.
    for (row, actions) in [("file.document.save_as", 1), ("file.document.save", 0), ("file.document.open", 1)] {
        let (work, id) = (word(end(row)[0], "work"), at(end(row)[0], "id"));
        assert_eq!(of("action").iter().filter(|action| (word(action, "work"), at(action, "id")) == (work, id)).count(), actions, "{row}");
    }
    journal(&told, &place.0.join("a"));
}

/// Never: a stored arrangement without what the window told of it, with what it told of another one, or with a press that is long over as
/// its own. What the window tells is in no other row, and nobody guesses it where the window told nothing.
#[test]
fn a_stored_arrangement_says_what_changed() {
    let told = told("arranged", &Place::new("arranged"));
    whole(&told);
    let stored = sha256_hex(b"work.layout.set");
    let rows: Vec<_> = told.lines.iter().filter(|row| row.get("row").and_then(Value::as_str) == Some(&stored)).collect();
    let layouts: Vec<_> = rows.iter().map(|row| (word(row, "kind"), number(row, "press"), ["layout_press", "layout_parts"].map(|name| row.get(name).and_then(Value::as_i64)))).collect();
    assert_eq!(layouts, [("dispatch", 0, [Some(502), Some(4)]), ("dispatch", 0, [Some(502), Some(36)]), ("dispatch", 0, [None, None]), ("dispatch", 0, [None, Some(0)])]);
}

#[test]
fn j4_refused_press_has_a_reason() {
    let told = told("commands", &Place::new("j4-refused"));
    let rows = &told.lines[..told.lines.len() - 1];
    let refused = rows.iter().find(|r| word(r, "kind") == "end" && word(r, "fate") == "refused").unwrap();
    let reason = rows.iter().find(|r| word(r, "kind") == "refused" && at(r,"id") == at(refused,"id"));
    assert_eq!(word(reason.expect("no row for a refused dispatch"), "command").len(), 64);
}

#[test]
fn j4_the_same_preview_drawn_whole_and_scrubbed() {
    let told = told("preview", &Place::new("j4-preview"));
    whole(&told);
    let rows = &told.lines[..told.lines.len() - 1];
    let p = rows.iter().find(|r| word(r, "kind") == "previews").expect("the one resolved draft");
    assert!(number(p, "actions") > 0);
    for k in ["last", "state", "command"] { assert_eq!(word(p,k).len(), 64); }
    let shown: Vec<_> = rows.iter().filter(|r| word(r,"kind") == "frame").map(|f| number(f,"previews")).collect();
    assert_eq!(shown, [number(p,"id"), 0]);
    let turn = rows.iter().find(|r| word(r,"kind") == "dispatch" && number(r,"press") == 101).unwrap();
    assert!(number(turn,"decision") > 0);
}

#[test]
fn a_picture_that_stands_is_told_once() {
    let told = told("still", &Place::new("still"));
    whole(&told);
    let of = |kind: &str| told.lines.iter().filter(|r| r.get("kind").and_then(Value::as_str) == Some(kind)).collect::<Vec<_>>();
    let (frames, acks, press) = (of("frame"), of("delivery"), of("press"));
    // Of 120 frames: the first picture, the same one after the press, and the other camera's.
    assert_eq!((frames.len(), acks.len(), press.len()), (3, 3, 1));
    for (frame, ack) in frames.iter().zip(&acks) {
        for k in ["epoch", "id", "row", "frame"] { assert_eq!(at(frame, k), at(ack, k)); }
    }
    assert!(number(acks[0], "seq") < number(press[0], "seq") && number(press[0], "seq") < number(frames[1], "seq"));
    assert_eq!(at(frames[0], "state"), at(frames[1], "state"));
    assert_ne!(at(frames[1], "state"), at(frames[2], "state"));
}

#[test]
fn j4_only_the_drawn_head_has_a_frame() {
    let told = told("pictures", &Place::new("j4-pictures"));
    whole(&told);
    let of = |kind: &str| told.lines.iter().filter(|r| r.get("kind").and_then(Value::as_str) == Some(kind)).collect::<Vec<_>>();
    let (frames, acks) = (of("frame"), of("delivery"));
    assert_eq!((frames.len(), acks.len()), (3, 3));
    eprintln!("J4 first submission and confirmation: {} bytes in the pipe",
        frames[0].canonical().len() + acks[0].canonical().len() + 2);
    assert_eq!(number(frames[0], "actions"), 3, "Global live");
    for (frame, ack) in frames.iter().zip(acks) {
        for k in ["epoch", "id", "row", "frame"] { assert_eq!(at(frame, k), at(ack, k)); }
    }
    assert_ne!(at(frames[0], "state"), at(frames[1], "state"));
    let heads = of("handed");
    assert_eq!(heads.len(), 3);
    assert_eq!(number(heads[2], "id"), number(frames[2], "order"));
    assert!(frames.iter().all(|frame| number(frame, "order") != number(heads[1], "id")));
    assert_eq!(of("dispatch").iter().map(|row| number(row, "press")).collect::<Vec<_>>(), [101,102]);
}

/// Never 5: what the program says and leaves behind is the same with the record on. Only the session's own name, which
/// is drawn at random, differs, and what comes from it.
#[test]
fn the_program_says_the_same_with_the_record_on() {
    for scene in ["commands", "rollback", "playback", "openings", "panics", "research", "found"] {
        let (on, off) = (Place::new("same"), Place::new("same-off"));
        let with = told(scene, &on);
        let (child, none) = start(scene, &off, false);
        assert!(none.is_none());
        let (said, code) = heard(child);
        assert_eq!(with.code, code);
        let plain =
            |said: &[Value], place: &Place| said.iter().map(|said| scenes::plain(said, &place.0)).collect::<Vec<_>>();
        assert_eq!(plain(&with.said, &on), plain(&said, &off), "{scene}");
        assert!(!with.said.is_empty());
        let files = |place: &Place| scenes::files(&place.0);
        assert_eq!(files(&on), files(&off), "{scene}");
    }
}

/// Never 5: a reader that never reads does not hang the end of the program, and the frame's calls do not wait at all:
/// the scene sends more rows than the pipe and the queue hold. Exact patience bounds are verified with a synthetic
/// clock in `evidence::tests::a_full_queue_loses_the_record_and_keeps_nobody_waiting`; here we wait for the child's
/// exit event under the shared hang guard rather than a wall-clock cap.
#[test]
fn a_reader_that_never_reads_delays_the_end_by_two_seconds_at_most() {
    let place = Place::new("silent-0");
    let (child, reader) = start("silent", &place, true);
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let _ = tx.send(heard(child));
    });
    let (said, code) = clock::recv_before(&rx, "silent child ends without a reader");
    waiter.join().expect("waiter thread");
    assert_eq!(code, Some(0));
    let waited = number(&said[0], "destroy");
    assert!(waited >= 1000, "an end did not wait for its patience: {waited} ms");
    // What came through before is no record: it has no last row.
    let mut rest = String::new();
    reader.expect("a pipe").read_to_string(&mut rest).expect("the rows that fit");
    assert!(!rest.is_empty() && !rest.contains(r#""kind":"stop""#));
}

/// The judge's own reader over the stream of a scene, if its built program is named.
#[test]
#[ignore = "needs C600_K2_JUDGE, the path of the built c600-k2-judge"]
fn the_judge_confirms_the_record() {
    let judge = std::env::var_os("C600_K2_JUDGE").expect("C600_K2_JUDGE names the judge's program");
    for (scene, folders) in
        [("commands", &["a", "b"][..]), ("openings", &["a", "b"]), ("playback", &["a"]), ("rollback", &["a"]), ("act", &["a"]), ("left", &["a"])]
    {
        let place = Place::new(&format!("judge-{scene}"));
        let told = told(scene, &place);
        whole(&told);
        let answer = scenes::judged(&judge, &told.lines, &place.0, folders);
        assert!(answer.0, "{scene}: {}", answer.1);
        eprintln!("{scene}: {}", answer.1);
    }
}
