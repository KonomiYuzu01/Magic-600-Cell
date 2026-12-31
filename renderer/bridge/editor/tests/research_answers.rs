//! K2, gap 16: what the host answers about the research session, for the window's own tests. The window
//! (ResearchReadings.cs) reads `m6h_research_status`, `m6h_research_palette`, the receipts of `m6h_research_invoke` and
//! the readings of `m6h_research_read`. Its tests run without a host, so this one plays the cases on the real host and
//! keeps the answers in `tools/looklab/tests/host_research_answers.json`, which K2ResearchTests.cs reads. Nobody writes
//! that file by hand. After a change of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test research_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::research::*;
use c600_shell_host::results::{m6h_job_cancel, M6H_JOB_RESEARCH};
use c600_shell_host::*;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_research_answers.json";
const MANIFEST: &str = "work/experiments/language-lx/envelope-facts/MANIFEST.json";
const R01: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
const R01_CHECK: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json";
const R01_GROUP: &str = "15/macro:research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json#";
const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
const TABLE: &str =
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
const TABLE_DIGEST: &str = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
const MENU: &str = "wj-I_a.menu.json";
/// Where the archive and the sessions lie in the file: a name with a blank and a quote, as a user's folder has.
const ARCHIVE: &str = r"C:\Users\Ada O'Neil\archive";
const SESSIONS: &str = r"C:\Users\Ada O'Neil\sessions";

fn archive() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).expect("the checkout").to_owned()
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn at(value: &Value, path: &str) -> Value {
    let step = |value: Value, name: &str| value.get(name).unwrap_or_else(|| panic!("no `{name}` in {path}")).clone();
    path.split('/').fold(value.clone(), step)
}

/// The host's answers in one form for every run: the places of the files, and each name that a run makes up (a session, a
/// command, a digest of the research data) and each job by its place in the file.
#[derive(Default)]
struct Kept {
    cases: Vec<(String, Value)>,
    names: BTreeMap<String, String>,
    jobs: BTreeMap<i64, i64>,
    places: Vec<(String, &'static str)>,
}

impl Kept {
    fn steady(&mut self, value: Value) -> Value {
        match value {
            Value::Object(fields) => {
                let mut steady = |(key, value): (String, Value)| {
                    let value = match (key.as_str(), value) {
                        ("epoch", Value::Int(_)) => Value::Int(7),
                        ("job", Value::Int(job)) if job != 0 => {
                            let next = 101 + self.jobs.len() as i64;
                            Value::Int(*self.jobs.entry(job).or_insert(next))
                        }
                        (
                            "session" | "command" | "request" | "head" | "digest" | "research" | "current_research",
                            Value::String(name),
                        ) => {
                            let next = format!("name {}", self.names.len());
                            Value::String(self.names.entry(name).or_insert(next).clone())
                        }
                        (_, value) => self.steady(value),
                    };
                    (key, value)
                };
                Value::Object(fields.into_iter().map(&mut steady).collect())
            }
            Value::Array(items) => Value::Array(items.into_iter().map(|item| self.steady(item)).collect()),
            Value::String(mut said) => {
                for (place, name) in &self.places {
                    said = said.replace(place, name);
                    // What stands below a place has the separators of the window's system on every other one too.
                    let mut from = 0;
                    while let Some(at) = said[from..].find(name) {
                        let below = from + at + name.len();
                        from = said[below..].find('`').map_or(said.len(), |end| below + end);
                        said.replace_range(below..from, &said[below..from].replace('/', "\\"));
                    }
                }
                // The system's own sentence is in the language of the computer.
                if let Some(end) = said.find(" (os error ") {
                    let from = said[..end].rfind(": ").map_or(0, |i| i + 2);
                    said.replace_range(from..end, "no such file");
                }
                Value::String(said)
            }
            other => other,
        }
    }

