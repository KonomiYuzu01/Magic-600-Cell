//! The start states that `c600-k2-fixtures` makes for K2's solver-agent benchmark, judged from outside: by the kernel, and
//! by the product's host on copies of the sessions. tests/test_k2_fixtures.py checks the records made from them.

#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;

use std::path::{Path, PathBuf};
use std::process::Command;

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, Snapshot};
use host::Host;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn repo() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}
fn menu() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}

/// The start states of `tasks` in a folder of the test's own, and the line of each.
fn made(tasks: &[&str]) -> (Temp, Vec<Value>) {
    let name = format!("k2-fixtures-{}-{}", tasks.concat(), std::process::id());
    let out = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
    let mut command = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"));
    command.arg("--assets").arg(repo().join("assets")).arg("--menu").arg(menu()).arg("--out").arg(&out.0);
    let done = command.args(tasks.iter().flat_map(|task| ["--task", task])).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let lines = done.stdout.split(|&byte| byte == b'\n').filter(|line| !line.is_empty());
    let lines: Vec<Value> = lines.map(|line| json::parse(line).unwrap()).collect();
    assert_eq!(lines.len(), tasks.len());
    (out, lines)
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}
fn word(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|letter| letter.as_i64().unwrap()).collect()
}

/// M3: the setup and the library's seed bring X home from the prepared state, Z is home already, and nothing but the star's
/// three pieces is away from home.
#[test]
fn one_star_of_the_library_brings_the_named_piece_home() {
    let (_out, lines) = made(&["M3"]);
    let (line, kernel) = (&lines[0], Kernel::load(&repo().join("assets")).unwrap());
    let operand = |name: &str| at(line, "operands").get(name).and_then(Value::as_i64).unwrap();
    let (x, z, a, b, locked) = (operand("X"), operand("Z"), operand("A"), operand("B"), operand("P"));
    let after = |state: &Snapshot, letters: &[i64]| {
        let locks = kernel.protected_set(&[locked]).unwrap();
        match kernel.derive(state, &kernel.word(letters).unwrap(), &locks).unwrap() {
            Derivation::Derived(derived) => derived.state,
            Derivation::Refused(refused) => panic!("{refused:?}"),
        }
    };
    let place = |state: &Snapshot, piece: i64| kernel.positions(state, &[piece]).unwrap()[0].position.unwrap() as i64;

    let steps = at(line, "prepared").as_array().unwrap();
    let rows: Vec<_> = steps.iter().map(|step| at(step, "row").as_str().unwrap()).collect();
    assert_eq!(rows[3..], ["protection.orbit.set", "operation.execute"], "the prepared star is the newest entry");
    let start = after(&kernel.solved(), &word(at(&steps[4], "letters")));
    assert_eq!(start.digest(), at(line, "state_digest").as_str().unwrap());
    assert_eq!([place(&start, x), place(&start, b), place(&start, a), place(&start, z)], [b, a, x, z]);
    let moved =
        |state: &Snapshot| state.labels().iter().enumerate().filter(|(slot, &label)| *slot as i32 != label).count();
    assert_eq!(moved(&start), 3, "a three-cycle of an orbit whose pieces have one sticker");

    let setup = word(at(&json::parse(at(line, "operands/K").as_str().unwrap().as_bytes()).unwrap(), "setup"));
    let library = at(line, "library").as_array().unwrap();
    let seed = library.iter().find(|entry| {
        Some(format!("macro/{}", at(entry, "name").as_str().unwrap()).as_str()) == at(line, "operands/S").as_str()
    });
    let seed = word(at(seed.unwrap(), "letters"));
    let prepare: Vec<i64> = setup.iter().rev().map(|letter| -letter).collect();
    assert!(!setup.is_empty());
    let home = |parts: [&[i64]; 3]| after(&start, &parts.concat()).digest() == kernel.solved().digest();
    assert!(home([&prepare, &seed, &setup]));
    assert!(!home([&setup, &seed, &prepare]), "Prepare and Cleanup are not interchangeable");
    assert!(!home([&[], &seed, &[]]), "the macro needs its setup");
}

/// M6's practice copy opens beside the solve through `session.practice`, at the same state, and leaves the solve alone.
#[test]
fn practice_starts_from_the_copy_beside_the_solve() {
    let (out, lines) = made(&["M6"]);
    let solve = out.0.join("M6/session");
    let host = Host::new(&repo().join("assets")).unwrap();
    let before = host.resume(&solve, &menu()).unwrap();
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let args = json::object([
        ("session", host::text(&out.0.join("practice")).unwrap()),
        ("fixture", host::text(&out.0.join("M6/practice/fixture.json")).unwrap()),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = host.lifecycle("session.practice", args).unwrap();
    assert_ne!(at(&copy, "session"), at(&before, "session"));
    for status in [&before, &copy] {
        assert_eq!(at(status, "revision/digest"), at(&lines[0], "state_digest"));
    }
    assert_ne!(at(&copy, "practice"), &Value::Null);
    assert_eq!(std::fs::read(solve.join("journal")).unwrap(), journal);
    host.close().unwrap();
}

/// The reference's one turn (cap 57, item 17) blocks the exit from Jumble at M7's start state, and its undo frees it.
#[test]
fn one_jumbling_turn_blocks_the_exit_until_it_is_undone() {
    let (out, lines) = made(&["M7", "M6"]);
    let practice = json::parse(&std::fs::read(out.0.join("M6/practice/fixture.json")).unwrap()).unwrap();
    let Value::Object(mut letter) = at(&practice, "committed").as_array().unwrap()[0].get("rotation").unwrap().clone()
    else {
        panic!("a turn's binding is an object")
    };
    let request = letter["request"].as_str().unwrap().rsplit_once('|').unwrap().0.to_owned();
    letter.insert("request".to_owned(), Value::String(format!("{request}|17\n")));

    let host = Host::new(&repo().join("assets")).unwrap();
    host.resume(&out.0.join("M7/session"), &menu()).unwrap();
    let revision = || ("revision", at(&host.status().unwrap(), "revision").clone());
    let answer = |receipt: Value| at(&receipt, "status/name").as_str().unwrap().to_owned();
    assert_eq!(answer(host.invoke("jumble.on", &json::object([revision()])).unwrap()), "committed");
    let turn = json::object([("cap", Value::Int(57)), ("letter", Value::Object(letter)), revision()]);
    assert_eq!(answer(host.invoke("jumble.twist.menu", &turn).unwrap()), "committed");
    let there = host.status().unwrap();
    let refused = host.invoke("jumble.off", &json::object([revision()])).unwrap();
    assert_eq!(at(&refused, "status/name").as_str(), Some("refused"), "{}", refused.canonical());
    assert_eq!(host.status().unwrap(), there, "the refusal changes nothing");
    let undo = json::object([("hint", at(&there, "mechanical/undo").clone())]);
    assert_eq!(answer(host.invoke("session.undo", &undo).unwrap()), "committed");
    assert_eq!(answer(host.invoke("jumble.off", &json::object([revision()])).unwrap()), "committed");
    assert_eq!(at(&host.status().unwrap(), "revision/digest"), at(&lines[0], "state_digest"));
    host.close().unwrap();
}
