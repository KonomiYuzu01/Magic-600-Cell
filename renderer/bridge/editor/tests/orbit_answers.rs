//! K2, one orbit opened on the rail (gap package 6): what the window's orbit page asks for O00, O33 and O34 after a few turns,
//! and what the real host answers: the pages of `solve.unfinished` beside the counts of `solve.completion` and the
//! certified buffers of `solve.roles`. The window's own code (`OrbitPage.cs`) runs without a host in its tests, so this one
//! keeps the questions and the answers in `tools/looklab/tests/host_orbit_answers.json`, and K2OrbitPageTests.cs plays them
//! back: a question that the window asks otherwise fails there, and an answer that the host gives otherwise fails here.
//! Nobody writes that file by hand. After a change of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test orbit_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::path::Path;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::M6H_PRESS_COMMITTED;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_orbit_answers.json";
/// The page of the recorded run, which is smaller than the window's, so that each orbit has more than one.
const LIMIT: i64 = 6;
const COUNTS: &str = r#"{"read":"solve.completion","limit":0,"after":null,"at":null}"#;

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    json::object(fields)
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

/// `value` with what belongs to one run in one form.
fn steady(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let one = |(key, value): (&String, &Value)| {
                let value = match (key.as_str(), value) {
                    ("epoch", Value::Int(_)) => Value::Int(1),
                    ("opening", Value::String(_)) => Value::String("o1".to_owned()),
                    ("session", Value::String(_)) => Value::String("one session".to_owned()),
                    (_, value) => steady(value),
                };
                (key.clone(), value)
            };
            Value::Object(fields.iter().map(one).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(steady).collect()),
        other => other.clone(),
    }
}

fn read(host: &Host, request: &str) -> Value {
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { m6h_solve_read(host.host, request.as_ptr(), request.len()) }, request);
    let answer = host.answer();
    assert_eq!(at(&answer, "refused"), &Value::Null, "{request}");
    answer
}

fn page(orbit: i64, limit: i64, after: &Value, at: &Value) -> String {
    let (after, at) = (after.canonical(), at.canonical());
    format!(r#"{{"read":"solve.unfinished","orbit":{orbit},"after":{after},"limit":{limit},"at":{at}}}"#)
}

#[test]
fn the_pages_of_three_orbits_after_a_few_turns() {
    let host = Host::open("orbit");
    // Five turns as one draft, and one more by its key.
    let (_, job) =
        host.invoke_with("operation.preview", r#"{"draft":{"recipe":[{"kind":"word","moves":[1,-4,301,802,-1200]}]}}"#);
    host.computed();
    host.present();
    std::thread::sleep(Duration::from_millis(300));
    let (committed, _) = host.invoke_with("operation.execute", &format!(r#"{{"preview":{job}}}"#));
    assert_eq!(status(&committed), "committed", "{}", committed.canonical());
    host.present();
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();

    let counts = read(&host, COUNTS);
    let mut kept = Vec::new();
    for orbit in [0, 33, 34] {
        let (switched, _) = host.invoke_with("orbit.switch", &format!(r#"{{"orbit":{orbit}}}"#));
        assert_eq!(status(&switched), "completed", "{}", switched.canonical());
        let certified = at(&read(&host, r#"{"read":"solve.roles"}"#), "value/certified").clone();
        let (mut request, mut pages, mut moved, mut turned) =
            (page(orbit, LIMIT, &Value::Null, &Value::Null), Vec::new(), 0, 0);
        loop {
            let answer = read(&host, &request);
            for row in at(&answer, "value/positions").as_array().expect("a list") {
                match field(row, "issue") {
                    "moved" => moved += 1,
                    "turned" => turned += 1,
                    other => panic!("{other}"),
                }
            }
            let next = at(&answer, "value/next").clone();
            pages.push(steady(&answer));
            if next == Value::Null {
                break;
            }
            request = page(orbit, LIMIT, &next, at(&answer, "reading"));
        }
        let row = &at(&counts, "value/facts/orbits").as_array().expect("35")[orbit as usize];
        assert_eq!([at(row, "moved"), at(row, "turned")], [&Value::Int(moved), &Value::Int(turned)], "{orbit}");
        assert!(pages.len() > 1, "O{orbit:02} has one page: {}", row.canonical());
        kept.push(object([
            ("orbit", Value::Int(orbit)),
            ("certified", certified),
            ("count", row.clone()),
            ("pages", Value::Array(pages)),
        ]));
    }
    // One page of the window's own length in the largest orbit, for the log alone.
    let request = page(5, 500, &Value::Null, &Value::Null);
    let mut times: Vec<Duration> = (0..11).map(|_| (Instant::now(), read(&host, &request)).0.elapsed()).collect();
    times.sort_unstable();
    println!("a page of 500 in O05, middle of 11: {:?}", times[5]);
    compare(kept);
}

fn compare(orbits: Vec<Value>) {
    let lines: Vec<String> = orbits.iter().map(|orbit| format!(" {}", orbit.canonical())).collect();
    let now = format!("[\n{}\n]\n", lines.join(",\n"));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, now).expect("the answers are written");
        return;
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    for (was, now) in was.lines().zip(now.lines()) {
        assert_eq!(was, now, "the host answers otherwise than the file: write it anew (the command stands above) and run the window's tests");
    }
    assert_eq!(was.lines().count(), now.lines().count(), "the file has another number of orbits: write it anew");
}
