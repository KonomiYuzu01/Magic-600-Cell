//! The start states that `c600-k2-fixtures` makes for K2's solver-agent benchmark, judged from outside: by the kernel, and
//! by the product's host on copies of the sessions. tests/test_k2_fixtures.py checks the records made from them.

#[allow(dead_code)]
#[path = "../src/bin/c600-k2-fixtures/heights.rs"]
mod heights;
#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;
#[path = "../src/bin/c600-k2-fixtures/mt19937.rs"]
mod mt19937;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use c600_jumble::levels;
use c600_jumble::observe;
use c600_jumble::observe::cuts::{repair_list, rim_summary};
use c600_jumble::q5::{matmul, Mat4};
use c600_jumble::state::{Pose, State, Status as Admissibility};
use c600_jumble::twist::{Menu, Twist};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, Snapshot, Step};
use c600_session::journal::{frame, scan};
use c600_shell_host::preload::load_exact;
use c600_shell_host::turns::{Head, Opening, Puzzle, Turns};
use heights::{parse_heights, LeftHeights, TempDir};
use host::Host;
use mt19937::Mt19937;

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
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let number = MADE.fetch_add(1, Ordering::Relaxed);
    let name = format!("k2-fixtures-{}-{}-{number}", tasks.concat(), std::process::id());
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

