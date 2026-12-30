//! K2 P5: what the host answers about the stored filter, for the window's own tests, and how long each call takes. The window
//! (SolveFilter.cs) reads `m6h_filters`, `m6h_filter_prepare`, `m6h_filter_members`, the answers of the filter's rows and
//! their receipts. Its tests run without a host, so this one plays the cases on the real host and keeps the answers in
//! `tools/looklab/tests/host_filter_answers.json`, which K2P5Tests.cs reads. Nobody writes that file by hand. After a change
//! of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test filter_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence, and the times are of this build.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::filters::*;
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::*;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_filter_answers.json";
const PIECES: usize = 177_120;
const APPLIED: &str = r#"{"of":"applied"}"#;
/// An epoch and a first job as the host has them, or greater: more than a double holds.
const EPOCH: i64 = 7_981_502_070_843_201_649;
const JOB: i64 = 9_007_199_254_741_001;

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    json::object(fields)
}

fn at(value: &Value, path: &str) -> Value {
    let step = |value: Value, name: &str| value.get(name).unwrap_or_else(|| panic!("no `{name}` in {path}")).clone();
    path.split('/').fold(value.clone(), step)
}

fn list(value: &Value, path: &str) -> Vec<Value> {
    at(value, path).as_array().expect(path).to_vec()
}

/// The host's answers in one form for every run: each digest, each name of a command and each job by its place in the file, the
/// epoch, and the one opening. The host numbers jobs and openings over all sessions of a process.
#[derive(Default)]
struct Kept {
    cases: Vec<(String, Value)>,
    names: BTreeMap<String, String>,
    jobs: BTreeMap<i64, i64>,
}

impl Kept {
    fn steady(&mut self, value: Value) -> Value {
        match value {
            Value::Object(fields) => {
                let mut steady = |(key, value): (String, Value)| {
                    let value = match (key.as_str(), value) {
                        ("epoch", Value::Int(_)) => Value::Int(EPOCH),
                        ("opening", Value::String(_)) => Value::String("o4".to_owned()),
                        ("job", Value::Int(job)) if job != 0 => {
                            let next = JOB + self.jobs.len() as i64;
                            Value::Int(*self.jobs.entry(job).or_insert(next))
                        }
                        ("digest" | "session" | "command" | "request", Value::String(name)) => {
                            let next = format!("{key} {}", self.names.len());
                            Value::String(self.names.entry(name).or_insert(next).clone())
                        }
                        (_, value) => self.steady(value),
                    };
                    (key, value)
                };
                Value::Object(fields.into_iter().map(&mut steady).collect())
            }
            Value::Array(items) => Value::Array(items.into_iter().map(|item| self.steady(item)).collect()),
            other => other,
        }
    }

    fn keep(&mut self, name: &str, answer: Value) {
        let answer = self.steady(answer);
        self.cases.push((name.to_owned(), answer));
    }
}

fn pump(host: &Host) {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_pump(host.host) }, "pump");
}

fn filters(host: &Host) -> Value {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_filters(host.host) }, "filters");
    host.answer()
}

fn call(host: &Host, call: unsafe extern "C" fn(*mut ShellHost, *const u8, usize) -> i32, request: &str) -> Value {
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { call(host.host, request.as_ptr(), request.len()) }, request);
    host.answer()
}

/// Sends a row as the window does, with what the solver saw; its answer and its job.
fn send_on(host: &Host, expect: &Value, row: &str, args: &Value) -> (Value, u64) {
    let (expect, args, mut job) = (expect.canonical(), args.canonical(), u64::MAX);
    // SAFETY: a live handle, readable bytes and a writable job.
    let code = unsafe {
        m6h_invoke_on(
            host.host,
            expect.as_ptr(),
            expect.len(),
            row.as_ptr(),
            row.len(),
            args.as_ptr(),
            args.len(),
            &mut job,
        )
    };
    host.ok(code, row);
    (host.answer(), job)
}

fn send(host: &Host, row: &str, args: &Value) -> (Value, u64) {
    send_on(host, &object([("opening", at(&filters(host), "opening"))]), row, args)
}

fn until<T>(host: &Host, what: &str, done: impl Fn() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(done) = done() {
            return done;
        }
        assert!(Instant::now() < end, "{what} does not come");
        std::thread::sleep(Duration::from_millis(2));
        pump(host);
    }
}

