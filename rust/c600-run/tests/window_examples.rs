//! The six examples of the window's research page (ADR-D02.5, `tools/looklab/data/design/examples`) are programs of the
//! language: each passes the checker and draws under the limits that the window's host gives a view, as it is shipped,
//! with every number that the window drags at both ends, and with the longest lists that the window writes into it. Of the
//! drawing's record there are here its fifteen fields, its rows and its colours; the whole of it is the host's to refuse
//! (`renderer/bridge/host/src/panels/record.rs`).

use std::path::Path;

use c600_check::check;
use c600_run::interp::{load, Host, Options, Request, RowTariff, Sink};
use c600_run::meter::{self, Amounts, Outcome};
use c600_run::value::Value;
use c600_syntax::{lower, parse};

/// `VIEW_LIMITS` of `renderer/bridge/host/src/lib.rs`.
const LIMITS: Amounts = Amounts { steps: 1 << 32, kernel_cost: 1 << 40, memory: 1 << 32, output: 1 << 26 };
const RECORD: &str = include_str!("../../../renderer/bridge/host/src/panels/record.rs");
const FIELDS: &str = "cuts edges ink kind label layout link radii rows size status v value x y";
/// The most that the host takes of one drawing: its rows, and the bytes of its record.
const MOST: (usize, usize) = (4096, 2 * 1024 * 1024);
const IDS: [&str; 6] = ["meeting", "orbits", "ring", "shells", "trend", "turns"];

fn folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/looklab/data/design/examples")
}

fn example(id: &str) -> String {
    std::fs::read_to_string(folder().join(id).with_extension("6cs")).unwrap_or_else(|error| panic!("{id}: {error}"))
}

/// The text with one of its numbers written anew, as the window does it: one whole line `    let <name> = <value>;`.
fn put(text: &str, name: &str, value: &str) -> String {
    let start = format!("    let {name} = ");
    assert_eq!(text.lines().filter(|line| line.starts_with(&start)).count(), 1, "one line for {name}");
    let line = |line: &str| if line.starts_with(&start) { format!("{start}{value};\n") } else { format!("{line}\n") };
    text.lines().map(line).collect()
}

fn nats(count: u64) -> String {
    let numbers: Vec<String> = (0..count).map(|n| (n + 9_000_000).to_string()).collect();
    format!("list<Nat>({})", numbers.join(", "))
}

/// A view is given nothing to read.
#[derive(Default)]
struct Window(Vec<(Value, usize)>);

impl Host for Window {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Err(meter::code::NOT_GRANTED)
    }
    fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
        Err(meter::code::NOT_GRANTED)
    }
    fn sink(
        &mut self,
        sink: &Sink,
        value: &Value,
        bytes: &[u8],
        _: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        assert!(matches!(sink, Sink::View), "an example writes something else than a view");
        self.0.push((value.clone(), bytes.len()));
        Ok(())
    }
}

/// Checks the text, runs it, and returns how many rows its drawing has.
fn draws(id: &str, text: &str) -> usize {
    let file = parse(text.as_bytes());
    assert!(file.diagnostics.is_empty(), "{id}: {:#?}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|error| panic!("{id}: {error}"));
    let report = check(&lowered.program).unwrap_or_else(|error| panic!("{id}: {error}"));
    assert!(report.diagnostics.is_empty(), "{id}: {:#?}", report.diagnostics);
    let loaded = load(&lowered.program).unwrap_or_else(|error| panic!("{id}: {error:?}"));
    let mut window = Window::default();
    let run = loaded.run(&format!("example_{id}"), "draw", vec![], &mut window, &Options::new(LIMITS)).expect("a run");
    assert_eq!(run.summary.outcome, Outcome::Completed, "{id}: {:?}", run.summary.stop);
    let [(Value::Record(record), bytes)] = &window.0[..] else { panic!("{id}: not one drawing") };
    assert!(*bytes <= MOST.1, "{id}: {bytes} bytes");
    let fields: Vec<(&str, &Value)> = record.fields().iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(fields.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(" "), FIELDS, "{id}");
    let list = |name: &str| match fields.iter().find(|(field, _)| *field == name) {
        Some((_, Value::List(list))) => list.items(),
        _ => panic!("{id}: {name} is no list"),
    };
    for ink in list("ink") {
        let Value::Text(token) = ink else { panic!("{id}: a colour is no text") };
        assert!(RECORD.contains(&format!("\"{}\"", token.as_str())), "{id}: the host has no colour {}", token.as_str());
    }
    assert!(list("rows").len() <= MOST.0, "{id}: too many rows");
    list("rows").len()
}

#[test]
fn every_example_of_the_window_draws() {
    let mut there: Vec<String> =
        std::fs::read_dir(folder()).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    there.sort();
    assert_eq!(there, IDS.map(|id| format!("{id}.6cs")));
    // Nobody has read a number of the solve in a file, so the two of the solve are empty as they are shipped.
    assert_eq!(IDS.map(|id| draws(id, &example(id))), [81, 0, 30, 600, 0, 60]);
}

#[test]
fn every_number_of_an_example_may_stand_at_its_ends() {
    let ends = [
        ("orbits", "orbit", ["0", "34"]),
        ("trend", "step", ["1", "9007199254740991"]),
        ("meeting", "cap", ["0", "599"]),
        ("shells", "cell", ["0", "599"]),
        ("shells", "steps", ["0", "15"]),
        ("ring", "ring", ["1", "20"]),
        ("turns", "turn", ["0", "59"]),
    ];
    for (id, name, values) in ends {
        for value in values {
            draws(id, &put(&example(id), name, value));
        }
    }
}

#[test]
fn an_example_takes_the_longest_lists_that_the_window_writes() {
    let words: Vec<String> =
        (0..35).map(|orbit| format!("\"O{orbit:02}: 14,400 of 14,400 left, step 9007199254740991\"")).collect();
    assert!(words.iter().all(|word| word.len() - 2 <= 64), "a label is longer than the host takes");
    let text = put(&example("orbits"), "left", &nats(35));
    assert_eq!(draws("orbits", &put(&text, "words", &format!("list<Text>({})", words.join(", ")))), 35);
    let text = put(&example("trend"), "steps", &nats(MOST.0 as u64));
    assert_eq!(draws("trend", &put(&text, "all_n", &nats(MOST.0 as u64))), MOST.0);
}