/// Two makings of a start state are equal, byte for byte: a solve, one with an unsaved document, one with a practice copy
/// beside it, one that has Jumble on, and one with two logs beside it, preferences and an unsaved document. What a session
/// draws at random when the program makes it (its name, its epoch) is fixed here.
#[test]
fn two_makings_of_a_start_state_are_equal() {
    let (one, lines) = made(&["M1", "M2", "M6", "M8", "M10"]);
    let (two, mut again) = made(&["M10", "M8", "M6", "M2", "M1"]);
    again.reverse();
    assert_eq!(lines, again);
    let (one, two) = (snapshot_dir(&one.0), snapshot_dir(&two.0));
    assert_eq!(one.keys().collect::<Vec<_>>(), two.keys().collect::<Vec<_>>());
    for (name, bytes) in &one {
        assert!(bytes == &two[name], "{} differs", name.display());
    }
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

/// M2: a solved puzzle without a lock, both histories empty, and one script that was never saved. What must never happen:
/// the start holds another action, the script comes back as saved or not at all, or the first day's end loses it: after two
/// turns, one undo and a close, the text, the head and the redo of the second turn are there again, and nothing else is.
#[test]
fn the_second_day_begins_with_an_unsaved_script_and_empty_histories() {
    let (out, lines) = made(&["M2"]);
    let (line, session) = (&lines[0], out.0.join("M2/session"));
    let kernel = Kernel::load(&repo().join("assets")).unwrap();
    assert_eq!(at(line, "state_digest").as_str(), Some(kernel.solved().digest()));
    for empty in ["prepared", "locks", "library", "documents"] {
        assert_eq!(at(line, empty), &Value::Array(vec![]), "{empty}");
    }
    let mut names: Vec<_> = snapshot_dir(&session).into_keys().collect();
    names.sort();
    let host = Host::new(&repo().join("assets")).unwrap();
    let start = host.resume(&session, &menu()).unwrap();
    let entries =
        |status: &Value, kind: &str| ["cursor", "length"].map(|key| at(at(status, kind), key).as_i64().unwrap());
    for history in ["mechanical", "desk", "workspace"] {
        assert_eq!(entries(&start, history), [0, 0], "{history}");
        assert_eq!(
            (at(&start, history).get("undo"), at(&start, history).get("redo")),
            (Some(&Value::Null), Some(&Value::Null))
        );
    }
    let [draft] = at(&start, "drafts/back").as_array().unwrap() else { panic!("one unsaved document: {names:?}") };
    let own = || {
        assert_eq!(at(&host.documents().unwrap(), "documents").as_array().unwrap().len(), 1);
        let document = host.document(draft.as_str().unwrap()).unwrap();
        ["kind", "file", "dirty", "contents"].map(|key| at(&document, key).clone())
    };
    let kept = own();
    let [kind, file, dirty, contents] = &kept;
    assert_eq!((kind.as_str(), file, dirty), (Some("script"), &Value::Null, &Value::Bool(true)));
    assert!(contents.as_str().unwrap().contains("\n# "), "it has a comment of the solver's");
    let program = value(&host, "file.document.compile", &json::object([("document", draft.clone())]));
    assert_eq!(at(&program, "passed"), &Value::Bool(true), "{}", program.canonical());

    let turns: Vec<Value> = script_turns("B2", &["T1", "T2"]);
    for turn in &turns {
        let receipt = host.invoke("twist.apply", turn).unwrap();
        assert_eq!(at(&receipt, "status/name").as_str(), Some("committed"), "{}", receipt.canonical());
    }
    let hint = json::object([("hint", at(&host.status().unwrap(), "mechanical/undo").clone())]);
    host.invoke("session.undo", &hint).unwrap();
    let left = host.status().unwrap();
    assert_eq!((entries(&left, "mechanical"), entries(&left, "workspace")), ([1, 2], [0, 0]));
    host.close().unwrap();

    let back = host.resume(&session, &menu()).unwrap();
    assert_eq!(at(&back, "drafts/back"), &Value::Array(vec![draft.clone()]));
    assert_eq!(own(), kept);
    for key in ["revision/digest", "mechanical", "desk", "workspace", "protection"] {
        assert_eq!(at(&back, key), at(&left, key), "{key}");
    }
    assert_ne!(at(&back, "revision/epoch"), at(&left, "revision/epoch"), "a second day has a new epoch");
    host.close().unwrap();
}

/// The turns `<name>.cap` and `<name>.rotation` of a reference script, as `twist.apply` takes them from the pinned menu.
fn script_turns(script: &str, names: &[&str]) -> Vec<Value> {
    let folder = repo().join("renderer/shell/k2_reference/scripts");
    let script = json::parse(&std::fs::read(folder.join(format!("{script}.json"))).unwrap()).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let exact = load_exact(&repo().join("assets")).unwrap();
    let menu = Menu::from_record(&exact, at(&file, "menu")).unwrap();
    let turn = |name: &&str| {
        let operand = |part: &str| {
            let operand = at(&script, "operands").get(&format!("{name}.{part}")).unwrap();
            at(operand, "value").as_i64().unwrap()
        };
        let (cap, item) = (operand("cap"), operand("rotation"));
        let binding = Binding {
            request: menu_request(&menu.identity, &menu.order, item as u64),
            cap: cap as u32,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
        };
        let Value::Object(mut rotation) = binding.to_json() else { panic!("a binding is an object") };
        rotation.remove("cap");
        json::object([("cap", Value::Int(cap)), ("rotation", Value::Object(rotation))])
    };
    names.iter().map(turn).collect()
}

/// M5: no orbit is locked; the named piece is away from home and in the layer that the reference looks at, and the
/// reference's turn moves it. The turn is one of the cell that the layer is around, so the piece stays in the layer. With
/// any orbit locked that turn would be refused, so the task has no lock.
#[test]
fn the_turn_of_the_reference_moves_the_named_piece_within_the_layer() {
    let (_out, lines) = made(&["M5"]);
    let (line, kernel) = (&lines[0], Kernel::load(&repo().join("assets")).unwrap());
    let operand = |name: &str| at(line, "operands").get(name).and_then(Value::as_i64).unwrap();
    let steps = at(line, "prepared").as_array().unwrap();
    assert_eq!((steps.len(), at(&steps[0], "row").as_str()), (1, Some("operation.execute")));
    assert_eq!(at(line, "locks"), &Value::Array(vec![]));
    let after = |state: &Snapshot, letters: &[i64], locks: &[i64]| {
        kernel.derive(state, &kernel.word(letters).unwrap(), &kernel.protected_set(locks).unwrap()).unwrap()
    };
    let derived = |derivation| match derivation {
        Derivation::Derived(derived) => derived.state,
        Derivation::Refused(refused) => panic!("{refused:?}"),
    };
    let start = derived(after(&kernel.solved(), &word(at(&steps[0], "letters")), &[]));
    assert_eq!(start.digest(), at(line, "state_digest").as_str().unwrap());

    let script = std::fs::read(repo().join("renderer/shell/k2_reference/scripts/B5.json")).unwrap();
    let script = json::parse(&script).unwrap();
    let looked = |name: &str| at(at(&script, "operands").get(name).unwrap(), "value").as_i64().unwrap();
    let layer = kernel.layer_members(looked("filter.cell"), looked("filter.layer")).unwrap().pieces;
    let place = |state: &Snapshot| kernel.positions(state, &[operand("Q")]).unwrap()[0].position.unwrap();
    assert!(layer.contains(&place(&start)) && place(&start) as i64 != operand("Q"));

    let exact = load_exact(&repo().join("assets")).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let menu = Menu::from_record(&exact, at(&file, "menu")).unwrap();
    let twist = &menu.for_cap(&exact, operand("T.cap") as usize).unwrap()[operand("T.rotation") as usize];
    let letters = exact.kplus.a4_word(twist.grip, twist.kidx.unwrap()).unwrap();
    assert_eq!(letters.len(), 1, "one turn");
    let end = derived(after(&start, &letters, &[]));
    assert!(place(&end) != place(&start) && layer.contains(&place(&end)));
    assert_eq!(operand("T.cap"), looked("filter.cell"));
    for orbit in 0..35 {
        assert!(
            matches!(after(&start, &letters, &[orbit]), Derivation::Refused(_)),
            "orbit {orbit} lets the turn pass"
        );
    }
    // The scripted play says where the piece ends.
    let table = json::parse(&std::fs::read(repo().join("renderer/shell/k2_reference/rehearse.json")).unwrap()).unwrap();
    let ended = place(&end);
    let names = c600_names::Names::new(Arc::new(kernel), exact).unwrap();
    let name = names.typed(c600_names::Object::Position(ended)).unwrap();
    let said = at(&table, "says/M5").as_str().unwrap();
    assert!(said.contains(&format!("{name} ")) && said.contains("is in the second layer"), "{name}: {said}");
}

/// What a reopening must never lose, on M5's start state with all that a solver can set there: a lock, the working orbit, the
/// buffers, the Target and the three phases of the draft. The start state itself has none of them.
#[test]
fn a_reopening_keeps_the_lock_the_names_and_the_draft() {
    let (out, lines) = made(&["M5"]);
    let session = out.0.join("M5/session");
    let host = Host::new(&repo().join("assets")).unwrap();
    let start = host.resume(&session, &menu()).unwrap();
    assert_eq!(at(&start, "protection"), &Value::Array(vec![]));
    let done = |row: &str, args: Value| {
        let receipt = host.invoke(row, &args).unwrap();
        assert_eq!(at(&receipt, "status/name").as_str(), Some("completed"), "{row}: {}", receipt.canonical());
    };
    let text = |text: &str| Value::String(text.to_owned());
    let kernel = Kernel::load(&repo().join("assets")).unwrap();
    done("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(6), Value::Int(12)]))]));
    done("orbit.switch", json::object([("orbit", Value::Int(33))]));
    for (role, position) in ["A", "B"].into_iter().zip(kernel.orbit_buffers(33).unwrap()) {
        done("buffer.assign", json::object([("role", text(role)), ("position", Value::Int(position as i64))]));
    }
    let named = at(&lines[0], "operands/Q").clone();
    done("target.current.set", json::object([("piece", named), ("destination", Value::Int(431))]));
    for (phase, word) in [("Prepare", "word[5,-8]"), ("Core", "word[3,-4,5]"), ("Cleanup", "word[8,-5]")] {
        done(
            "operation.phase.edit",
            json::object([("phase", text(phase)), ("word", json::object([("text", text(word))]))]),
        );
    }
    let stands = || {
        let Value::Object(mut roles) = host.reading("solve.roles").unwrap() else { panic!("the roles are an object") };
        roles.remove("revision");
        let status = host.status().unwrap();
        let digest = at(&status, "revision/digest").clone();
        (at(&status, "protection").clone(), Value::Object(roles), host.reading("draft.phases").unwrap(), digest)
    };
    let kept = stands();
    assert_eq!(kept.0, Value::Array(vec![Value::Int(6), Value::Int(12)]));
    assert_eq!(at(&kept.1, "target/current"), &Value::Bool(true));
    let letters: Vec<_> = at(&kept.2, "phases").as_array().unwrap().iter().map(|p| word(at(p, "letters"))).collect();
    assert_eq!(letters, [vec![5, -8], vec![3, -4, 5], vec![8, -5]]);
    for opening in ["first", "second"] {
        host.close().unwrap();
        host.resume(&session, &menu()).unwrap();
        assert_eq!(stands(), kept, "the {opening} reopening");
    }
    host.close().unwrap();
}

/// M6's practice copy opens beside the solve through `session.practice`, which asks first, at the same state. Its journal is
/// the opening and the solve's three turns, and practice begins behind them (K2 gap 13): there is nothing to undo before
/// the solver's first turn. The solve stays as it is.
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
    assert_eq!((entries(&copy), at(&copy, "mechanical/undo")), ([0; 2], &Value::Null), "practice begins here");
    let made = c600_session::command_store::SessionDisk::read_only(&out.0.join("practice")).unwrap().inspect().unwrap();
    assert_eq!(made.transactions.len() as i64, turns + 1, "the opening is an action of its own, before the turns");

    assert_eq!(std::fs::read(solve.join("journal")).unwrap(), journal);

    let Value::Object(mut back) = at(&copy, "practice").clone() else { panic!("a practice copy names its solve") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    let returned = host.lifecycle("session.practice", Value::Object(back)).unwrap();
    for key in ["session", "mechanical", "desk", "workspace", "protection", "revision/digest"] {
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
    let jumbled = at(&there, "revision/digest").clone();
    let refused = host.invoke("jumble.off", &json::object([revision()])).unwrap();
    assert_eq!(at(&refused, "status/name").as_str(), Some("refused"), "{}", refused.canonical());
    assert_eq!(host.status().unwrap(), there, "the refusal changes nothing");
    // The crossing and the turn are in the journal: after a restart the program stands there with Jumble on, and says no again.
    host.close().unwrap();
    let there = host.resume(&out.0.join("M7/session"), &menu()).unwrap();
    assert_eq!(at(&there, "revision/digest"), &jumbled);
    let refused = host.invoke("jumble.off", &json::object([revision()])).unwrap();
    assert_eq!(at(&refused, "status/name").as_str(), Some("refused"), "{}", refused.canonical());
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
    // The host's worker computes the list: its receipt comes when it is whole.
    let Value::Object(mut list) = value(&host, "jumble.repair.list", &args) else { panic!("no list") };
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
/// is not the present state's. The layout step after the moves is no move, and the window reads its layout.
#[test]
fn the_first_entry_is_an_event_of_the_journal_with_its_recorded_state() {
    let (out, lines) = made(&["M11"]);
    let prepared = at(&lines[0], "prepared").as_array().unwrap();
    let host = Host::new(&repo().join("assets")).unwrap();
    let mut status = host.resume(&out.0.join("M11/session"), &menu()).unwrap();
    let [moves @ .., layout] = prepared else { panic!("no entries") };
    assert_eq!((at(&lines[0], "history").as_i64(), at(layout, "row").as_str()), (Some(3), Some("work.layout.set")));
    assert_eq!((moves.len(), at(&status, "workspace/undo/target")), (3, at(layout, "order")));
    let layouts = host.reading("layout.hand").unwrap();
    assert_eq!((at(&layouts, "at").as_i64(), at(&layouts, "steps").as_array().unwrap().len()), (Some(1), 1));
    assert!(at(&layouts, "steps").as_array().unwrap()[0].as_str().is_some());
    for entry in moves.iter().rev() {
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

/// M9: the research steps of the reference script, with its own operands, on two copies of the start state: a new research
/// session beside the solve, granted the files that lie there, imports the claim's archive, finds the claim ready, passes
/// its check, opens the report and reproduces the run. No file is missing and none is idle, and the solve stays as it is.
#[test]
fn the_reference_check_of_the_claim_plays_twice_beside_the_solve() {
    let (out, lines) = made(&["M9"]);
    let script = std::fs::read(repo().join("renderer/shell/k2_reference/scripts/B9.json")).unwrap();
    let script = json::parse(&script).unwrap();
    let operand = |name: &str| at(&script, "operands").get(name).unwrap().get("value").unwrap().clone();
    let documents = at(&lines[0], "documents").as_array().unwrap();
    let mut granted: Vec<&str> = documents.iter().map(|file| at(file, "name").as_str().unwrap()).collect();
    granted.sort_unstable();

    for unit in ["first", "second"] {
        let unit = out.0.join(unit);
        copy_dir(&out.0.join("M9"), &unit);
        let host = Host::new(&repo().join("assets")).unwrap();
        host.resume(&unit.join("session"), &menu()).unwrap();
        let before = host.status().unwrap();
        assert_eq!(at(&before, "revision/digest"), at(&lines[0], "state_digest"));
        let journal = || std::fs::read(unit.join("session/journal")).unwrap();
        let solve = journal();

        let opened = host.research_open(&unit.join("research")).unwrap();
        assert_eq!(at(&opened, "profile").as_str(), Some("research"), "{}", opened.canonical());
        assert_eq!(at(&opened, "restored/imports"), &Value::Array(vec![]), "a new session holds nothing");
        for file in documents {
            let name = at(file, "name").as_str().unwrap();
            let grant = host.research_grant(name, &unit.join("files").join(name)).unwrap();
            assert_eq!((at(&grant, "state").as_str(), at(&grant, "sha256")), (Some("ready"), at(file, "sha256")));
        }

        let (mut answers, mut run) = (BTreeMap::new(), Value::Null);
        for step in at(&script, "steps").as_array().unwrap() {
            let Some(row) = step.get("command").and_then(Value::as_str) else { continue };
            let Value::Object(mut args) = at(step, "arguments").clone() else { panic!("arguments are an object") };
            for given in args.values_mut() {
                *given = match (given.get("operand"), given.get("value")) {
                    (Some(name), _) => operand(name.as_str().unwrap()),
                    (None, Some(value)) => value.clone(),
                    (None, None) => {
                        assert_eq!(at(given, "from").as_str(), Some("3a.run"));
                        run.clone()
                    }
                };
            }
            let read = host.research_row(row, &Value::Object(args)).unwrap();
            let id = at(step, "id").as_str().unwrap();
            assert_eq!(at(&read, "state").as_str(), Some("current"), "step {id}: {}", read.canonical());
            let answer = at(&read, "answer/answer").clone();
            if id == "3a" {
                run = at(&answer, "run").clone();
            }
            answers.insert(id, answer);
        }

        assert_eq!(answers.keys().copied().collect::<Vec<_>>(), ["2a", "2b", "3a", "4a", "4b"]);
        let first = |value: &Value| value.as_array().unwrap()[0].clone();
        assert_eq!(at(&answers["2a"], "manifest/name"), &operand("manifest"));
        let preflight = at(&first(at(&answers["2b"], "rows")), "preflight").clone();
        assert_eq!(at(&preflight, "kind").as_str(), Some("ready"));
        assert_eq!(at(&answers["3a"], "outcome").as_str(), Some("completed"));
        assert_eq!(at(&first(at(&answers["3a"], "checks")), "verdict/kind").as_str(), Some("pass"));
        assert_eq!(at(&answers["4a"], "report/verdict/kind").as_str(), Some("pass"));
        assert_eq!(at(&answers["4b"], "answer/kind").as_str(), Some("same"));

        let Value::Object(inputs) = operand("inputs") else { panic!("the inputs are a map") };
        let needed = [vec![operand("manifest")], operand("members").as_array().unwrap().to_vec()].concat();
        let read_by_claim = at(&preflight, "inputs").as_array().unwrap().iter().map(|input| at(input, "path").clone());
        let needed = needed.into_iter().chain(inputs.into_values()).chain(read_by_claim);
        let needed: BTreeSet<String> = needed.map(|name| name.as_str().unwrap().to_owned()).collect();
        assert_eq!(granted, needed.iter().collect::<Vec<_>>(), "the files are those that the reference needs");

        assert_eq!(host.status().unwrap(), before);
        assert!(journal() == solve, "the solve's journal is as it was");
        host.close().unwrap();
    }
}

/// The state after `letters`, counted from the first state by the kernel alone.
fn counted(kernel: &Kernel, letters: &[i64]) -> String {
    if letters.is_empty() {
        return kernel.solved().digest().to_owned();
    }
    let none = kernel.protected_set(&[]).unwrap();
    match kernel.derive(&kernel.solved(), &kernel.word(letters).unwrap(), &none).unwrap() {
        Derivation::Derived(derived) => derived.state.digest().to_owned(),
        Derivation::Refused(refused) => panic!("{refused:?}"),
    }
}

/// The turns of a log, each a commit of one word. The states that the log records are those that the kernel counts.
fn turns_of(kernel: &Kernel, bytes: &[u8]) -> Vec<i64> {
    let record = json::parse(bytes).unwrap();
    let log = at(&record, "payload/log");
    assert_eq!(at(log, "start/kind").as_str(), Some("solved"));
    let mut letters = Vec::new();
    for step in at(log, "history/moves").as_array().unwrap() {
        assert_eq!(at(step, "pre/sha256").as_str().unwrap(), counted(kernel, &letters));
        let [part] = at(step, "recipe").as_array().unwrap() else { panic!("one word: {}", step.canonical()) };
        letters.extend(word(at(part, "moves")));
        assert_eq!(at(step, "post/sha256").as_str().unwrap(), counted(kernel, &letters));
    }
    assert_eq!(at(log, "saved/state/sha256").as_str().unwrap(), counted(kernel, &letters));
    letters
}

/// Sends `row`, and answers its receipt once its job has ended. A row of one document goes with what the host says of it,
/// as the window sends it.
fn receipt(host: &Host, row: &str, args: &Value) -> Value {
    let sent = match args.get("document") {
        None => host.invoke(row, args).unwrap(),
        Some(id) => {
            let shown = host.document(id.as_str().unwrap()).unwrap();
            let mark = ["document", "number", "edit", "sha256", "file"].map(|key| (key, at(&shown, key).clone()));
            let expect = [("opening", at(&shown, "opening").clone()), ("document", json::object(mark))];
            host.invoke_on(&json::object(expect), row, args).unwrap()
        }
    };
    let command = at(&sent, "command");
    for _ in 0..60_000 {
        host.pump().unwrap();
        let answer = host.receipts().unwrap();
        let ended =
            at(&answer, "receipts").as_array().unwrap().iter().find(|receipt| at(receipt, "command") == command);
        if let Some(ended) = ended {
            return ended.clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("`{row}` does not end")
}

/// The value that `row` gives.
fn value(host: &Host, row: &str, args: &Value) -> Value {
    let receipt = receipt(host, row, args);
    assert_eq!(at(&receipt, "code"), &Value::Null, "{}", receipt.canonical());
    host.result(at(&receipt, "command").as_str().unwrap()).unwrap()
}

/// M10's solve is one live turn of the generator 5, and one undo leads back to the first state.
#[test]
fn the_log_task_starts_after_one_turn() {
    let (out, lines) = made(&["M10"]);
    let (line, kernel) = (&lines[0], Kernel::load(&repo().join("assets")).unwrap());
    let [entry] = at(line, "prepared").as_array().unwrap() else { panic!("one entry") };
    assert_eq!((at(entry, "row").as_str(), word(at(entry, "letters"))), (Some("twist.apply"), vec![5]));
    assert_eq!(at(line, "state_digest").as_str().unwrap(), counted(&kernel, &[5]));
    assert_eq!(at(line, "puzzle").as_str(), Some("jumble-off"));

    let host = Host::new(&repo().join("assets")).unwrap();
    let start = host.resume(&out.0.join("M10/session"), &menu()).unwrap();
    assert_eq!(at(&start, "revision/digest"), at(line, "state_digest"));
    let entries = |status: &Value| ["cursor", "length"].map(|key| at(at(status, "mechanical"), key).as_i64().unwrap());
    assert_eq!(entries(&start), [1, 1]);
    host.invoke("session.undo", &json::object([("hint", at(&start, "mechanical/undo").clone())])).unwrap();
    let first = host.status().unwrap();
    assert_eq!((at(&first, "revision/digest").as_str().unwrap(), entries(&first)), (kernel.solved().digest(), [0, 1]));
    host.close().unwrap();
}

/// M10's two logs: the good one has the live turns 1 and 2 from the solve's first state, and the other one is the same but
/// for one digit of the state that the log records for its end.
#[test]
fn one_digit_of_a_recorded_state_differs_between_the_logs() {
    let (out, lines) = made(&["M10"]);
    let kernel = Kernel::load(&repo().join("assets")).unwrap();
    let files = snapshot_dir(&out.0.join("M10/files"));
    let names: Vec<_> = files.keys().map(|name| name.to_str().unwrap()).collect();
    assert_eq!(names, ["log-1.c600log", "log-2.c600log"]);
    for (row, (name, bytes)) in at(&lines[0], "documents").as_array().unwrap().iter().zip(&files) {
        assert_eq!(at(row, "name").as_str(), name.to_str());
        assert_eq!(at(row, "sha256").as_str().unwrap(), c600_digest::sha256_hex(bytes));
    }
    let [damaged, good] = names[..] else { unreachable!() };
    let [damaged, good] = [damaged, good].map(|name| std::str::from_utf8(&files[Path::new(name)]).unwrap());
    assert_eq!(turns_of(&kernel, good.as_bytes()), [1, 2]);

    assert_eq!(damaged.len(), good.len());
    let differs: Vec<_> = (0..good.len()).filter(|&n| damaged.as_bytes()[n] != good.as_bytes()[n]).collect();
    let [differs] = differs[..] else { panic!("the logs differ in {} bytes", differs.len()) };
    let [bad, state] = [damaged, good].map(|log| {
        let record = json::parse(log.as_bytes()).unwrap();
        at(&record, "payload/log/saved/state/sha256").as_str().unwrap().to_owned()
    });
    assert_ne!(bad, state);
    assert_eq!(good.replacen(&state, &bad, 9).matches(&bad).count(), 2, "the last turn records the same state");
    assert_eq!(damaged.find(&bad).map(|place| (place..place + 64).contains(&differs)), Some(true));
}

/// M10's preferences stand where the program keeps those of a solve, in its inventory, and are a look as the window stores
/// one (`Appearance.Store` of tools/looklab/app/Chrome). The design data know each choice, and none is the shipped one.
#[test]
fn no_preference_of_the_log_task_is_a_default() {
    let (out, _) = made(&["M10"]);
    let stored = json::parse(&std::fs::read(out.0.join("M10/session/workspace.json")).unwrap()).unwrap();
    let mut look: BTreeMap<_, _> = at(&stored, "inventory/preferences")
        .as_str()
        .expect("the solve has preferences")
        .lines()
        .map(|line| line.split_once('=').unwrap())
        .collect();
    let design = repo().join("tools/looklab/data/design");
    let read = |file: PathBuf| std::fs::read_to_string(file).unwrap();
    // The design data have fractions, which the kernel's JSON does not read.
    let after = |text: &str, key: &str| text.split_once(&format!("\"{key}\":")).unwrap().1.to_owned();

    let theme = look.remove("theme").unwrap();
    let mut themes: Vec<_> = std::fs::read_dir(design.join("themes")).unwrap().map(|e| e.unwrap().path()).collect();
    themes.sort();
    assert!(
        themes[1..].contains(&design.join("themes").join(format!("{theme}.json"))),
        "the first theme is the default"
    );
    let density = after(&read(design.join("system.json")), "density");
    let chosen = format!("\"{}\"", look.remove("density").unwrap());
    assert!(after(&density, "presets").split(']').next().unwrap().contains(&chosen));
    assert!(!after(&density, "shipped").trim_start().starts_with(&chosen));
    let knobs = after(&read(design.join("themes").join(format!("{theme}.json"))), "knobs");
    for knob in ["accentHue", "blackLevel", "contrast", "gridIntensity", "tone"] {
        let chosen: f64 = look.remove(format!("knob.{theme}.{knob}").as_str()).unwrap().parse().unwrap();
        let [min, max, default] = ["min", "max", "value"].map(|key| {
            let number = after(&after(&knobs, knob), key);
            number.split([',', '}']).next().unwrap().trim().parse::<f64>().unwrap()
        });
        assert!(min <= chosen && chosen <= max && chosen != default, "{knob} {chosen}");
    }
    let rest = [("character", "other"), ("contrast", "high"), ("motion", "reduced"), ("rewards", "off")];
    let rest = rest.into_iter().chain([("scale", "1.25"), ("scene", "inspecting")]);
    assert_eq!(look, rest.collect());
}

/// The steps of the reference script on a copy of M10's start state. The check of the damaged log does not pass, its import is
/// refused for the check's own reason and changes nothing; the good log is taken over as one entry, with a checkpoint before
/// it. The preferences and the solver's unsaved text are the same all the way, and after closing and opening.
#[test]
fn the_damaged_log_is_refused_and_the_good_one_taken_over() {
    let (out, _) = made(&["M10"]);
    let (kernel, unit) = (Kernel::load(&repo().join("assets")).unwrap(), out.0.join("unit"));
    copy_dir(&out.0.join("M10"), &unit);
    let session = unit.join("session");
    let text = |text: &str| Value::String(text.to_owned());
    let host = Host::new(&repo().join("assets")).unwrap();
    let start = host.resume(&session, &menu()).unwrap();
    let [draft] = at(&start, "drafts/back").as_array().unwrap() else { panic!("one unsaved document") };
    assert_eq!((at(&start, "drafts/kept"), at(&start, "drafts/unread")), (&Value::Array(vec![]), &Value::Null));
    assert_eq!(at(&host.documents().unwrap(), "documents").as_array().unwrap().len(), 1);
    let own = || {
        let document = host.document(draft.as_str().unwrap()).unwrap();
        let document = ["kind", "file", "dirty", "contents"].map(|key| at(&document, key).clone());
        let preferences = at(&host.status().unwrap(), "inventory/preferences").clone();
        (document, preferences, std::fs::read(session.join("workspace.json")).unwrap())
    };
    let kept = own();
    let ([kind, file, dirty, contents], preferences, _) = &kept;
    assert_eq!((kind.as_str(), file, dirty), (Some("script"), &Value::Null, &Value::Bool(true)));
    assert!(contents.as_str().unwrap().contains("\n# "), "it has a comment");
    assert_ne!(preferences, &Value::Null);
    let program = value(&host, "file.document.compile", &json::object([("document", draft.clone())]));
    assert_eq!(at(&program, "passed"), &Value::Bool(true), "{}", program.canonical());

    let stands = || {
        let status = host.status().unwrap();
        ["revision/digest", "revision/head", "mechanical", "desk", "workspace", "protection"]
            .map(|key| at(&status, key).clone())
    };
    let before = stands();
    let state = |letters: &[i64]| text(&counted(&kernel, letters));
    assert_eq!(before[0], state(&[5]));
    let granted = host.open_folder(&unit.join("files")).unwrap();
    let named = |name: &str| text(&format!("{}/{name}", at(&granted, "folder").as_str().unwrap()));
    let [damaged, good, backup] = ["log-1.c600log", "log-2.c600log", "backup.c600log"].map(named);

    let export = [("history", text("session")), ("format", text("c600log")), ("destination", backup)];
    value(&host, "file.log.export", &json::object(export));
    assert_eq!(turns_of(&kernel, &std::fs::read(unit.join("files/backup.c600log")).unwrap()), [5]);

    let check = |file: &Value| value(&host, "file.log.check", &json::object([("file", file.clone())]));
    for (file, passes) in [(&damaged, false), (&good, true)] {
        let opened = receipt(&host, "file.document.open", &json::object([("file", file.clone())]));
        let document = json::object([("document", at(&opened, "document/document").clone())]);
        let compiled = value(&host, "file.document.compile", &document);
        assert_eq!(at(&compiled, "passed"), &Value::Bool(passes), "{}", compiled.canonical());
    }
    // A file that is opened lies in the solve's box from then on. That is an action, which has a number, and no turn.
    let opened = stands();
    assert_eq!(at(&opened[2], "undo/order"), &Value::Int(at(&before[2], "undo/order").as_i64().unwrap() + 2));
    assert_eq!((at(&opened[2], "undo/target"), &opened[..2]), (at(&before[2], "undo/target"), &before[..2]));
    assert_eq!(opened[3..], before[3..]);
    let before = opened;

    let import = |checked: &Value, confirm: bool| {
        let file = json::object(["file", "sha256"].map(|key| (key, at(checked, key).clone())));
        let import =
            receipt(&host, "file.log.import", &json::object([("checked", file), ("confirm", Value::Bool(confirm))]));
        ["outcome", "code", "message"].map(|key| at(&import, key).as_str().unwrap_or_default().to_owned())
    };

    // The log's seal covers every byte, so the check stops there, before it counts the state whose digit is another.
    let checked = check(&damaged);
    assert_eq!(at(&checked, "passed"), &Value::Bool(false));
    let [problem] = at(&checked, "problems").as_array().unwrap() else { panic!("{}", checked.canonical()) };
    let problem = ["code", "at", "message"].map(|key| at(problem, key).as_str().unwrap());
    let seal = "the record's content differs from its seal";
    assert_eq!(problem, ["PS1:input.digest_mismatch", "payload.seal", seal]);
    let [outcome, code, message] = import(&checked, true);
    assert_eq!((outcome.as_str(), code.as_str()), ("refused", "PS1:input.digest_mismatch"));
    assert_eq!(message, format!("the file's check did not pass: payload.seal: {seal}"));
    assert_eq!((stands(), own()), (before.clone(), kept.clone()));

    let checked = check(&good);
    assert_eq!((at(&checked, "passed"), at(&checked, "problems")), (&Value::Bool(true), &Value::Array(vec![])));
    let [outcome, code, _] = import(&checked, false);
    assert_eq!((outcome.as_str(), code.as_str()), ("refused", "KN5:input.confirmation_required"));
    assert_eq!((stands(), own()), (before.clone(), kept.clone()));
    assert_eq!(import(&checked, true)[..2], ["committed", ""]);
    let after = stands();
    assert_eq!(after[0], state(&[1, 2]));
    assert_eq!(["cursor", "length"].map(|key| at(&after[2], key).as_i64()), [Some(2); 2], "one entry");
    assert_eq!(after[3..], before[3..]);
    let checkpoint = std::fs::read(session.join("saves/session.checkpoint-1.c600log")).unwrap();
    assert_eq!(turns_of(&kernel, &checkpoint), [5]);
    assert_eq!(own(), kept);

    host.close().unwrap();
    host.resume(&session, &menu()).unwrap();
    assert_eq!((stands(), own()), (after.clone(), kept.clone()));
    for (row, way, letters) in [("session.undo", "undo", &[5][..]), ("session.redo", "redo", &[1, 2])] {
        host.invoke(row, &json::object([("hint", at(&stands()[2], way).clone())])).unwrap();
        assert_eq!(stands()[0], state(letters), "{row}");
    }
    assert_eq!(own(), kept);
    host.close().unwrap();
}

/// CPython MT19937 integer seeding, twist across N=624, `_randbelow`, and the `restore.py` / `heights_k.py` draw.
#[test]
fn mt19937_matches_cpython_reference_values() {
    let cases: &[(u64, [u32; 6], [(usize, usize); 5])] = &[
        (
            0,
            [3626764237, 1654615998, 3255389356, 3823568514, 1806341205, 173879092],
            [(394, 26), (41, 32), (497, 19), (488, 13), (516, 8)],
        ),
        (
            1,
            [577090037, 2444712010, 3639700191, 3445702192, 3280387012, 271041745],
            [(137, 4), (261, 28), (483, 13), (96, 24), (443, 0)],
        ),
        (
            7301,
            [1446470019, 2635040086, 1000099881, 2130190426, 1073518944, 4242862512],
            [(344, 31), (255, 16), (189, 11), (297, 14), (384, 26)],
        ),
        (
            7303,
            [1245617136, 1851456243, 826832117, 1401092852, 266711703, 1068283183],
            [(296, 20), (63, 2), (562, 45), (493, 32), (150, 47)],
        ),
        (
            7401,
            [1291998546, 3979449147, 1256548242, 4166475210, 3651211687, 3912270026],
            [(308, 20), (152, 33), (523, 23), (213, 22), (380, 44)],
        ),
        (
            7501,
            [870780042, 1353809552, 3199714372, 98059168, 251857882, 1716530366],
            [(207, 1), (60, 42), (432, 17), (256, 17), (487, 4)],
        ),
        (
            (1u64 << 32) + 7,
            [968553300, 3287823873, 1540179448, 1473205320, 3432680139, 267413182],
            [(230, 21), (63, 41), (50, 22), (593, 42), (81, 18)],
        ),
    ];
    let items: Vec<usize> = (0..48).collect();
    for &(seed, want_u32, want_draws) in cases {
        let mut r = Mt19937::seed_u64(seed);
        let got_u32: [u32; 6] = std::array::from_fn(|_| r.next_u32());
        assert_eq!(got_u32, want_u32, "u32 stream for seed {seed}");

        let mut r2 = Mt19937::seed_u64(seed);
        let got_draws: [(usize, usize); 5] = std::array::from_fn(|_| r2.draw_scramble(&items));
        assert_eq!(got_draws, want_draws, "scramble draws for seed {seed}");
    }
    let mut r = Mt19937::seed_u64(7301);
    for _ in 0..700 {
        r.next_u32();
    }
    let after_twist: [u32; 4] = std::array::from_fn(|_| r.next_u32());
    assert_eq!(after_twist, [201005713, 1580439613, 3038888869, 1701792102]);
}

/// First `count` admissible twists of `seed` using `c600_jumble` directly.
fn scramble_prefix(
    exact: &c600_jumble::Context,
    pinned: &Arc<Menu>,
    seed: u64,
    count: usize,
) -> (State, Vec<[usize; 2]>) {
    let stab: Vec<&Mat4> = exact.kplus.stab0.iter().map(|&s| exact.kplus.matrix(s, &exact.model)).collect();
    let j_items: Vec<usize> =
        pinned.items.iter().enumerate().filter(|(_, (_, m))| !stab.contains(&m)).map(|(i, _)| i).collect();
    assert_eq!(j_items.len(), 48);
    let mut rng = Mt19937::seed_u64(seed);
    let mut state = State::new(Some(pinned.clone()));
    let mut letters = Vec::with_capacity(count);
    while letters.len() < count {
        let (cap, item) = rng.draw_scramble(&j_items);
        let twists = pinned.for_cap(exact, cap).unwrap();
        let outcome = state.apply(exact, &twists[item], None, &[]).unwrap();
        if outcome.status == Admissibility::Admissible {
            letters.push([cap, item]);
        }
    }
    (state, letters)
}

/// The first 40 twists of seed 7301 agree between the jumbling engine alone and the command layer (`Turns::twist_letter`),
/// and `LeftHeights` agrees with `c600_jumble::observe::Tables::tree_facts` on every pose.
#[test]
fn first_40_twists_of_7301_agree_between_engine_and_command_layer() {
    let assets = repo().join("assets");
    let exact = load_exact(&assets).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let pinned = Arc::new(Menu::from_record(&exact, at(&file, "menu")).unwrap());

    let (engine_state, letters) = scramble_prefix(&exact, &pinned, 7301, 40);
    let engine_digest = engine_state.digest(&exact);
    let engine_off = engine_state.off_lattice_count();
    let mut lh = LeftHeights::new().unwrap();
    let engine_heights = lh.histogram(&engine_state).unwrap();

    // Cross-check fast left heights against `c600_jumble::observe::Tables::tree_facts`.
    let obs = observe::tables(&exact).unwrap();
    for pose in engine_state.poses() {
        if let Pose::M(m) = pose {
            let (dl, dr, _, _) = obs.tree_facts(m).unwrap();
            assert_eq!(dr, 0);
            assert_eq!(lh.left_height(m).unwrap(), dl);
        }
    }

    // Verify prefix matches `ej_words.json`'s EJ4 word if present.
    let ej_words = repo().join("renderer/shell/k2_reference/ej_words.json");
    if ej_words.is_file() {
        let doc = json::parse(&std::fs::read(&ej_words).unwrap()).unwrap();
        let ej4 =
            at(&doc, "states").as_array().unwrap().iter().find(|row| at(row, "name").as_str() == Some("EJ4")).unwrap();
        let prefix: Vec<[usize; 2]> = at(ej4, "word")
            .as_array()
            .unwrap()
            .iter()
            .take(40)
            .map(|pair| {
                let p = pair.as_array().unwrap();
                [p[0].as_i64().unwrap() as usize, p[1].as_i64().unwrap() as usize]
            })
            .collect();
        assert_eq!(prefix, letters);
    }

    // Replay the exact same 40 twists through the command layer (`jumble.twist.menu`).
    let folder = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-ej-40-{}", std::process::id())));
    let kernel = Arc::new(Kernel::load(&assets).unwrap());
    let exact_open = exact.clone();
    let mut turns =
        Turns::open_with(kernel, move || Ok(exact_open), &folder.0.join("session"), &menu(), Puzzle::JumbleOn).unwrap();
    for &[cap, item] in &letters {
        turns.twist_letter(cap as u32, item as u64).unwrap();
    }
    let Head::Jumbled(_, cmd_state) = turns.head().unwrap() else { panic!("expected JumbleOn") };
    assert_eq!(cmd_state.digest(&exact), engine_digest);
    assert_eq!(cmd_state.off_lattice_count(), engine_off);
    assert_eq!(lh.histogram(&cmd_state).unwrap(), engine_heights);
}

/// Test-only synthetic 10-turn JumbleOn session (unreachable from the production CLI).
fn make_synthetic_ej_session(
    assets: &Path,
    folder: &Path,
    letters: &[[usize; 2]],
) -> (String, usize, BTreeMap<i64, usize>) {
    let exact = load_exact(assets).unwrap();
    let kernel = Arc::new(Kernel::load(assets).unwrap());
    let exact_open = exact.clone();
    let mut turns = Turns::open_with(kernel, move || Ok(exact_open), folder, &menu(), Puzzle::JumbleOn).unwrap();
    for &[cap, item] in letters {
        turns.twist_letter(cap as u32, item as u64).unwrap();
    }
    let Head::Jumbled(_, state) = turns.head().unwrap() else { panic!("expected JumbleOn") };
    let digest = state.digest(&exact);
    let off = state.off_lattice_count();
    let mut lh = LeftHeights::new().unwrap();
    let hist = lh.histogram(&state).unwrap();
    (digest, off, hist)
}

/// Snapshot of every file and its exact bytes under `dir` (sorted by relative path).
fn snapshot_dir(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, cur: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(cur).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(path.strip_prefix(root).unwrap().to_path_buf(), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn load_real_ej_words() -> Value {
    json::parse(&std::fs::read(repo().join("renderer/shell/k2_reference/ej_words.json")).unwrap()).unwrap()
}

fn hidden_secrets(doc: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for row in at(doc, "states").as_array().unwrap() {
        if at(row, "hidden") == &Value::Bool(true) {
            out.push(at(row, "name").as_str().unwrap().to_owned());
            out.push(at(row, "how/seed").as_i64().unwrap().to_string());
            out.push(at(row, "state_digest").as_str().unwrap().to_owned());
        }
    }
    out
}

fn assert_no_hidden_leak(text: &str, secrets: &[String]) {
    for secret in secrets {
        assert!(!text.contains(secret), "hidden value {secret:?} leaked into: {text}");
    }
}

/// EJ-01: an equal-product substitution (two turns about the same cap with the same matrix product)
/// preserves the final state but must fail before any session or output folder is written.
#[test]
fn equal_product_substitution_fails_before_writing_anything() {
    let assets = repo().join("assets");
    let exact = load_exact(&assets).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let pinned = Menu::from_record(&exact, at(&file, "menu")).unwrap();
    // Exact check in Q(sqrt(5)): M[23] * M[12] == M[27] * M[58], both on cap 524 at EJ4 word[71..=72].
    assert_eq!(matmul(&pinned.items[23].1, &pinned.items[12].1), matmul(&pinned.items[27].1, &pinned.items[58].1));

    let real = load_real_ej_words();
    let secrets = hidden_secrets(&real);
    let mut tampered = real.clone();
    let Value::Object(ref mut doc_map) = tampered else { panic!() };
    let Value::Array(ref mut states) = doc_map.get_mut("states").unwrap() else { panic!() };
    let Value::Object(ref mut ej4) = states[0] else { panic!() };
    let Value::Array(ref mut w) = ej4.get_mut("word").unwrap() else { panic!() };
    assert_eq!(w[71], Value::Array(vec![Value::Int(524), Value::Int(58)]));
    assert_eq!(w[72], Value::Array(vec![Value::Int(524), Value::Int(27)]));
    w[71] = Value::Array(vec![Value::Int(524), Value::Int(12)]);
    w[72] = Value::Array(vec![Value::Int(524), Value::Int(23)]);

    let work = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-ej01-{}", std::process::id())));
    std::fs::create_dir_all(&work.0).unwrap();
    let bad_words = work.0.join("equal_product.json");
    std::fs::write(&bad_words, tampered.canonical() + "\n").unwrap();

    let out = work.0.join("out");
    let run = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--words", bad_words.to_str().unwrap(), "--out", out.to_str().unwrap(), "--task", "EJ4"])
        .output()
        .unwrap();
    assert!(!run.status.success(), "equal-product substitution must fail");
    assert!(run.stdout.is_empty(), "must emit no stdout JSON on failure");
    assert!(!out.exists(), "must fail before writing anything to --out");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("word digest"), "unexpected stderr: {stderr}");
    assert_no_hidden_leak(&stderr, &secrets);

    let replay = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["replay", "--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--words", bad_words.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!replay.status.success(), "replay must reject equal-product substitution");
    assert!(replay.stdout.is_empty());
    assert_no_hidden_leak(&String::from_utf8_lossy(&replay.stderr), &secrets);
}

/// EJ-02 & EJ-05: the strict loader rejects changed height, hidden mark, seed, duplicate name, short word,
/// out-of-range cap (both >= 600 and > u32::MAX), and tampered seed-selection record before writing anything,
/// without leaking hidden identifiers in error messages.
#[test]
fn strict_ej_loader_rejects_malformed_or_relabelled_entries() {
    let assets = repo().join("assets");
    let real = load_real_ej_words();
    let secrets = hidden_secrets(&real);
    let work = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-ej02-{}", std::process::id())));
    std::fs::create_dir_all(&work.0).unwrap();

    let mutate_ej4 = |f: &dyn Fn(&mut Value)| -> Value {
        let mut doc = real.clone();
        f(&mut doc);
        doc
    };

    let cases: Vec<(&str, &str, Value)> = vec![
        (
            "changed_height",
            "height",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                e.insert("height".into(), Value::Int(6));
            }),
        ),
        (
            "changed_hidden",
            "hidden",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                e.insert("hidden".into(), Value::Bool(true));
            }),
        ),
        (
            "changed_seed_to_hidden",
            "seed",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                let Value::Object(h) = e.get_mut("how").unwrap() else { panic!() };
                h.insert("seed".into(), Value::Int(7401));
            }),
        ),
        (
            "duplicate_name",
            "duplicate",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let dup = s[0].clone();
                s.push(dup);
            }),
        ),
        (
            "short_word",
            "word length",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                let Value::Array(w) = e.get_mut("word").unwrap() else { panic!() };
                w.truncate(10);
            }),
        ),
        (
            "cap_600",
            "cap out of range",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                let Value::Array(w) = e.get_mut("word").unwrap() else { panic!() };
                w[0] = Value::Array(vec![Value::Int(600), Value::Int(12)]);
            }),
        ),
        (
            "cap_u32_overflow",
            "cap out of range",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(s) = m.get_mut("states").unwrap() else { panic!() };
                let Value::Object(e) = &mut s[0] else { panic!() };
                let Value::Array(w) = e.get_mut("word").unwrap() else { panic!() };
                w[0] = Value::Array(vec![Value::Int(1i64 << 32), Value::Int(12)]);
            }),
        ),
        (
            "bad_seeds_tried",
            "seeds_tried",
            mutate_ej4(&|doc| {
                let Value::Object(m) = doc else { panic!() };
                let Value::Array(st) = m.get_mut("seeds_tried").unwrap() else { panic!() };
                st.truncate(3);
            }),
        ),
    ];

    for (label, want_err, doc) in cases {
        let path = work.0.join(format!("{label}.json"));
        let out = work.0.join(format!("out-{label}"));
        std::fs::write(&path, doc.canonical() + "\n").unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
            .args(["--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
            .args(["--words", path.to_str().unwrap(), "--out", out.to_str().unwrap(), "--task", "EJ4"])
            .output()
            .unwrap();
        assert!(!run.status.success(), "{label} must fail");
        assert!(run.stdout.is_empty(), "{label} emitted stdout");
        assert!(!out.exists(), "{label} wrote output before failing");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(want_err), "{label}: expected {want_err:?} in {stderr:?}");
        assert_no_hidden_leak(&stderr, &secrets);
    }
}