/// The receipt of what a row answered.
fn ended(host: &Host, sent: &(Value, u64)) -> Value {
    let command = at(&sent.0, "command");
    until(host, "the receipt", || {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        host.ok(unsafe { results::m6h_receipts(host.host, 0, &mut latest) }, "receipts");
        list(&host.answer(), "receipts").into_iter().find(|one| at(one, "command") == command)
    })
}

fn done(host: &Host, row: &str, args: &Value) -> Value {
    let receipt = ended(host, &send(host, row, args));
    assert_eq!(at(&receipt, "code"), Value::Null, "{}", receipt.canonical());
    receipt
}

fn preview_of(prepared: &Value) -> Value {
    object([("predicate", at(prepared, "candidate/predicate")), ("revision", at(prepared, "revision"))])
}

fn newest(host: &Host) -> Value {
    at(&list(&filters(host), "previews")[0], "preview")
}

fn apply(host: &Host, text: &str) {
    let prepared = call(host, m6h_filter_prepare, &object([("text", Value::String(text.to_owned()))]).canonical());
    done(host, "filter.preview", &preview_of(&prepared));
    done(host, "filter.apply", &object([("preview", newest(host))]));
}

/// The applied filter once it is evaluated for the present state.
fn shown(host: &Host) -> Value {
    until(host, "the applied filter", || {
        let now = filters(host);
        (at(&now, "applied/shown/state") != Value::String("counting".to_owned())).then_some(now)
    })
}

fn mask(host: &Host, request: &str) -> Option<Vec<u8>> {
    let (mut mask, mut revision) = (vec![0u8; PIECES], 0);
    // SAFETY: a live handle, readable bytes and writable outputs.
    let code = unsafe {
        m6h_filter_mask(host.host, request.as_ptr(), request.len(), mask.as_mut_ptr(), PIECES as u32, &mut revision)
    };
    (code == M6H_OK).then_some(mask)
}

/// Every piece by the byte that the mask gives it: how many have it.
fn bytes(mask: &[u8]) -> Value {
    let mut counts = BTreeMap::new();
    mask.iter().for_each(|byte| *counts.entry(byte.to_string()).or_insert(0i64) += 1);
    Value::Object(counts.into_iter().map(|(byte, count)| (byte, Value::Int(count))).collect())
}

