//! The start states that `c600-k2-fixtures` makes for K2's solver-agent benchmark, judged from outside: by the kernel, and
//! by the product's host on copies of the sessions. tests/test_k2_fixtures.py checks the records made from them.

#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use c600_jumble::levels;
use c600_jumble::observe::cuts::{repair_list, rim_summary};
use c600_jumble::state::State;
use c600_jumble::twist::{Menu, Twist};
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, Snapshot, Step};
use c600_shell_host::preload::load_exact;
use c600_shell_host::turns::{Head, Opening, Turns};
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

    let row = json::parse(at(line, "operands/K").as_str().unwrap().as_bytes()).unwrap();
    let setup = word(at(&row, "setup"));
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

    // The setup row is the certified table's: its node is the star that takes X, and its path is the setup.
    let (node, orbit) = (at(&row, "node").as_i64().unwrap(), at(&row, "orbit").as_i64().unwrap());
    let star = |node: i64| {
        let step = [("node", Value::Int(node)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
        let step = step.into_iter().chain([("kind", Value::String("star".to_owned()))]);
        let step = Value::Object(step.map(|(name, value)| (name.to_owned(), value)).collect());
        let recipe = kernel.recipe(&Value::Array(vec![step])).unwrap();
        let [Step::Star(star)] = recipe.steps() else { panic!("a star is one step") };
        let path: Vec<i64> = star.path().iter().map(|&letter| letter.into()).collect();
        (path, kernel.letters(&recipe).unwrap().into_iter().map(i64::from).collect::<Vec<_>>())
    };
    let (path, letters) = star(node);
    assert_eq!(path, setup);
    assert_eq!(letters, [&prepare[..], &seed, &setup].concat(), "the word is the certified star, letter by letter");
    assert_ne!(star(node + 1).0, setup, "another node has another path");
    assert_eq!(kernel.orbit_buffers(orbit as usize), Some([a as usize, b as usize]));
    let taken = after(&kernel.solved(), &letters);
    assert!([x, a, b].iter().all(|&piece| place(&taken, piece) != piece) && moved(&taken) == 3);
}

/// M6's practice copy opens beside the solve through `session.practice`, which asks first, at the same state. Its history is
/// the opening and the solve's three turns, so four entries are there before the solver's first; the solve stays as it is.
#[test]
fn practice_starts_from_the_copy_beside_the_solve() {
    let (out, lines) = made(&["M6"]);
    let solve = out.0.join("M6/session");
    let host = Host::new(&repo().join("assets")).unwrap();
    host.resume(&solve, &menu()).unwrap();
    let before = host.status().unwrap();
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let args = |confirm: bool| {
        json::object([
            ("session", host::text(&out.0.join("practice")).unwrap()),
            ("fixture", host::text(&out.0.join("M6/practice/fixture.json")).unwrap()),
            ("confirm", Value::Bool(confirm)),
        ])
    };
    let unasked = host.lifecycle("session.practice", args(false)).unwrap_err();
    assert!(unasked.contains("KN5:input.confirmation_required"), "{unasked}");
    assert_eq!(host.status().unwrap(), before);
    let copy = host.lifecycle("session.practice", args(true)).unwrap();
    assert_ne!(at(&copy, "session"), at(&before, "session"));
    for status in [&before, &copy] {
        assert_eq!(at(status, "revision/digest"), at(&lines[0], "state_digest"));
    }
    let entries =
        |status: &Value| ["cursor", "length"].map(|key| at(status, "mechanical").get(key).unwrap().as_i64().unwrap());
    let turns = at(&lines[0], "history").as_i64().unwrap();
    assert_eq!((turns, entries(&before)), (3, [turns; 2]));
    assert_eq!(entries(&copy), [turns + 1; 2], "the opening is an entry of its own");
    assert_eq!(at(&copy, "mechanical/undo/target"), &Value::Int(turns + 1), "and lies below the turns");

    assert_eq!(std::fs::read(solve.join("journal")).unwrap(), journal);

    let Value::Object(mut back) = at(&copy, "practice").clone() else { panic!("a practice copy names its solve") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    let returned = host.lifecycle("session.practice", Value::Object(back)).unwrap();
    for key in ["session", "mechanical", "workspace", "protection", "revision/digest"] {
        assert_eq!(at(&returned, key), at(&before, key), "{key}");
    }
    // The way back resumes the solve, which adds the record of a new command epoch and nothing else.
    let resumed = std::fs::read(solve.join("journal")).unwrap();
    let added = resumed.strip_prefix(&journal[..]).expect("the solve's records are kept");
    let records = |bytes: &[u8]| String::from_utf8_lossy(bytes).matches("\"record\":").count();
    assert_eq!((records(added), String::from_utf8_lossy(added).contains("\"record\":\"command_epoch\"")), (1, true));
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

/// M8: the made poses are those of the I_a journal's first two records. Of the caps that can turn, exactly 57 and 86 are off
/// the lattice there, and the host's list at cap 57 is the kernel's, whole, with cap 86 as every second cap. After one record it is empty.
#[test]
fn the_made_jumble_state_has_repairs_at_the_named_cap() {
    let (out, _) = made(&["M8"]);
    let (session, assets) = (out.0.join("M8/session"), repo().join("assets"));
    let exact = load_exact(&assets).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let pinned = Arc::new(Menu::from_record(&exact, at(&file, "menu")).unwrap());
    let records = &at(&file, "journal/records").as_array().unwrap()[..2];
    let twists: Vec<Twist> = records.iter().map(|record| Twist::from_record(&exact, record).unwrap()).collect();
    let replayed = |n: usize| levels::replay(&exact, Some(pinned.clone()), &twists[..n], None).unwrap().unwrap();
    let off = |mut state: State| {
        let summary = rim_summary(&exact, &mut state, None, None).unwrap();
        let caps = at(&summary, "rows").as_array().unwrap().iter().enumerate();
        // A blocked cap has no count: it can neither turn nor be one of a repair's caps.
        caps.filter(|(_, row)| at(row, "N_c").as_i64().is_some_and(|n| n > 0)).map(|(cap, _)| cap).collect::<Vec<_>>()
    };

    let Ok(gate) = c600_shell_host::overlay::checkout_gate() else { panic!("the kernel check") };
    let mut turns = Turns::resume(Opening {
        kernel: Arc::new(Kernel::load(&assets).unwrap()),
        exact: Box::new(|| Ok(exact.clone())),
        folder: &session,
        menu_file: &menu(),
        overlay: None,
        gate: &gate,
        disk: None,
    })
    .unwrap();
    let Head::Jumbled(_, state) = turns.head().unwrap() else { panic!("M8 starts with Jumble on") };
    drop(turns);
    assert_eq!(state.digest(&exact), replayed(2).digest(&exact));
    assert_eq!(off(state), [57, 86]);

    let host = Host::new(&assets).unwrap();
    let start = host.resume(&session, &menu()).unwrap();
    let args = json::object([
        ("cap", Value::Int(57)),
        ("max_chunk", Value::Int(8)),
        ("snapshot", at(&start, "revision").clone()),
    ]);
    let receipt = host.invoke("jumble.repair.list", &args).unwrap();
    let Value::Object(mut list) = host.result(at(&receipt, "command").as_str().unwrap()).unwrap() else {
        panic!("no list: {}", receipt.canonical())
    };
    assert_eq!(list.remove("statement"), Some(Value::Null), "a list with rows needs no words");
    let kernels = |n: usize| repair_list(&exact, &replayed(n), 57, None, None, None).unwrap();
    assert_eq!(Value::Object(list.clone()), kernels(2));
    let rows: Vec<Vec<i64>> = list["rows"].as_array().unwrap().iter().map(word).collect();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|row| row.len() == 5 && row[1] == 86 && row[4] < 0), "x, d, y, z and N's change: {rows:?}");
    assert_eq!(at(&kernels(1), "rows"), &Value::Array(vec![]), "one record is not enough");
    let status = host.status().unwrap();
    assert_eq!(
        (at(&status, "revision"), at(&status, "mechanical")),
        (at(&start, "revision"), at(&start, "mechanical"))
    );
    host.close().unwrap();
}

/// M11: the entry that the reference opens is the journal's `e1`. Going back to it gives the digest recorded beside it, which
/// is not the present state's.
#[test]
fn the_first_entry_is_an_event_of_the_journal_with_its_recorded_state() {
    let (out, lines) = made(&["M11"]);
    let prepared = at(&lines[0], "prepared").as_array().unwrap();
    let host = Host::new(&repo().join("assets")).unwrap();
    let mut status = host.resume(&out.0.join("M11/session"), &menu()).unwrap();
    for entry in prepared.iter().rev() {
        assert_eq!(at(&status, "revision/head"), at(entry, "event"));
        assert_eq!(at(&status, "revision/digest"), at(entry, "post"));
        assert_eq!(at(&status, "mechanical/undo/target"), at(entry, "order"));
        let hint = json::object([("hint", at(&status, "mechanical/undo").clone())]);
        host.invoke("session.undo", &hint).unwrap();
        status = host.status().unwrap();
    }
    assert_eq!(at(&prepared[0], "event").as_str(), Some("e1"));
    assert_ne!(at(&prepared[0], "post"), at(&lines[0], "state_digest"));
    host.close().unwrap();
}
