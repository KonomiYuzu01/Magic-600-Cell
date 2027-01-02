//! K2, a new jumbled solve that starts mixed: the rows that the window sends for it, in their order, on the real host
//! from an empty folder. Keeps the calls and real host answers in `tools/looklab/tests/host_jmixed_answers.json` so
//! LookLab tests play them back without changing `host_mixed_answers.json`. Rewrite with:
//!
//! `C600_WRITE_ANSWERS=1 CARGO_NET_OFFLINE=true cargo test --manifest-path renderer/bridge/Cargo.toml -j 2 -p c600-shell-editor --test jmixed_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::preview::m6h_preview_result;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::{m6h_job_result, m6h_jobs, m6h_receipts};
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::*;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_jmixed_answers.json";

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    json::object(fields)
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

fn root(name: &str) -> PathBuf {
    let root = PathBuf::from(fresh(name));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn open(host: &Host, row: &str, folder: &Path) -> Value {
    let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
    let mut args = vec![("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap()))];
    if row == "session.new" {
        args.extend([("confirm", Value::Bool(true)), ("puzzle", text("jumble-on"))]);
    }
    host.solve(row, Value::Object(args.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()))
}

fn read(host: &Host, request: &str) -> Value {
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { m6h_solve_read(host.host, request.as_ptr(), request.len()) }, request);
    at(&host.answer(), "value").clone()
}

fn says(host: &Host) -> (Value, Value, String) {
    let value = read(host, r#"{"after":null,"at":null,"limit":0,"read":"solve.completion"}"#);
    (at(&value, "solve/start").clone(), at(&value, "facts/complete").clone(), host.digest())
}

struct Play<'a> {
    host: &'a Host,
    steps: Vec<Value>,
    latest: u64,
    names: Vec<String>,
}

impl<'a> Play<'a> {
    fn new(host: &'a Host, folder: &Path) -> Play<'a> {
        open(host, "session.new", folder);
        let mut play = Play { host, steps: Vec::new(), latest: 0, names: Vec::new() };
        play.receipts();
        play.latest -= 1;
        play.frame(None, None);
        play
    }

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
                        ("progress", Value::Object(mut progress)) => {
                            if let (Some(done), Some(total)) = (
                                progress.get("done").and_then(Value::as_i64),
                                progress.get("total").and_then(Value::as_i64),
                            ) {
                                if done == 0 {
                                    return (key, Value::Null);
                                }
                                if done > 0 && done < total {
                                    progress.insert("done".to_owned(), Value::Int(5_000.min(total - 1)));
                                }
                            }
                            Value::Object(progress)
                        }
                        ("result", Value::Object(mut result)) => {
                            result.insert("digest".to_owned(), text("one digest"));
                            Value::Object(result)
                        }
                        ("results", Value::Array(items)) => Value::Array(
                            items
                                .into_iter()
                                .map(|item| match self.steady(item) {
                                    Value::Object(mut row) => {
                                        row.insert("digest".to_owned(), text("one digest"));
                                        Value::Object(row)
                                    }
                                    other => other,
                                })
                                .collect(),
                        ),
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

    fn receipts(&mut self) -> Value {
        // SAFETY: a live handle and a writable number.
        self.host.ok(unsafe { m6h_receipts(self.host.host, self.latest, &mut self.latest) }, "receipts");
        self.host.answer()
    }

    fn jobs(&self) -> Value {
        // SAFETY: a live handle.
        self.host.ok(unsafe { m6h_jobs(self.host.host) }, "jobs");
        self.host.answer()
    }

    fn job_result(&self, command: &str, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_job_result(
                self.host.host,
                command.as_ptr(),
                command.len(),
                request.as_ptr(),
                request.len(),
                ptr::null(),
                0,
            )
        };
        self.host.ok(code, "job_result");
        let mut ans = self.host.answer();
        if let Value::Object(ref mut map) = ans {
            map.insert("digest".to_owned(), text("one digest"));
        }
        ans
    }

    fn preview_result(&self, id: u64) -> Value {
        // SAFETY: a live handle.
        self.host.ok(unsafe { m6h_preview_result(self.host.host, id) }, "preview_result");
        self.host.answer()
    }

    fn keep(&mut self, mut fields: Vec<(&str, Value)>) {
        let (receipts, mut jobs) = (self.receipts(), self.jobs());
        // How far a job is that the press has just begun depends on the machine alone.
        if fields.iter().any(|(name, _)| *name == "answer") {
            let Value::Object(of) = &mut jobs else { panic!("the jobs have names") };
            let Some(Value::Array(running)) = of.get_mut("jobs") else { panic!("the jobs are a list") };
            for job in running {
                if let Value::Object(job) = job {
                    job.insert("progress".to_owned(), Value::Null);
                }
            }
        }
        fields.extend([("jobs", jobs), ("receipts", receipts), ("state", self.host.preview())]);
        let step = Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect());
        let step = self.steady(step);
        self.steps.push(step);
    }

    fn frame(&mut self, job_result: Option<Value>, preview_result: Option<Value>) {
        let mut fields = Vec::new();
        if let Some(res) = job_result {
            fields.push(("job_result", res));
        }
        if let Some(res) = preview_result {
            fields.push(("preview_result", res));
        }
        self.keep(fields);
    }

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

    fn start_scramble(&mut self) -> (String, String, u64) {
        let args = object([("seed", Value::Int(7)), ("length", Value::Int(6))]);
        let (answer, job) = self.call("jumble.scramble", args);
        assert_eq!(status(&answer), "running", "{}", answer.canonical());
        let command = at(&answer, "command").as_str().unwrap().to_owned();
        let request = at(&answer, "request").as_str().unwrap().to_owned();
        (command, request, job)
    }

    fn wait_progress(&mut self, job: u64) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            // SAFETY: a live handle.
            self.host.ok(unsafe { m6h_pump(self.host.host) }, "pump");
            let jobs = self.jobs();
            let list = at(&jobs, "jobs").as_array().unwrap();
            if let Some(entry) = list.iter().find(|j| at(j, "job") == &Value::Int(job as i64)) {
                let p = at(entry, "progress");
                if p.as_object().is_some_and(|o| o.get("done").and_then(Value::as_i64).unwrap_or(0) > 0) {
                    assert_eq!(at(p, "total"), &Value::Int(10_006));
                    self.frame(None, None);
                    return;
                }
            }
            assert!(Instant::now() < deadline, "progress did not appear");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_scramble(&mut self, command: &str, request: &str, job: u64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(300);
        let mut saw_progress = false;
        loop {
            // SAFETY: a live handle.
            self.host.ok(unsafe { m6h_pump(self.host.host) }, "pump");
            let jobs = self.jobs();
            let list = at(&jobs, "jobs").as_array().unwrap();
            if let Some(entry) = list.iter().find(|j| at(j, "job") == &Value::Int(job as i64)) {
                let p = at(entry, "progress");
                if !saw_progress && p.as_object().is_some_and(|o| o.get("done").and_then(Value::as_i64).unwrap_or(0) > 0)
                {
                    assert_eq!(at(p, "total"), &Value::Int(10_006));
                    self.frame(None, None);
                    saw_progress = true;
                }
                assert!(Instant::now() < deadline, "scramble job did not finish");
                std::thread::sleep(Duration::from_millis(10));
            } else {
                break;
            }
        }
        assert!(saw_progress, "expected progress frame during jumble.scramble");
        let res = self.job_result(command, request);
        self.frame(Some(res.clone()), None);
        res
    }

    fn preview(&mut self) -> u64 {
        let draft = object([("record", text("jumble/scramble"))]);
        self.call("operation.preview", object([("draft", draft)])).1
    }

    fn shown(&mut self, id: u64) -> Value {
        self.host.computed();
        let pres = self.preview_result(id);
        self.frame(None, Some(pres.clone()));
        self.host.present();
        self.frame(None, None);
        std::thread::sleep(Duration::from_millis(300));
        self.frame(None, None);
        pres
    }

    fn undo_hint(&self) -> Value {
        at(&self.host.receipt(), "history/desk/undo").clone()
    }
}

fn assert_no_leaks(value: &Value) {
    let raw = value.canonical();
    assert!(!raw.contains("c600-rot-1|"), "rotation leaked: {raw}");
    assert!(!raw.contains("\"matrix\""), "matrix leaked: {raw}");
    assert!(!raw.contains("\"rotations\""), "rotations leaked: {raw}");
}

#[test]
fn a_new_jumbled_solve_is_mixed_as_the_window_asks_for_it() {
    let folder = root("jmixed");
    let host = Host::start();
    let solved = (text("home"), Value::Bool(true));
    let mut cases = Vec::new();

    // 1. Stopped during draw via job.stop.
    let mut play = Play::new(&host, &folder.join("one"));
    let home = host.digest();
    let (_cmd, _req, draw) = play.start_scramble();
    play.wait_progress(draw);
    play.call("job.stop", object([("job", Value::Int(draw as i64))]));
    assert_eq!(says(&host), (solved.0.clone(), solved.1.clone(), home.clone()), "stopped at draw");
    let check_refused = host.invoke_with("operation.preview", r#"{"draft":{"record":"jumble/scramble"}}"#).0;
    assert_eq!(status(&check_refused), "refused", "no staged scramble after draw stop");
    cases.push(("stopped at draw", play.steps));

    // 2. Stopped while preview is computing, then staged scramble undone.
    let mut play = Play::new(&host, &folder.join("two"));
    let (cmd, req, draw) = play.start_scramble();
    play.wait_scramble(&cmd, &req, draw);
    let hint = play.undo_hint();
    let work = play.preview();
    play.call("operation.preview.cancel", object([("preview", Value::Int(work as i64))]));
    play.call("desk.undo", object([("hint", hint)]));
    assert_eq!(says(&host), (solved.0.clone(), solved.1.clone(), home.clone()), "stopped at preview");
    let check_refused = host.invoke_with("operation.preview", r#"{"draft":{"record":"jumble/scramble"}}"#).0;
    assert_eq!(status(&check_refused), "refused", "no staged scramble after preview stop");
    cases.push(("stopped at preview", play.steps));

    // 3. Stopped when preview is shown, then staged scramble undone.
    let mut play = Play::new(&host, &folder.join("three"));
    let (cmd, req, draw) = play.start_scramble();
    play.wait_scramble(&cmd, &req, draw);
    let hint = play.undo_hint();
    let pid = play.preview();
    play.shown(pid);
    play.call("operation.preview.cancel", object([("preview", Value::Int(pid as i64))]));
    play.call("desk.undo", object([("hint", hint)]));
    assert_eq!(says(&host), (solved.0, solved.1, home.clone()), "stopped when shown");
    let check_refused = host.invoke_with("operation.preview", r#"{"draft":{"record":"jumble/scramble"}}"#).0;
    assert_eq!(status(&check_refused), "refused", "no staged scramble after shown stop");
    let journal = || std::fs::read(folder.join("three/journal")).unwrap();
    let before = journal();
    cases.push(("stopped when shown", play.steps));

    // 4. Full jumble mix: draw -> preview -> show -> jumble.word.commit.
    let mut play = Play::new(&host, &folder.join("four"));
    let (cmd, req, draw) = play.start_scramble();
    let job_res = play.wait_scramble(&cmd, &req, draw);
    let made = at(&job_res, "value/scramble").clone();
    let pid = play.preview();
    let pres = play.shown(pid);
    assert_eq!(host.digest(), home, "nothing moves before commit");
    let commit_args = at(&pres, "value/commit_args").clone();
    let committed = play.call("jumble.word.commit", commit_args).0;
    assert_eq!(status(&committed), "committed", "{}", committed.canonical());
    let mixed = says(&host);
    assert_eq!((&mixed.0, &mixed.1), (&text("mixed"), &Value::Bool(false)));
    assert_ne!(mixed.2, home);
    cases.push(("mixed", play.steps));

    for (_, steps) in &cases {
        for step in steps {
            assert_no_leaks(step);
        }
    }

    assert_eq!(at(&host.close(), "whole"), &Value::Bool(true));
    drop(host);
    let host = Host::start();
    open(&host, "session.resume", &folder.join("four"));
    assert_eq!(says(&host), mixed, "reopens mixed");
    let page = read(&host, r#"{"at":null,"before":null,"history":"moves","limit":10,"read":"history.page"}"#);
    assert_no_leaks(&page);
    let entries = at(&page, "entries").as_array().unwrap();
    let commits: Vec<&Value> = entries.iter().filter(|e| at(e, "row") == &text("jumble.word.commit")).collect();
    assert_eq!(commits.len(), 1, "one commit entry");
    for (key, value) in [("lattice_length", Value::Int(10_000)), ("length", Value::Int(6)), ("seed", Value::Int(7))] {
        assert_eq!((at(&made, key), at(commits[0], &format!("origin/{key}"))), (&value, &value));
    }

    assert_eq!(journal(), before, "earlier solve untouched");
    open(&host, "session.resume", &folder.join("three"));
    assert_eq!(host.digest(), home, "earlier solve still solved");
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
        assert_eq!(was, now, "the host answers otherwise than the file: write it anew and run the window's tests");
    }
    assert_eq!(was.lines().count(), now.lines().count(), "the file has other cases: write it anew");
}
