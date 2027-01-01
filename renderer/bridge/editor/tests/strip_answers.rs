//! K2, the ways under the Target (gap package 8): what the window's relation strip sends in O33 and what the real host answers,
//! from the solver's own Target, buffers and Core to the ways, one of them previewed alone, its use, the preview of the draft,
//! the commit and the undos. The window's own code (`SolveStrip.cs`) runs without a host in its tests, so this one keeps the
//! calls and the answers in `tools/looklab/tests/host_strip_answers.json`, and K2StripTests.cs plays them back: a call that
//! the window sends otherwise fails there, and an answer that the host gives otherwise fails here. Nobody writes that file by
//! hand. After a change of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test strip_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::path::Path;
use std::time::Duration;

use c600_kernel::archive;
use c600_kernel::json::{self, Value};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_strip_answers.json";
const ROLES: &str = r#"{"read":"solve.roles"}"#;
const PHASES: &str = r#"{"read":"draft.phases"}"#;
const WAYS: &str = r#"{"read":"setup.rows","for":"target"}"#;

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

/// The positions and the buffers of the orbit's own table (`assets/execution_trees.json.gz`).
fn tree(orbit: usize, column: &str) -> Vec<i64> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/execution_trees.json.gz");
    let packed = archive::gunzip(&std::fs::read(file).expect("the table"), 1 << 28).expect("a gzip file");
    let trees = json::parse(&packed).expect("JSON");
    let numbers = at(&trees.as_array().expect("a list")[orbit], column).as_array().expect("a list").to_vec();
    numbers.iter().map(|number| number.as_i64().expect("a number")).collect()
}

struct Play {
    host: Host,
    steps: Vec<Value>,
    latest: u64,
    /// The commands and the requests, whose names hold the session's.
    names: Vec<String>,
}