/// EJ-03: `heights` reads an intact synthetic session without modifying it, and rejects a damaged frame,
/// a wrong final `post` digest, and a torn journal tail with nonzero exit, no stdout JSON, and untouched source bytes.
#[test]
fn heights_accepts_intact_and_rejects_damaged_or_wrong_digest_sessions() {
    let assets = repo().join("assets");
    let exact = load_exact(&assets).unwrap();
    let file = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let pinned = Arc::new(Menu::from_record(&exact, at(&file, "menu")).unwrap());
    let (_, letters) = scramble_prefix(&exact, &pinned, 7301, 10);

    let work = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-ej03-{}", std::process::id())));
    let session_dir = work.0.join("intact");
    let (digest, off, hist) = make_synthetic_ej_session(&assets, &session_dir, &letters);

    // 1. Intact session succeeds and source stays byte-identical.
    let before = snapshot_dir(&session_dir);
    let ok = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["heights", "--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--session", session_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    let lines: Vec<&[u8]> = ok.stdout.split(|&b| b == b'\n').filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 1);
    let parsed = json::parse(lines[0]).unwrap();
    assert_eq!(at(&parsed, "state_digest").as_str(), Some(digest.as_str()));
    assert_eq!(at(&parsed, "off").as_i64(), Some(off as i64));
    assert_eq!(parse_heights(at(&parsed, "heights")).unwrap(), hist);
    assert_eq!(snapshot_dir(&session_dir), before, "heights must not touch source folder");

    let orig_journal = std::fs::read(session_dir.join("journal")).unwrap();

    // 2. Damaged interior frame (same corruption as lifecycle.rs test).
    let damaged_dir = work.0.join("damaged");
    copy_dir(&session_dir, &damaged_dir);
    let mut damaged = orig_journal.clone();
    let interior = damaged.len() - 40;
    damaged[interior] ^= 1;
    std::fs::write(damaged_dir.join("journal"), &damaged).unwrap();
    let damaged_before = snapshot_dir(&damaged_dir);
    let bad_frame = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["heights", "--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--session", damaged_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_frame.status.success(), "damaged frame must fail heights");
    assert!(bad_frame.stdout.is_empty(), "damaged frame must emit no success JSON");
    assert_eq!(snapshot_dir(&damaged_dir), damaged_before, "damaged source must remain unchanged");

    // 3. Wrong `post` digest on final transaction (same mutation as lifecycle.rs test).
    let wrong_post_dir = work.0.join("wrong_post");
    copy_dir(&session_dir, &wrong_post_dir);
    let mut payloads = scan(&orig_journal).payloads;
    let last = payloads.len() - 1;
    let Value::Object(mut record) = json::parse(&payloads[last]).unwrap() else { panic!() };
    let Value::Object(tx) = record.get_mut("transaction").unwrap() else { panic!() };
    tx.insert("post".into(), Value::String("0".repeat(64)));
    payloads[last] = Value::Object(record).canonical().into_bytes();
    let rewritten: Vec<u8> = payloads.iter().flat_map(|p| frame(p)).collect();
    std::fs::write(wrong_post_dir.join("journal"), &rewritten).unwrap();
    let wrong_before = snapshot_dir(&wrong_post_dir);
    let bad_post = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["heights", "--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--session", wrong_post_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_post.status.success(), "wrong final post digest must fail heights");
    assert!(bad_post.stdout.is_empty(), "wrong final post digest must emit no success JSON");
    assert_eq!(snapshot_dir(&wrong_post_dir), wrong_before, "wrong-post source must remain unchanged");

    // 4. Torn journal tail must also be rejected (not silently truncated).
    let torn_dir = work.0.join("torn");
    copy_dir(&session_dir, &torn_dir);
    std::fs::write(torn_dir.join("journal"), &orig_journal[..orig_journal.len() - 10]).unwrap();
    let torn_before = snapshot_dir(&torn_dir);
    let bad_torn = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"))
        .args(["heights", "--assets", assets.to_str().unwrap(), "--menu", menu().to_str().unwrap()])
        .args(["--session", torn_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_torn.status.success(), "torn journal tail must fail heights");
    assert!(bad_torn.stdout.is_empty(), "torn journal tail must emit no success JSON");
    assert_eq!(snapshot_dir(&torn_dir), torn_before, "torn source must remain unchanged");
}

/// EJ-06: TempDir atomically creates its folder before arming Drop, skips colliding names,
/// preserves pre-existing contents, and removes only the folder it created.
#[test]
fn temp_dir_reserves_atomically_and_preserves_existing_contents() {
    let root = Temp(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-ej06-{}", std::process::id())));
    std::fs::create_dir_all(&root.0).unwrap();
    let pid = std::process::id();
    let prefix = "c600-k2-ej06";

    let existing_dir = root.0.join(format!("{prefix}-{pid}-0"));
    std::fs::create_dir(&existing_dir).unwrap();
    let sentinel = existing_dir.join("keep.txt");
    std::fs::write(&sentinel, b"must survive").unwrap();

    let existing_file = root.0.join(format!("{prefix}-{pid}-1"));
    std::fs::write(&existing_file, b"file collision").unwrap();

    let reserved_path;
    {
        let guard = TempDir::in_dir(&root.0, prefix).unwrap();
        reserved_path = guard.path().to_path_buf();
        assert_eq!(reserved_path, root.0.join(format!("{prefix}-{pid}-2")));
        assert!(reserved_path.is_dir());
        std::fs::write(reserved_path.join("scratch.txt"), b"owned").unwrap();
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"must survive");
        assert_eq!(std::fs::read(&existing_file).unwrap(), b"file collision");
    }
    assert!(!reserved_path.exists(), "Drop must remove the directory reserved by TempDir");
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"must survive", "pre-existing directory must survive");
    assert_eq!(std::fs::read(&existing_file).unwrap(), b"file collision", "pre-existing file must survive");

    assert!(TempDir::in_dir(&root.0.join("no-such-parent"), prefix).is_err());
}