    fn keep(&mut self, name: &str, answer: Value) {
        let answer = self.steady(answer);
        self.cases.push((name.to_owned(), answer));
    }
}

/// The digests that name a run or its key, in the order in which they come.
fn run_digests(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                match value {
                    Value::String(digest) if matches!(key.as_str(), "key" | "run") && digest.len() == 64 => {
                        if !found.contains(digest) {
                            found.push(digest.clone());
                        }
                    }
                    value => run_digests(value, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| run_digests(item, found)),
        _ => {}
    }
}

/// A long answer with three of its rows: the first, the last and R01's.
fn thin(mut answer: Value) -> Value {
    fn rows(value: &mut Value) {
        let Value::Object(fields) = value else { return };
        if let Some(Value::Array(rows)) = fields.get_mut("rows") {
            let last = rows.len().saturating_sub(1);
            let r01 = |row: &Value| {
                [("group", R01_GROUP), ("name", R01)].iter().any(|(key, name)| row.get(key) == Some(&text(name)))
            };
            let mut at = 0..;
            rows.retain(|row| at.next().is_some_and(|i| i == 0 || i == last) || r01(row));
        }
        fields.values_mut().for_each(rows);
    }
    rows(&mut answer);
    answer
}

struct Research<'a>(&'a Host);