#[test]
fn the_windows_tests_have_the_hosts_own_answers() {
    let mut kept = Kept::default();
    let host = Host::open("filters");
    host.focus(M6H_FOCUS_PUZZLE);
    host.present();
    kept.keep("nothing", filters(&host));

    let both = r#"{"conditions":{"near":{"cell":2},"orbits":[30,34]}}"#;
    let prepared = call(&host, m6h_filter_prepare, both);
    kept.keep("prepared", prepared.clone());
    kept.keep("refused text", call(&host, m6h_filter_prepare, r#"{"text":"cel(C3)"}"#));
    let sent = send(&host, "filter.preview", &preview_of(&prepared));
    kept.keep("preview, sent", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("counting", filters(&host));
    kept.keep("preview, ended", ended(&host, &sent));
    kept.keep("counted", filters(&host));
    let request = object([("of", object([("preview", newest(&host))])), ("set", Value::String("work".to_owned()))]);
    let page = |request: &Value, from: i64, count: i64| {
        let Value::Object(mut fields) = request.clone() else { unreachable!() };
        fields.insert("from".to_owned(), Value::Int(from));
        fields.insert("count".to_owned(), Value::Int(count));
        Value::Object(fields).canonical()
    };
    kept.keep("members", call(&host, m6h_filter_members, &page(&request, 0, 3)));
    let counted = mask(&host, &request.canonical()).expect("the count's mask");
    kept.keep("count's mask", bytes(&counted));

    let sent = send(&host, "filter.apply", &object([("preview", newest(&host))]));
    kept.keep("apply, sent", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("apply, ended", ended(&host, &sent));
    kept.keep("applied, counting", filters(&host));
    assert_eq!(mask(&host, APPLIED), None, "there is no picture of a filter that is still evaluated");
    shown(&host);
    host.present();
    host.invoke_with("protection.orbit.set", r#"{"confirm":true,"orbits":[34]}"#);
    call(&host, m6h_filter_context, r#"{"selected_piece":0}"#);
    kept.keep("applied", shown(&host));
    kept.keep("applied, mask", bytes(&mask(&host, APPLIED).expect("the applied filter's mask")));

    let name = |predicate: Value| object([("name", Value::String("near three".to_owned())), ("predicate", predicate)]);
    let save = || name(at(&filters(&host), "applied/filter/predicate"));
    let sent = send(&host, "filter.save", &save());
    kept.keep("save, sent", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("save, ended", ended(&host, &sent));
    apply(&host, "O30");
    let sent = send(&host, "filter.save", &save());
    kept.keep("name is taken", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("saved", shown(&host));
    let expect = object([("opening", at(&sent.0, "opening")), ("replace", at(&sent.0, "existing"))]);
    let sent = send_on(&host, &expect, "filter.save", &save());
    assert_eq!(at(&ended(&host, &sent), "code"), Value::Null, "the solver said which one is replaced");

    let orbit = object([("id", Value::Int(30)), ("kind", Value::String("orbit".to_owned()))]);
    let preset = object([("object", orbit), ("preset", Value::String("unsolved-in-orbit".to_owned()))]);
    let sent = send(&host, "filter.preset", &preset);
    kept.keep("preset, sent", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("preset, ended", ended(&host, &sent));
    let staged = filters(&host);
    kept.keep("staged", staged.clone());
    let args = object([("predicate", at(&staged, "draft/predicate")), ("revision", at(&staged, "revision"))]);
    done(&host, "filter.preview", &args);
    kept.keep("preset, counted", shown(&host));
    let saved = at(&list(&staged, "saved")[0], "filter");
    done(&host, "filter.load", &object([("filter", saved)]));
    kept.keep("loaded", shown(&host));

    // A twist, which the protection would refuse: every count is of the state before it.
    host.invoke_with("protection.orbit.set", r#"{"confirm":true,"orbits":[]}"#);
    done(&host, "filter.preview", &preview_of(&call(&host, m6h_filter_prepare, both)));
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    let twisted = filters(&host);
    kept.keep("twisted", twisted.clone());
    let kept_one = at(&list(&twisted, "previews")[0], "preview");
    let sent = send(&host, "filter.apply", &object([("preview", kept_one)]));
    kept.keep("apply, stale", object([("answer", sent.0.clone()), ("job", Value::Int(sent.1 as i64))]));
    kept.keep("apply, stale, ended", ended(&host, &sent));

    let revision = object([("revision", at(&filters(&host), "revision"))]);
    done(&host, "jumble.on", &revision);
    kept.keep("jumble on", filters(&host));

    let line =
        |(name, case): &(String, Value)| format!("  {}: {}", Value::String(name.clone()).canonical(), case.canonical());
    let now = format!("{{\n{}\n}}\n", kept.cases.iter().map(line).collect::<Vec<_>>().join(",\n"));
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

/// The window asks for the serial in every frame and for the rest only when it is another one. So the serial must be free, with
/// a filter applied and a count kept, and nothing else may be asked for in each frame.
#[test]
fn only_the_serial_is_for_every_frame() {
    let host = Host::open("filter-times");
    host.focus(M6H_FOCUS_PUZZLE);
    host.present();
    let time = |what: &str, times: u32, one: &dyn Fn()| {
        let mut taken: Vec<Duration> = (0..times)
            .map(|_| {
                let start = Instant::now();
                one();
                start.elapsed()
            })
            .collect();
        taken.sort();
        let (middle, most) = (taken[taken.len() / 2], taken[taken.len() - 1]);
        println!("@@TIME {what}: middle {middle:?}, most {most:?} of {times}");
        middle
    };
    let read = || drop(filters(&host));
    time("filters, nothing applied", 9, &read);
    apply(&host, "O30 | O34");
    shown(&host);
    host.present();
    let read_serial = || {
        let mut serial = 0;
        // SAFETY: a live handle and a writable number.
        host.ok(unsafe { m6h_filter_serial(host.host, &mut serial) }, "serial");
    };
    let _serial = time("serial", 10_000, &read_serial);
    let _read = time("filters, applied", 9, &read);
    let _mask = time("mask, applied", 9, &|| assert!(mask(&host, APPLIED).is_some()));
    let members = r#"{"of":"applied","set":"left_out","from":0,"count":200}"#;
    time("members, 200 of the left out", 9, &|| drop(call(&host, m6h_filter_members, members)));
    clock::assert_cheaper_than("the serial is not cheaper than reading filters", 9, 500, 20, read_serial, read);
    clock::assert_cheaper_than("the serial is not cheaper than reading the mask", 9, 500, 20, read_serial, || {
        assert!(mask(&host, APPLIED).is_some())
    });
}