impl Play {
    /// `value` with what belongs to one run in one form.
    fn steady(&mut self, value: Value) -> Value {
        match value {
            Value::Object(fields) => {
                let mut one = |(key, value): (String, Value)| {
                    let value = match (key.as_str(), value) {
                        ("epoch", Value::Int(_)) => Value::Int(1),
                        ("opening", Value::String(_)) => Value::String("o1".to_owned()),
                        ("session", Value::String(_)) => Value::String("one session".to_owned()),
                        ("command" | "request", Value::String(name)) => {
                            let number = self.names.iter().position(|one| *one == name).unwrap_or_else(|| {
                                self.names.push(name);
                                self.names.len() - 1
                            });
                            Value::String(format!("{key} {number}"))
                        }
                        ("result", Value::Object(mut result)) => {
                            result.insert("digest".to_owned(), Value::String("one digest".to_owned()));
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

    fn keep(&mut self, fields: Vec<(&str, Value)>) {
        let step = Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect());
        let step = self.steady(step);
        self.steps.push(step);
    }

    /// The receipts since the last step, as the window reads them.
    fn receipts(&mut self) -> Value {
        // SAFETY: a live handle and a writable number.
        self.host.ok(unsafe { m6h_receipts(self.host.host, self.latest, &mut self.latest) }, "receipts");
        self.host.answer()
    }

    /// Sends a row; its answer and its job. by: `strip`, or who else sends it in the window.
    fn call(&mut self, by: &str, row: &str, args: &str) -> (Value, u64) {
        let (answer, job) = self.host.invoke_with(row, args);
        let receipts = self.receipts();
        let args = json::parse(args.as_bytes()).expect("the arguments are JSON");
        let named = |text: &str| Value::String(text.to_owned());
        self.keep(vec![("by", named(by)), ("row", named(row)), ("args", args), ("receipts", receipts)]);
        (answer, job)
    }

    fn done(&mut self, by: &str, row: &str, args: &str) {
        let (answer, _) = self.call(by, row, args);
        assert!(["committed", "completed"].contains(&status(&answer)), "{row}: {}", answer.canonical());
    }

    /// One of the solver's two undo keys, and what it left behind.
    fn undo(&mut self, key: &str) {
        self.host.press(key);
        self.host.present();
        let receipts = self.receipts();
        self.keep(vec![("by", Value::String("key".to_owned())), ("receipts", receipts)]);
    }

    /// What the strip reads, and its value.
    fn read(&mut self, request: &str) -> Value {
        let (answer, asked) = (self.answer(request), json::parse(request.as_bytes()).expect("JSON"));
        self.keep(vec![("by", Value::String("strip".to_owned())), ("read", asked), ("answer", answer.clone())]);
        at(&answer, "value").clone()
    }

    fn answer(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.host.ok(unsafe { m6h_solve_read(self.host.host, request.as_ptr(), request.len()) }, request);
        self.host.answer()
    }

    /// The three phases; the strip reads them only beside a list.
    fn phases(&mut self, beside: bool) -> Vec<Vec<i64>> {
        let phases = if beside { self.read(PHASES) } else { at(&self.answer(PHASES), "value").clone() };
        let letters = |phase: &Value| {
            let letters = at(phase, "letters").as_array().expect("letters");
            letters.iter().map(|letter| letter.as_i64().expect("a letter")).collect()
        };
        at(&phases, "phases").as_array().expect("three").iter().map(letters).collect()
    }

    /// The worker is done, a frame shows the whole preview, and the settle interval passes.
    fn shown(&mut self) {
        self.host.computed();
        self.host.present();
        std::thread::sleep(Duration::from_millis(300));
        let receipts = self.receipts();
        self.keep(vec![("by", Value::String("frame".to_owned())), ("receipts", receipts)]);
    }
}

#[test]
fn the_ways_of_the_strip_from_the_target_to_the_undo() {
    // The last node of the table. O33 has one way to each position.
    let (place, buffers) = (tree(33, "positions")[2397], tree(33, "buffers"));
    let mut play = Play { host: Host::open("strip"), steps: Vec::new(), latest: 0, names: Vec::new() };
    play.done("rail", "orbit.switch", r#"{"orbit":33}"#);
    for (role, position) in [("A", buffers[0]), ("B", buffers[1])] {
        play.done("orbit page", "buffer.assign", &format!(r#"{{"role":"{role}","position":{position}}}"#));
    }
    play.done("orbit page", "target.current.set", &format!(r#"{{"piece":{place},"destination":{place}}}"#));
    let named = play.read(ROLES);
    assert_eq!(at(&named, "target/current"), &Value::Bool(true));

    // The ways, while Core is empty: the way alone can be previewed, and its use is refused in the host's words.
    play.done("strip", "setup.search", r#"{"for":"target"}"#);
    let list = play.read(WAYS);
    let ways = at(&list, "rows").as_array().expect("a list").to_vec();
    assert_eq!(play.phases(true), [vec![], vec![], Vec::<i64>::new()]);
    let way = ways.last().expect("a way").clone();
    let turns: Vec<i64> =
        at(&way, "word").as_array().expect("a word").iter().map(|turn| turn.as_i64().unwrap()).collect();
    let used = format!(r#"{{"row":{}}}"#, at(&way, "row").canonical());
    let (refused, _) = play.call("strip", "setup.row.use", &used);
    assert_eq!(status(&refused), "refused");
    let home = play.host.digest();
    let alone = format!(r#"{{"draft":{{"recipe":[{{"kind":"word","moves":{}}}]}}}}"#, at(&way, "word").canonical());
    let (_, job) = play.call("strip", "operation.preview", &alone);
    play.shown();
    assert_eq!(
        play.host.preview().get("preview").and_then(Value::as_i64),
        Some(job as i64),
        "{}",
        play.host.preview().canonical()
    );
    assert_eq!(play.host.digest(), home, "a preview moves nothing");
    play.done("preview", "operation.preview.cancel", &format!(r#"{{"preview":{job}}}"#));

    // The solver's own macro in Core, and the way around it.
    play.done("draft", "operation.phase.edit", r#"{"phase":"Core","word":{"text":"word[3,-4]"}}"#);
    play.read(ROLES);
    play.read(WAYS);
    assert_eq!(play.phases(true), [vec![], vec![3, -4], vec![]]);
    play.done("strip", "setup.row.use", &used);
    play.read(ROLES);
    play.read(WAYS);
    let undone: Vec<i64> = turns.iter().rev().map(|turn| -turn).collect();
    let around = [undone, vec![3, -4], turns];
    assert_eq!(play.phases(true), around);

    // The preview of the draft and its commit, which are other surfaces'; then the Target was named before it.
    let (_, job) = play.call("draft", "operation.preview", r#"{"draft":{"record":"solving/draft"}}"#);
    play.shown();
    let (committed, _) = play.call("preview", "operation.execute", &format!(r#"{{"preview":{job}}}"#));
    assert_eq!(status(&committed), "committed", "{}", committed.canonical());
    assert_ne!(play.host.digest(), home);
    let after = play.read(ROLES);
    assert_eq!(at(&after, "target/current"), &Value::Bool(false));
    assert_eq!(at(&after, "target/position"), at(&named, "target/position"));
    let (refused, _) = play.call("strip", "setup.search", r#"{"for":"target"}"#);
    assert_eq!(status(&refused), "refused");

    // One undo of the moves takes the commit back, and one of the desk what the use wrote: Prepare and Cleanup together.
    play.undo(UNDO_KEY);
    assert_eq!(play.host.digest(), home);
    let back = play.read(ROLES);
    assert_eq!(at(&back, "target/current"), &Value::Bool(true));
    assert_eq!(play.phases(false), around);
    play.undo(DESK_UNDO_KEY);
    play.read(ROLES);
    assert_eq!(play.phases(false), [vec![], vec![3, -4], vec![]]);
    compare(play.steps);
}

fn compare(steps: Vec<Value>) {
    let steps: Vec<String> = steps.iter().map(|step| format!(" {}", step.canonical())).collect();
    let now = format!("[\n{}\n]\n", steps.join(",\n"));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, now).expect("the answers are written");
        return;
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    for (was, now) in was.lines().zip(now.lines()) {
        assert_eq!(was, now, "the host answers otherwise than the file: write it anew (the command stands above) and run the window's tests");
    }
    assert_eq!(was.lines().count(), now.lines().count(), "the file has another number of steps: write it anew");
}