impl Research<'_> {
    fn open(&self, folder: &str, again: u32) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_research_open(self.0.host, folder.as_ptr(), folder.len(), again) }
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle.
        self.0.ok(unsafe { m6h_research_status(self.0.host) }, "status");
        self.0.answer()
    }

    fn palette(&self) -> Value {
        // SAFETY: a live handle.
        self.0.ok(unsafe { m6h_research_palette(self.0.host) }, "palette");
        self.0.answer()
    }

    fn until(&self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(300);
        loop {
            let status = self.status();
            if done(&status) {
                return status;
            }
            assert!(Instant::now() < end, "{what} does not come");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn opened(&self) -> Value {
        self.until("the opening", |status| at(status, "state") != text("loading"))
    }

    fn grant(&self, name: &str, file: &Path) -> Value {
        let file = file.to_str().expect("a UTF-8 path");
        let (n, f) = (name, file);
        // SAFETY: a live handle and readable bytes.
        self.0.ok(unsafe { m6h_research_grant_read(self.0.host, n.as_ptr(), n.len(), f.as_ptr(), f.len()) }, name);
        self.0.answer()
    }

    fn granted(&self, name: &str) -> Value {
        let state = |status: &Value| status.get("grants").unwrap().get(name).unwrap().get("state").unwrap().clone();
        self.until(name, |status| state(status) != text("loading"))
    }

    fn invoke(&self, row: &str, args: &Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        let code =
            unsafe { m6h_research_invoke(self.0.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
        self.0.ok(code, row);
        self.0.answer()
    }

    fn read(&self, receipt: &Value) -> Value {
        let (c, r) = (at(receipt, "command"), at(receipt, "request"));
        let (c, r) = (c.as_str().unwrap(), r.as_str().unwrap());
        // SAFETY: a live handle and readable bytes.
        self.0.ok(unsafe { m6h_research_read(self.0.host, c.as_ptr(), c.len(), r.as_ptr(), r.len()) }, c);
        self.0.answer()
    }

    fn ended(&self, receipt: &Value) -> Value {
        self.until("the row's end", |_| at(&self.read(receipt), "state") != text("loading"));
        self.read(receipt)
    }
}

#[test]
fn the_windows_tests_have_the_hosts_own_answers() {
    let sessions = PathBuf::from(fresh("research"));
    std::fs::create_dir_all(sessions.join("taken")).unwrap();
    std::fs::write(sessions.join("taken").join("letter.txt"), "a file of the user's").unwrap();
    let place = |path: &Path| path.to_str().unwrap().to_owned();
    let mut kept = Kept { places: vec![(place(&sessions), SESSIONS), (place(&archive()), ARCHIVE)], ..Kept::default() };
    let host = Host::start();
    host.account(&fresh("research-account"));
    let research = Research(&host);
    let none = json::object([]);
    kept.keep("closed", research.status());

    // An opening that fails, and the next one.
    host.ok(research.open(&place(&sessions.join("taken")), 0), "the folder that is taken");
    kept.keep("opening", host.answer());
    kept.keep("failed", research.opened());
    // The words of this one name the whole path.
    host.ok(research.open(&place(&sessions.join("taken").join("letter.txt")), 0), "a file");
    kept.keep("failed, a file", research.opened());
    let folder = place(&sessions.join("first"));
    host.ok(research.open(&folder, 0), "open");
    kept.keep("loading", research.status());
    kept.keep("open", research.opened());
    assert_ne!(research.open(&folder, 0), M6H_OK);
    kept.keep("a second opening", text(&host.error()));
    kept.keep("palette", research.palette());

    let claims = research.invoke("research.claims", &none);
    kept.keep("claims, sent", claims.clone());
    kept.keep("claims", thin(research.ended(&claims)));
    kept.keep("status, claims", research.status());
    let empty = research.invoke("research.archive.inventory", &none);
    kept.keep("inventory, empty", research.ended(&empty));
    let runs = research.invoke("research.runs", &none);
    kept.keep("runs", research.ended(&runs));

    // A granted file makes the answers old ones.
    let granting = research.grant(R01, &archive().join(R01));
    kept.keep("grant", granting);
    kept.keep("status, granted", research.granted(R01));
    kept.keep("claims, stale", thin(research.read(&claims)));
    let import = |members: &[&str]| {
        let members = members.iter().map(|name| text(name)).collect();
        json::object([("manifest", text(MANIFEST)), ("members", Value::Array(members))])
    };
    let missing = research.invoke("research.archive.import", &import(&[R01]));
    kept.keep("import, not granted", research.ended(&missing));
    for name in [MANIFEST, R01_CHECK] {
        research.grant(name, &archive().join(name));
        let mut granted = at(&research.granted(name), "grants").get(name).unwrap().clone();
        if name == MANIFEST {
            // Two files of one name in two folders are among the names that stay.
            let Value::Object(fields) = &mut granted else { panic!("{}", granted.canonical()) };
            let Some(Value::Array(lists)) = fields.get_mut("lists") else { panic!("a manifest lists no names") };
            assert_eq!(lists.len(), 632);
            lists.retain(|name| {
                name.as_str().is_some_and(|n| {
                    n.contains("/R01") || Path::new(n).file_stem().is_some_and(|stem| stem == "README")
                })
            });
            kept.keep("manifest, granted", granted);
        } else {
            assert_eq!(granted.get("lists"), None, "a file that is no manifest lists names");
        }
    }
    let imported = research.invoke("research.archive.import", &import(&[R01, R01_CHECK]));
    kept.keep("import, asked", text(&import(&[R01, R01_CHECK]).canonical()));
    kept.keep("import, sent", imported.clone());
    kept.keep("import", research.ended(&imported));
    let inventory = research.invoke("research.archive.inventory", &none);
    kept.keep("inventory", thin(research.ended(&inventory)));
    let word = research.invoke("evidence.word", &json::object([("group", text(R01_GROUP))]));
    kept.keep("word", research.ended(&word));
    let open = research.invoke("research.obligations", &none);
    kept.keep("obligations", thin(research.ended(&open)));

    // A check of what is there now, its report, and the same again.
    let fixture = std::fs::read(archive().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let menu = at(&json::parse(&fixture).unwrap(), "menu").canonical();
    std::fs::write(sessions.join(MENU), menu).unwrap();
    research.grant(MENU, &sessions.join(MENU));
    // Every file that R01's claim names; the first claims' answer says which.
    let rows = at(&research.read(&claims), "answer/answer/rows");
    let r01 = rows.as_array().unwrap().iter().find(|row| at(row, "group") == text(R01_GROUP)).unwrap();
    for needed in at(r01, "preflight/dependencies").as_array().unwrap() {
        let name = at(needed, "path");
        research.grant(name.as_str().unwrap(), &archive().join(name.as_str().unwrap()));
        research.granted(name.as_str().unwrap());
    }
    research.grant("gone.json", &sessions.join("gone.json"));
    kept.keep("status, no such file", research.granted("gone.json"));
    let claims = research.invoke("research.claims", &none);
    kept.keep("claims, ready", thin(research.ended(&claims)));
    let check = json::object([
        ("group", text(R01_GROUP)),
        ("checker", text("s15.macro")),
        ("certificate", text(R01)),
        ("inputs", json::object([("table", text(TABLE)), ("menu", text(MENU)), ("jams", text(JAMS))])),
        ("level", text("poses")),
        ("digest", text(TABLE_DIGEST)),
        ("puzzle", text("jumbling")),
    ]);
    // What was asked stands beside its answer as text: the window's tests hold their own words of it against this.
    kept.keep("check, asked", text(&check.canonical()));
    let begun = Instant::now();
    let checked = research.invoke("research.check.run", &check);
    let ended = research.ended(&checked);
    assert_eq!(at(&ended, "state"), text("current"), "{}", ended.canonical());
    kept.keep("check", ended);
    println!("@@TIME the check: {:?}", begun.elapsed());
    let runs = research.ended(&research.invoke("research.runs", &none));
    let run = at(&at(&runs, "answer/answer/rows").as_array().unwrap()[0], "run");
    kept.keep("runs, checked", runs);
    let report = json::object([("run", run.clone()), ("check", Value::Int(0))]);
    kept.keep("report, asked", text(&report.canonical()));
    kept.keep("report", research.ended(&research.invoke("research.check.report", &report)));
    let again = research.invoke("research.run.reproduce", &json::object([("run", run)]));
    kept.keep("reproduced", research.ended(&again));
    kept.keep("runs, reproduced", research.ended(&research.invoke("research.runs", &none)));
    let claims = research.invoke("research.claims", &none);
    kept.keep("claims, checked", thin(research.ended(&claims)));

    // A file that the session writes.
    let (bundle, file) = ("out/R01.check-bundle.zip", place(&sessions.join("R01.check-bundle.zip")));
    // SAFETY: a live handle and readable bytes.
    let code = unsafe { m6h_research_grant_write(host.host, bundle.as_ptr(), bundle.len(), file.as_ptr(), file.len()) };
    host.ok(code, bundle);
    kept.keep("status, to write", at(&research.granted(bundle), "grants").get(bundle).unwrap().clone());
    let export = json::object([("records", Value::Array(vec![text(R01)])), ("destination", text(bundle))]);
    kept.keep("export, asked", text(&export.canonical()));
    kept.keep("export", research.ended(&research.invoke("research.bundle.export", &export)));

    // A row that is stopped, and the close. The worker is held before the row, so the stop does not come after its end.
    let ((gate, pass), handle) = (clock::Gate::new(), host.host);
    // SAFETY: a live handle, used on this thread only and between calls.
    unsafe { &mut *handle }.watch_research(Some(Arc::new(move || pass.block())));
    let stopped = research.invoke("research.archive.import", &import(&[R01, R01_CHECK]));
    let Value::Int(job) = at(&stopped, "job") else { panic!("no job") };
    let mut ended = 0;
    // SAFETY: a live handle and a writable flag.
    host.ok(unsafe { m6h_job_cancel(host.host, M6H_JOB_RESEARCH, job as u64, &mut ended) }, "stop");
    assert_eq!(ended, 1);
    gate.release("the stop waited for the row");
    kept.keep("import, stopped", research.ended(&stopped));
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_research_close(host.host) }, "close");
    kept.keep("closed again", research.status());
    host.ok(research.open(&folder, 1), "open again");
    kept.keep("open again", research.opened());
    let _ = std::fs::remove_dir_all(&sessions);

    let line =
        |(name, case): &(String, Value)| format!("  {}: {}", Value::String(name.clone()).canonical(), case.canonical());
    let mut now = format!("{{\n{}\n}}\n", kept.cases.iter().map(line).collect::<Vec<_>>().join(",\n"));
    // A run's key holds the digests of the program's own sources, and its record has the key: both change with every
    // change there and are no part of the answer. Each gets a digest of its own that stays, wherever it stands.
    let mut runs = Vec::new();
    kept.cases.iter().for_each(|(_, case)| run_digests(case, &mut runs));
    assert!(!runs.is_empty(), "no run has a digest");
    for (index, digest) in runs.iter().enumerate() {
        now = now.replace(digest, &format!("{:064x}", index + 1));
    }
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