/// ES: the full standard puzzle, mixed by `session.scramble` (1,000 turns, fixed seed), committed as the program
/// does it, draft cleared, no lock, no macro, first shipped layout, reproducible byte for byte.
#[test]
fn es_start_state_is_a_1000_turn_scramble_with_no_lock_no_macro_and_first_layout() {
    let (one, lines) = made(&["ES"]);
    let (two, again) = made(&["ES"]);
    assert_eq!(lines, again);
    assert_eq!(snapshot_dir(&one.0), snapshot_dir(&two.0));
    let line = &lines[0];
    assert_eq!(at(line, "puzzle").as_str(), Some("jumble-off"));
    for empty in ["locks", "library", "documents"] {
        assert_eq!(at(line, empty), &Value::Array(vec![]), "{empty}");
    }
    let prepared = at(line, "prepared").as_array().unwrap();
    let rows: Vec<_> = prepared.iter().map(|s| at(s, "row").as_str().unwrap()).collect();
    assert_eq!(rows, ["session.scramble", "operation.execute", "operation.phase.edit"]);
    let kernel = Kernel::load(&repo().join("assets")).unwrap();
    assert_ne!(at(line, "state_digest").as_str(), Some(kernel.solved().digest()));

    let host = Host::new(&repo().join("assets")).unwrap();
    let status = host.resume(&one.0.join("ES/session"), &menu()).unwrap();
    assert_eq!(at(&status, "revision/digest"), at(line, "state_digest"));
    assert_eq!(at(&status, "protection"), &Value::Array(vec![]));
    assert_eq!(
        ["cursor", "length"].map(|k| at(&status, &format!("workspace/{k}")).as_i64()),
        [Some(0), Some(0)],
        "empty layout history uses the first shipped layout"
    );
    // The commit, and the scramble that was drawn into the draft with the edit that cleared it.
    for (history, length) in [("mechanical", 1), ("desk", 2)] {
        let entries = ["cursor", "length"].map(|k| at(&status, &format!("{history}/{k}")).as_i64());
        assert_eq!(entries, [Some(length), Some(length)], "{history}");
    }
    let completion = host
        .reading_with(&json::object([
            ("after", Value::Null),
            ("at", Value::Null),
            ("limit", Value::Int(0)),
            ("read", Value::String("solve.completion".into())),
        ]))
        .unwrap();
    assert_eq!(at(&completion, "solve/start").as_str(), Some("mixed"));
    assert_eq!(at(&completion, "facts/complete"), &Value::Bool(false));
    assert!(at(&completion, "facts/left").as_i64().unwrap() > 100_000);
    let page = host
        .reading_with(&json::object([
            ("at", Value::Null),
            ("before", Value::Null),
            ("history", Value::String("moves".into())),
            ("limit", Value::Int(10)),
            ("read", Value::String("history.page".into())),
        ]))
        .unwrap();
    let entries = at(&page, "entries").as_array().unwrap();
    let exec = entries.iter().find(|e| at(e, "row").as_str() == Some("operation.execute")).unwrap();
    assert_eq!(at(exec, "origin/kind").as_str(), Some("scramble"));
    assert_eq!(at(exec, "origin/generator").as_str(), Some("c600-scramble-1"));
    assert_eq!(at(exec, "origin/length").as_i64(), Some(1_000));
    host.close().unwrap();
}
