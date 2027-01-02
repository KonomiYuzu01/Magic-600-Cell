//! K2, a new solve that starts mixed: the rows that the window sends for it, in their order, on the real host from an empty
//! folder. The window's own code (`SolveMix.cs`) runs without a host in its tests, so this one keeps the calls and what the
//! host answers in `tools/looklab/tests/host_mixed_answers.json`, and K2MixedTests.cs plays them back: a call that the
//! window sends otherwise fails there, and an answer that the host gives otherwise fails here. Nobody writes that file by
//! hand. After a change of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test mixed_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::*;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_mixed_answers.json";

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    json::object(fields)
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

/// The empty folder that this run of a test makes its solves in.
fn root(name: &str) -> PathBuf {
    let root = PathBuf::from(fresh(name));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn open(host: &Host, row: &str, folder: &Path) -> Value {
    let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
    let mut args = vec![("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap()))];
    if row == "session.new" {
        args.extend([("confirm", Value::Bool(true)), ("puzzle", text("jumble-off"))]);
    }
    host.solve(row, Value::Object(args.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()))
}

fn read(host: &Host, request: &str) -> Value {
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { m6h_solve_read(host.host, request.as_ptr(), request.len()) }, request);
    at(&host.answer(), "value").clone()
}

/// What the solve says of itself: how it started, whether it is finished, and the puzzle's state.
fn says(host: &Host) -> (Value, Value, String) {
    let value = read(host, r#"{"after":null,"at":null,"limit":0,"read":"solve.completion"}"#);
    (at(&value, "solve/start").clone(), at(&value, "facts/complete").clone(), host.digest())
}

/// The calls of one case with their answers, and the frames between them.
struct Play<'a> {
    host: &'a Host,
    steps: Vec<Value>,
    latest: u64,
    /// The commands and the requests, whose names hold the session's.
    names: Vec<String>,
}

impl<'a> Play<'a> {
    /// Begins with a solve that was just made: its opening is the first thing that the window reads.
    fn new(host: &'a Host, folder: &Path) -> Play<'a> {
        open(host, "session.new", folder);
        let mut play = Play { host, steps: Vec::new(), latest: 0, names: Vec::new() };
        play.receipts();
        play.latest -= 1;
        play.frame();
        play
    }

    /// `value` with what belongs to one run in one form.
    fn steady(&mut self, value: Value) -> Value {
        match value {
            Value::Object(fields) => {
                let mut one = |(key, value): (String, Value)| {
                    let value = match (key.as_str(), value) {
                        ("epoch", Value::Int(_)) => Value::Int(1),
                        ("remaining_ms", Value::Int(_)) => Value::Int(0),
                        ("session", Value::String(_)) => text("one session"),
                        ("command" | "request", Value::String(name)) => {
                            let known = self.names.iter().position(|one| *one == name);
                            let number = known.unwrap_or_else(|| {
                                self.names.push(name);
                                self.names.len() - 1
                            });
                            text(&format!("{key} {number}"))
                        }
                        // How far the preview is when the window looks depends on the machine.
                        ("computing", Value::Object(mut computing)) => {
                            computing.insert("done".to_owned(), Value::Int(0));
                            Value::Object(computing)
                        }
                        ("result", Value::Object(mut result)) => {
                            result.insert("digest".to_owned(), text("one digest"));
                            Value::Object(result)
                        }
                        (_, value) => self.steady(value),
                    };
                    (key, value)
                };
                Value::Object(fields.into_iter().map(&mut one).collect())
            }
            Value::Array(items) => Value::Array(items.into_iter().map(|item| self.steady(item)).collect()),
            other => other,
        }
    }

    /// The receipts since the last step, as the window reads them.
    fn receipts(&mut self) -> Value {
        // SAFETY: a live handle and a writable number.
        self.host.ok(unsafe { m6h_receipts(self.host.host, self.latest, &mut self.latest) }, "receipts");
        self.host.answer()
    }

    /// Keeps what the host says now, after a call or after a frame.
    fn keep(&mut self, mut fields: Vec<(&str, Value)>) {
        let receipts = self.receipts();
        fields.extend([("receipts", receipts), ("state", self.host.preview())]);
        let step = Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect());
        let step = self.steady(step);
        self.steps.push(step);
    }

    fn frame(&mut self) {
        self.keep(Vec::new());
    }

    /// Sends a row as the window does, for the opening that it shows; its answer and its job.
    fn call(&mut self, row: &str, args: Value) -> (Value, u64) {
        let opening = at(&self.host.receipt(), "opening").clone();
        let (expect, given, mut job) = (object([("opening", opening)]).canonical(), args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        let code = unsafe {
            m6h_invoke_on(
                self.host.host,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                given.as_ptr(),
                given.len(),
                &mut job,
            )
        };
        self.host.ok(code, row);
        let answer = self.host.answer();
        self.keep(vec![
            ("row", text(row)),
            ("args", args),
            ("job", Value::Int(job as i64)),
            ("answer", answer.clone()),
        ]);
        (answer, job)
    }

    fn scramble(&mut self) -> Value {
        let args = object([("seed", Value::Int(7)), ("length", Value::Null), ("phase", text("Core"))]);
        let (answer, _) = self.call("session.scramble", args);
        assert_eq!(status(&answer), "completed", "{}", answer.canonical());
        answer
    }

    fn preview(&mut self) -> u64 {
        let draft = object([("record", text("solving/draft"))]);
        self.call("operation.preview", object([("draft", draft)])).1
    }

    fn named(&mut self, row: &str, preview: u64) -> Value {
        self.call(row, object([("preview", Value::Int(preview as i64))])).0
    }

    /// The scramble leaves the draft.
    fn clear(&mut self) {
        let word = object([("recipe", Value::Array(Vec::new()))]);
        let (answer, _) = self.call("operation.phase.edit", object([("phase", text("Core")), ("word", word)]));
        assert_eq!(status(&answer), "completed", "{}", answer.canonical());
    }

    /// The worker is done, a frame shows the whole preview, and the settle interval passes.
    fn shown(&mut self) {
        self.host.computed();
        self.frame();
        self.host.present();
        self.frame();
        std::thread::sleep(Duration::from_millis(300));
        self.frame();
    }
}

/// From an empty folder: a solve, mixed by the window's calls, closed and opened again. A solve that was open before is as it
/// was, and a mix that was stopped leaves its solve solved and the draft empty.
#[test]
fn a_new_solve_is_mixed_as_the_window_asks_for_it() {
    let folder = root("mixed");
    let host = Host::start();
    let solved = (text("home"), Value::Bool(true));
    let mut cases = Vec::new();

    let mut play = Play::new(&host, &folder.join("one"));
    let home = host.digest();
    play.scramble();
    let work = play.preview();
    play.named("operation.preview.cancel", work);
    play.clear();
    assert_eq!(
        says(&host),
        (solved.0.clone(), solved.1.clone(), home.clone()),
        "stopped while the preview was worked out"
    );
    cases.push(("stopped at work", play.steps));

    let mut play = Play::new(&host, &folder.join("two"));
    play.scramble();
    let shown = play.preview();
    play.shown();
    play.named("operation.preview.cancel", shown);
    play.clear();
    assert_eq!(says(&host), (solved.0, solved.1, home.clone()), "stopped before the commit");
    cases.push(("stopped when shown", play.steps));
    let journal = || std::fs::read(folder.join("two/journal")).unwrap();
    let before = journal();

    let mut play = Play::new(&host, &folder.join("three"));
    let made = at(&play.scramble(), "scramble").clone();
    let preview = play.preview();
    play.shown();
    assert_eq!(host.digest(), home, "nothing moves before the commit");
    let committed = play.named("operation.execute", preview);
    assert_eq!(status(&committed), "committed", "{}", committed.canonical());
    play.clear();
    let mixed = says(&host);
    assert_eq!((&mixed.0, &mixed.1), (&text("mixed"), &Value::Bool(false)));
    assert_ne!(mixed.2, home);
    cases.push(("mixed", play.steps));

    assert_eq!(at(&host.close(), "whole"), &Value::Bool(true));
    drop(host);
    let host = Host::start();
    open(&host, "session.resume", &folder.join("three"));
    assert_eq!(says(&host), mixed, "the solve opens as it was closed");
    let page = read(&host, r#"{"at":null,"before":null,"history":"moves","limit":10,"read":"history.page"}"#);
    let entries = at(&page, "entries").as_array().unwrap();
    let commits: Vec<&Value> = entries.iter().filter(|entry| at(entry, "row") == &text("operation.execute")).collect();
    assert_eq!(commits.len(), 1, "the mix is one entry");
    for (key, value) in [("seed", Value::Int(7)), ("length", Value::Int(1_000))] {
        assert_eq!((at(&made, key), at(commits[0], &format!("origin/{key}"))), (&value, &value));
    }
    // The draft is empty again, or this row would be refused.
    Play { host: &host, steps: Vec::new(), latest: 0, names: Vec::new() }.scramble();

    assert_eq!(journal(), before, "the solve before it is as it was left");
    open(&host, "session.resume", &folder.join("two"));
    assert_eq!(host.digest(), home, "the solve before it is still solved");
    drop(host);
    std::fs::remove_dir_all(&folder).unwrap();
    compare(cases);
}

fn compare(cases: Vec<(&str, Vec<Value>)>) {
    let mut lines = Vec::new();
    for (name, steps) in cases {
        let steps: Vec<String> = steps.iter().map(|step| format!("  {}", step.canonical())).collect();
        lines.push(format!(" {}: [\n{}\n ]", text(name).canonical(), steps.join(",\n")));
    }
    let now = format!("{{\n{}\n}}\n", lines.join(",\n"));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, now).expect("the answers are written");
        return;
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    for (was, now) in was.lines().zip(now.lines()) {
        assert_eq!(was, now, "the host answers otherwise than the file: write it anew (the command stands above) and run the window's tests");
    }
    assert_eq!(was.lines().count(), now.lines().count(), "the file has other cases: write it anew");
}

/// Not a check: how long the solver waits from the press to the mixed solve, with a frame each 16 ms.
#[test]
#[ignore = "a measurement"]
fn the_time_from_the_press_to_the_mixed_solve() {
    let folder = root("mixed-time");
    let host = Host::start();
    for round in 0..5 {
        let start = Instant::now();
        let mut play = Play::new(&host, &folder.join(round.to_string()));
        let made = start.elapsed();
        play.scramble();
        let preview = play.preview();
        let mut longest = Duration::ZERO;
        let mut frame = |done: &dyn Fn(&Value) -> bool, draw: &dyn Fn()| loop {
            let begun = Instant::now();
            draw();
            let state = host.preview();
            longest = longest.max(begun.elapsed());
            if done(&state) {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        };
        // SAFETY: a live handle.
        frame(&|state| at(state, "computing") == &Value::Null, &|| host.ok(unsafe { m6h_pump(host.host) }, "pump"));
        let ready =
            |state: &Value| at(state, "presented") == &Value::Bool(true) && at(state, "remaining_ms") == &Value::Int(0);
        frame(&ready, &|| drop(host.present()));
        let settled = start.elapsed();
        play.named("operation.execute", preview);
        play.clear();
        println!(
            "made after {made:.0?}, ready to commit after {settled:.0?}, mixed after {:.0?}; the longest frame meanwhile {longest:.1?}",
            start.elapsed()
        );
    }
    drop(host);
    std::fs::remove_dir_all(&folder).unwrap();
}
