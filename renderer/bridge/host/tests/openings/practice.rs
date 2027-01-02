//! A practice copy of the solve as it is now, `session.practice` without a fixture: what must never happen.
//!
//! 1. The solve's folder changes by a byte, however the making of the copy ends.
//! 2. The copy differs from the solve in its state, its locks or its policy, or a solve with locks makes none.
//! 3. The copy earns something (`tests/scramble.rs`, which has a mixed solve).
//! 4. A half-made folder looks like a solve, or stays after a stop without being named.
//! 5. The way is shortened or computed anew, a long solve is refused without a reason, or the frame waits for its copy.
//! 6. A copy is made of a measured run or of another copy; while a commit is in flight, see the layer's
//!    `tests/lifecycle.rs`.
//! 7. What the solver named (the working orbit, the Target with its wanted piece, the buffers) or a phase of the draft is
//!    missing in the copy or is another one, a Target that the puzzle has turned away from is a fresh one there, or an undo
//!    in the copy takes one of them. Whose the words of the draft are: the layer's `tests/setups.rs`.
//! 8. A turn that a closed layer of the solve refuses passes in the copy, a layer holds something else there, or what is
//!    opened in the copy is open in the solve.
//!
//! And practice ends where it began: nothing takes a copy back past the state that it was made with.

use super::*;
use c600_command::{CommandLayer, HeadlessFrames, Secret, Shell, Status, Table, TransactionKind};
use c600_session::JournalStore;
use c600_shell_host::readings::m6h_solve_read;
use std::time::{Duration, Instant};

/// What an undo at the start of a copy is answered.
const START: &str = "the practice starts here";

pub(super) fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

pub(super) fn word(moves: &[i64]) -> Value {
    let moves = Value::Array(moves.iter().copied().map(Value::Int).collect());
    json::object([("kind", text("word")), ("moves", moves)])
}

/// The request for a copy of the open solve in `folder`; with `beside` nobody goes there.
pub(super) fn copy(folder: &Path, beside: bool) -> Value {
    let mut args = vec![("session", path(folder)), ("confirm", Value::Bool(true))];
    args.extend(beside.then_some(("open", Value::Bool(false))));
    request("session.practice", Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()))
}

/// The return from the copy whose report is `copied`.
pub(super) fn back(copied: &Value) -> Value {
    let Value::Object(mut args) = at(copied, "practice").clone() else { panic!("no return in {copied:?}") };
    args.insert("confirm".into(), Value::Bool(true));
    request("session.practice", Value::Object(args))
}

fn protect(run: &Run, policy: &str, orbits: &[i64]) {
    if policy != "net" {
        let args = json::object([("policy", text(policy)), ("confirm", Value::Bool(true))]);
        run.invoke("protection.policy.set", args);
    }
    if !orbits.is_empty() {
        let orbits = Value::Array(orbits.iter().copied().map(Value::Int).collect());
        run.invoke("protection.orbit.set", json::object([("orbits", orbits)]));
    }
}

/// Turns by two keys in turn. Twice by one of them is no turn at all.
fn presses(run: &Run, count: usize) {
    for key in ["KeyK", "KeyJ"].into_iter().cycle().take(count) {
        run.ok(unsafe { m6h_key_down(run.0, key.as_ptr(), key.len(), 0, ptr::null_mut()) });
        run.ok(unsafe { m6h_key_up(run.0, key.as_ptr(), key.len()) });
    }
}

/// The locks and the policy.
fn protection(run: &Run) -> (Value, Value) {
    let asked = br#"{"read":"solve.roles"}"#;
    run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
    let value = at(&run.answer(), "value").clone();
    (at(&value, "locked").clone(), at(&value, "policy").clone())
}

/// A reading of the open solve.
fn reading(run: &Run, name: &str) -> Value {
    let asked = json::object([("read", text(name))]).canonical();
    run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
    at(&run.answer(), "value").clone()
}

/// All that the solver named, with what stands there, and the three phases of the draft: the letters of each, and the ways
/// and the scramble that its parts name.
fn named(run: &Run) -> (Value, Vec<(Value, Vec<Value>)>) {
    let Value::Object(mut roles) = reading(run, "solve.roles") else { panic!("the roles are an object") };
    roles.remove("revision");
    let phase = |phase: &Value| {
        assert_eq!(at(phase, "refusal"), &Value::Null, "{}", phase.canonical());
        let marked = |part: &&Value| part.get("way").is_some() || part.get("scramble").is_some();
        (at(phase, "letters").clone(), at(phase, "parts").as_array().unwrap().iter().filter(marked).cloned().collect())
    };
    let phases = reading(run, "draft.phases");
    (Value::Object(roles), at(&phases, "phases").as_array().unwrap().iter().map(phase).collect())
}

fn edit(run: &Run, phase: &str, letters: &[i64]) {
    let steps = if letters.is_empty() { vec![] } else { vec![word(letters)] };
    let word = json::object([("recipe", Value::Array(steps))]);
    run.invoke("operation.phase.edit", json::object([("phase", text(phase)), ("word", word)]));
}

/// Names the orbit 33, its buffers and a Target, with another piece as the wanted one, and puts a saved macro in Core, a way
/// of the table to `place` around it, and a turn of the solver's own before the way.
fn names_and_drafts(run: &Run, place: &str) {
    let kernel = c600_kernel::Kernel::load(&repo().join("assets")).unwrap();
    let (buffers, target) = (kernel.orbit_buffers(33).unwrap(), 431);
    run.invoke("orbit.switch", json::object([("orbit", number(33))]));
    for (role, position) in ["A", "B"].into_iter().zip(buffers) {
        run.invoke("buffer.assign", json::object([("role", text(role)), ("position", number(position as u64))]));
    }
    run.invoke("target.current.set", json::object([("piece", number(364)), ("destination", number(target))]));
    let saved = json::object([("recipe", Value::Array(vec![word(&[3, -4, 5])]))]);
    let save = [("name", text("mine")), ("word", saved), ("confirm", Value::Bool(true))];
    run.invoke("macro.save", json::object(save));
    let pin = json::object([("record", text("macro/mine")), ("version", number(1))]);
    run.invoke("macro.add", json::object([("macro", pin), ("phase", text("Core"))]));
    let wanted = at(&reading(run, "solve.roles"), "target/wanted_at").as_i64().unwrap();
    let position = if place == "wanted" { wanted } else { target as i64 };
    let node = kernel.setup_nodes(33, position).unwrap()[0] as i64;
    let row =
        [("for", text(place)), ("orbit", number(33)), ("position", Value::Int(position)), ("node", Value::Int(node))];
    run.invoke("setup.row.use", json::object([("row", json::object(row))]));
    let Value::Array(way) = &named(run).1[0].0 else { panic!("the way undone stands in Prepare") };
    let way: Vec<i64> = way.iter().map(|letter| letter.as_i64().unwrap()).collect();
    edit(run, "Prepare", &[&[9][..], &way].concat());
}

/// Why the row is refused: the call itself is, or its receipt says so.
fn refused(run: &Run, row: &str, args: Value) -> String {
    let args = args.canonical();
    let code = unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut 0) };
    if code == M6H_OK {
        let status = at(&run.answer(), "status").clone();
        assert_eq!(at(&status, "name"), &text("refused"), "{row} {args} is not refused");
        return at(&status, "error").canonical();
    }
    assert_eq!(code, M6H_E_SESSION, "{row} {args} is not refused");
    run.error()
}

/// The rows of the solve in `folder`, and the turns that lead to its head, letter for letter.
pub(super) fn written(folder: &Path) -> (Vec<String>, Vec<i64>) {
    let history = SessionDisk::read_only(folder).unwrap().inspect().unwrap();
    assert!(history.damaged.is_none());
    let mut commits: Vec<Vec<i64>> = Vec::new();
    for t in &history.transactions {
        match t.kind {
            TransactionKind::Commit => {
                let steps = t.recipe.as_array().unwrap().iter();
                let moves = steps.flat_map(|step| at(step, "moves").as_array().unwrap().to_vec());
                commits.push(moves.map(|m| m.as_i64().unwrap()).collect());
            }
            TransactionKind::Undo if t.pre != t.post => drop(commits.pop().unwrap()),
            _ => {}
        }
    }
    (history.transactions.iter().map(|t| t.row.clone()).collect(), commits.concat())
}

/// Commits `words` in the closed solve in `folder`, each as one step.
fn commit(folder: &Path, words: impl IntoIterator<Item = Vec<i64>>) {
    let kernel = Arc::new(c600_kernel::Kernel::load(&repo().join("assets")).unwrap());
    let (store, secret) =
        (JournalStore::open(Box::new(SessionDisk::existing(folder).unwrap())).unwrap(), Secret::launch());
    let mut layer = CommandLayer::open(kernel, Table::h08(), secret.clone(), store).unwrap();
    let (mut shell, mut frames) = (Shell::new(secret, "built"), HeadlessFrames::new());
    for moves in words {
        let recipe = Value::Array(moves.chunks(100_000).map(word).collect());
        let receipt = shell.invoke(&mut layer, "operation.preview", c600_command::draft_args(&recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("{receipt:?}") };
        layer.run_jobs();
        frames.present(&mut shell, &mut layer, id).unwrap();
        let receipt = shell.invoke(&mut layer, "operation.execute", json::object([("preview", number(id))])).unwrap();
        assert!(matches!(receipt.status, Status::Committed(_)), "{receipt:?}");
    }
}

/// `count` turns of a fixed order, no turn beside its inverse.
fn turns(count: usize) -> Vec<i64> {
    (0..count as i64).map(|n| 1 + (n * 7) % 600).collect()
}

/// Never 1, 2 and 5: the copy is the solve as it stands, with its locks and its policy and by its own turns, and nothing
/// of the solve changes, by the direct call and over the worker, with and without going there.
#[test]
fn a_copy_has_the_state_the_locks_and_the_policy_of_its_solve_and_leaves_it_alone() {
    let tmp = Temp::new("present");
    let run = Run::new();
    let cases: [(&str, usize, &str, &[i64]); 4] = [
        ("home", 0, "net", &[]),
        ("turned", 4, "net", &[]),
        ("locked", 3, "net", &[3, 30]),
        ("strict", 3, "strict", &[5]),
    ];
    for (name, keys, policy, orbits) in cases {
        let solve = tmp.0.join(name);
        run.create(&solve);
        presses(&run, keys);
        if keys > 0 {
            run.invoke("session.undo", step(&run.status(), "undo"));
        }
        protect(&run, policy, orbits);
        let (before, mut bytes, kept) = (run.status(), contents(&solve), protection(&run));
        assert_eq!(at(&before, "copy"), &Value::Bool(false));
        assert_eq!(kept.1, text(policy));
        for (way, beside, worker) in [("a", false, false), ("b", false, true), ("c", true, false), ("d", true, true)] {
            let what = format!("{name}, beside {beside}, over the worker {worker}");
            let practice = tmp.0.join(format!("{name}-{way}"));
            let _worker = worker.then(Beside::on);
            let answer = run.request(copy(&practice, beside));
            assert!(contents(&solve) == bytes, "{what}: the solve's folder changed");
            if beside {
                same(&before, &answer);
                assert_eq!(at(&answer, "copy"), &Value::Bool(false), "{what}");
                assert_eq!(at(&answer, "made/folder"), &path(&practice), "{what}");
                assert_eq!(at(&answer, "made/fixture"), at(&before, "revision/digest"), "{what}");
                assert_eq!(protection(&run), kept);
            } else {
                assert!(answer.get("made").is_none(), "{what}");
                assert_eq!(at(&answer, "folder"), &path(&practice), "{what}");
                assert_eq!(at(&answer, "revision/digest"), at(&before, "revision/digest"), "{what}");
                assert_eq!(at(&answer, "copy"), &Value::Bool(true), "{what}");
                assert_eq!(at(&answer, "practice/session"), &path(&solve), "{what}");
                assert_eq!(protection(&run), kept, "{what}");
                assert_eq!(notes(&practice), [""; 0], "{what}: what made the copy is no action of the solver's");
                same(&before, &run.request(back(&answer)));
                // The return opened the solve again, which its journal says.
                bytes = contents(&solve);
            }
            let (rows, way) = written(&practice);
            assert_eq!(way, written(&solve).1, "{what}");
            let mut made = vec!["session.practice"];
            made.extend((keys > 1).then_some("operation.execute"));
            made.extend((policy != "net").then_some("protection.policy.set"));
            made.extend((!orbits.is_empty()).then_some("protection.orbit.set"));
            assert_eq!(rows, made, "{what}");
        }
        run.close();
        // Beside the open solve the folder was complete: it opens by itself, and says what it is.
        let alone = run.resume(&tmp.0.join(format!("{name}-c")));
        assert_eq!((at(&alone, "copy"), at(&alone, "practice")), (&Value::Bool(true), &Value::Null), "{name}");
        assert_eq!(at(&alone, "revision/digest"), at(&before, "revision/digest"), "{name}");
        assert_eq!(protection(&run), kept, "{name}");
        run.close();
    }
}

/// Every layer of locks with its name, its switch and the slots that it holds, or would hold if it were closed.
fn layers(run: &Run) -> Vec<(Value, Value, Value)> {
    let read = |asked: Value| {
        let asked = asked.canonical();
        run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
        at(&run.answer(), "value").clone()
    };
    let all = read(json::object([("read", text("solve.locks"))]));
    let held = |layer: &Value| {
        let asked =
            [("read", text("solve.locks")), ("layer", at(layer, "layer").clone()), ("slots", Value::Bool(true))];
        let slots = at(&read(json::object(asked)), "slots").clone();
        (at(layer, "name").clone(), at(layer, "on").clone(), slots)
    };
    let layers = at(&all, "layers").as_array().unwrap().iter();
    layers.filter(|layer| at(layer, "orbit") == &Value::Null).map(held).collect()
}

/// Never 8: the copy holds what each layer of the solve holds, closed or open as there, whatever
/// the layer names, and it opens and closes its own. A layer that holds a set or a block of the solve's holds the same
/// places and pieces in the copy, also where the block was listed before the last turns.
#[test]
fn a_copy_has_the_layers_of_its_solve_and_opens_and_closes_its_own() {
    let tmp = Temp::new("layers");
    let run = Run::new();
    let solve = tmp.0.join("solve");
    run.create(&solve);
    let list = |members: &[u64]| Value::Array(members.iter().map(|&n| number(n)).collect());
    let save = |name: &str, [places, pieces, orbits]: [&[u64]; 3], groups: &[&str], on: bool| {
        let groups = Value::Array(groups.iter().map(|group| text(group)).collect());
        let holds = [("places", list(places)), ("pieces", list(pieces)), ("groups", groups), ("orbits", list(orbits))];
        let args = [("name", text(name)), ("holds", json::object(holds)), ("on", Value::Bool(on))];
        run.invoke("protection.layer.save", json::object(args));
    };
    // Two places that the key's turn takes pieces through: listed before it, their pieces stand elsewhere afterwards.
    let exact = c600_kernel::Kernel::load(&repo().join("assets")).unwrap();
    presses(&run, 1);
    let moved: Vec<u64> = {
        let way: Vec<i64> = written(&solve).1;
        let effect = exact.effect(&exact.word(&way).unwrap()).unwrap();
        let slots = effect.source().iter().zip(effect.destination()).filter(|(from, to)| from != to);
        let places: std::collections::BTreeSet<u64> =
            slots.map(|(from, _)| exact.slot_positions()[*from as usize] as u64).collect();
        places.into_iter().take(40).collect()
    };
    run.invoke("session.undo", step(&run.status(), "undo"));
    let block = |row: &str, places: &[u64], mode: &str| {
        let mut args = vec![("positions", list(places)), ("mode", text(mode))];
        if row == "block.add_current" {
            args.push(("revision", at(&run.status(), "revision").clone()));
        }
        run.invoke(row, Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()));
    };
    block("block.add_current", &moved[..3], "exact");
    block("block.add_home", &moved[3..5], "position");
    for (name, kind, members) in [("Cross", "position", &moved[5..9]), ("Mine", "identity", &moved[9..12])] {
        let set = [("name", text(name)), ("kind", text(kind)), ("members", list(members))];
        run.invoke("set.save", json::object(set));
    }
    presses(&run, 1);
    save("Gone", [&[7], &[], &[]], &[], false);
    save("Ring", [&moved[12..14], &moved[14..15], &[7]], &["set/Cross", "block/current"], true);
    save("Ring", [&[], &moved[15..16], &[]], &["set/Mine", "set/Cross", "block/home"], false);
    save("Orbits", [&[], &[], &[3, 30]], &[], true);
    save("Empty", [&[], &[], &[]], &[], true);
    let gone = at(&reading(&run, "solve.locks"), "layers").as_array().unwrap()[0].get("layer").unwrap().clone();
    run.invoke("protection.layer.remove", json::object([("layer", gone)]));
    let (kept, before) = (layers(&run), contents(&solve));
    assert_eq!(kept.len(), 4);
    let turn = json::object([("cap", number(58)), ("rotation", number(2))]);
    let refused = |what: &str| {
        let (args, mut job) = (turn.canonical(), 0);
        let row = "twist.apply";
        run.ok(unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let (answer, before) = (run.answer(), run.status());
        assert_eq!(at(&answer, "status/name"), &text("refused"), "{what}: {}", answer.canonical());
        let code = at(&answer, "status/error/code");
        assert_eq!(code, &text("KN2:protection.piece_would_move"), "{what}");
        same_state(&before, &run.status());
    };
    refused("the solve");

    for beside in [true, false] {
        let practice = tmp.0.join(if beside { "beside" } else { "practice" });
        run.request(copy(&practice, beside));
        assert_eq!(layers(&run), kept, "beside {beside}");
        refused(if beside { "the solve beside its copy" } else { "the copy" });
    }
    assert!(contents(&solve) == before, "the solve's folder changed");
    // What is opened in the copy stays closed in the solve.
    let all = reading(&run, "solve.locks");
    for layer in at(&all, "layers").as_array().unwrap().iter().filter(|layer| at(layer, "on") == &Value::Bool(true)) {
        let args = [("layer", at(layer, "layer").clone()), ("on", Value::Bool(false)), ("confirm", Value::Bool(true))];
        run.invoke("protection.layer.switch", json::object(args));
    }
    run.invoke("twist.apply", turn.clone());
    run.request(back(&run.status()));
    assert_eq!(layers(&run), kept);
    refused("the solve after its copy");
    run.close();
    let alone = run.resume(&tmp.0.join("beside"));
    assert_eq!(at(&alone, "copy"), &Value::Bool(true));
    assert_eq!(layers(&run), kept, "the copy opens by itself with its layers");
    run.close();
}

/// Makes both copies of the open solve in `solve`, one beside it and one that practice goes on in, checks that they have
/// what the solver named and the draft of it, that the solve keeps its own, and that nothing in the copy takes them away.
fn copies_have_what_was_named(run: &Run, tmp: &Temp, solve: &Path, name: &str) {
    let (before, mut bytes, kept) = (run.status(), contents(solve), named(run));
    for (way, beside, worker) in [("a", false, false), ("b", false, true), ("c", true, false), ("d", true, true)] {
        let what = format!("{name}, beside {beside}, over the worker {worker}");
        let practice = tmp.0.join(format!("{name}-{way}"));
        let _worker = worker.then(Beside::on);
        let answer = run.request(copy(&practice, beside));
        assert!(contents(solve) == bytes, "{what}: the solve's folder changed");
        assert_eq!(named(run), kept, "{what}");
        if !beside {
            assert_eq!(at(&answer, "revision/digest"), at(&before, "revision/digest"), "{what}");
            for side in ["mechanical", "desk"] {
                let stands = ["cursor", "undo"].map(|what| at(&answer, &format!("{side}/{what}")).clone());
                assert_eq!(stands, [number(0), Value::Null], "{what}");
            }
            assert_eq!(notes(&practice), [""; 0], "{what}: what made the copy is no action of the solver's");
            // Practice changes the copy, and an undo gives back what it began with and no more.
            edit(run, "Cleanup", &[]);
            run.invoke("orbit.switch", json::object([("orbit", number(6))]));
            assert_ne!(named(run), kept, "{what}");
            run.invoke("desk.undo", desk(&run.status(), "undo"));
            run.invoke("desk.undo", desk(&run.status(), "undo"));
            assert_eq!(named(run), kept, "{what}: after two undos");
            for side in ["mechanical", "desk"] {
                assert_eq!(at(&run.status(), &format!("{side}/undo")), &Value::Null, "{what}");
            }
            same(&before, &run.request(back(&answer)));
            assert_eq!(named(run), kept, "{what}: back in the solve");
            bytes = contents(solve);
        }
    }
    run.close();
    for way in ["b", "c"] {
        run.resume(&tmp.0.join(format!("{name}-{way}")));
        assert_eq!(named(run), kept, "{name}-{way}, opened by itself");
        run.close();
    }
}

/// Never 7: the names and the draft go over, at the state where the solver named them and after a turn, when the Target is
/// an old one in both.
#[test]
fn a_copy_has_the_names_and_the_draft_of_its_solve() {
    let tmp = Temp::new("named");
    let run = Run::new();
    for (name, place, turned) in [
        ("target", "target", false),
        ("wanted", "wanted", false),
        ("turned", "target", true),
        ("home", "target", false),
    ] {
        let solve = tmp.0.join(name);
        run.create(&solve);
        presses(&run, if name == "home" { 0 } else { 3 });
        names_and_drafts(&run, place);
        presses(&run, usize::from(turned));
        let (roles, phases) = named(&run);
        assert_eq!(at(&roles, "target/current"), &Value::Bool(!turned), "{name}");
        assert_eq!(phases.iter().map(|(_, ways)| ways.len()).collect::<Vec<_>>(), [1, 0, 1], "{name}");
        copies_have_what_was_named(&run, &tmp, &solve, name);
    }
}

/// Commits the draft of the closed solve in `folder`; the solve's last note.
fn commit_draft(folder: &Path) -> String {
    let kernel = Arc::new(c600_kernel::Kernel::load(&repo().join("assets")).unwrap());
    let (store, secret) =
        (JournalStore::open(Box::new(SessionDisk::existing(folder).unwrap())).unwrap(), Secret::launch());
    let mut layer = CommandLayer::open(kernel, Table::h08().with_drafts(), secret.clone(), store).unwrap();
    let (mut shell, args) =
        (Shell::new(secret, "built"), json::object([("draft", c600_command::solving::draft_ref())]));
    let receipt = shell.invoke(&mut layer, "operation.preview", args).unwrap();
    let Status::Running(id) = receipt.status else { panic!("{receipt:?}") };
    layer.run_jobs();
    HeadlessFrames::after(&layer).present(&mut shell, &mut layer, id).unwrap();
    let receipt = shell.invoke(&mut layer, "operation.execute", json::object([("preview", number(id))])).unwrap();
    assert!(matches!(receipt.status, Status::Committed(_)), "{receipt:?}");
    drop(layer);
    notes(folder).into_iter().rfind(|line| !line.is_empty()).unwrap()
}

/// Never 7: a way to the wanted piece that a turn has moved since loses its mark in the copy, where the solver would have to
/// name the piece again. Its letters are there, and a commit of them is not noted as typed.
#[test]
fn a_way_without_its_mark_in_the_copy_is_not_noted_as_typed() {
    let (tmp, run) = (Temp::new("unmarked"), Run::new());
    let (solve, practice) = (tmp.0.join("solve"), tmp.0.join("copy"));
    run.create(&solve);
    presses(&run, 3);
    names_and_drafts(&run, "wanted");
    presses(&run, 1);
    let (roles, phases) = named(&run);
    run.request(copy(&practice, false));
    let copied = named(&run);
    assert_eq!(copied.0, roles);
    for (copied, phase) in copied.1.iter().zip(&phases) {
        assert_eq!(copied, &(phase.0.clone(), vec![]));
    }
    run.close();
    // So it is with each phase by itself: the solver writes another Core, or takes one side of the way out.
    let changed = |name: &str, phase: &str, letters: &[i64]| {
        let folder = tmp.0.join(name);
        run.resume(&solve);
        run.request(copy(&folder, false));
        edit(&run, phase, letters);
        run.close();
        commit_draft(&folder)
    };
    let notes = [commit_draft(&practice), changed("core", "Core", &[7, -8]), changed("side", "Cleanup", &[]), {
        // A turn of the solver's own before the way stands in Prepare. Without it the phase is the way alone.
        let way =
            phases[0].0.as_array().unwrap()[1..].iter().map(|letter| letter.as_i64().unwrap()).collect::<Vec<_>>();
        changed("alone", "Prepare", &way)
    }];
    for note in notes {
        assert!(note.contains("\"origin\"") && !note.contains("typed"), "{note}");
    }
}

/// Never 7: the frame of the Target is another one in the copy than in the solve. The one at home comes along, and so does
/// a captured one while the piece stands in it. Otherwise the copy has none: it does not pass the state of the capture.
#[test]
fn a_copy_has_the_frame_of_the_target_or_none() {
    let (tmp, run) = (Temp::new("framed"), Run::new());
    let solve = tmp.0.join("solve");
    run.create(&solve);
    run.close();
    // The turn 1 takes the piece 431 to the place 115.
    commit(&solve, [vec![1]]);
    run.resume(&solve);
    run.invoke("orbit.switch", json::object([("orbit", number(33))]));
    let pair = |piece: u64, place: u64| json::object([("piece", number(piece)), ("destination", number(place))]);
    let frame = |place: u64, name: &str| json::object([("position", number(place)), ("frame", text(name))]);
    let told = |run: &Run| {
        let frame = at(&reading(run, "solve.roles"), "target/frame").clone();
        frame.as_object().is_some().then(|| [at(&frame, "frame"), at(&frame, "stands")].map(Value::canonical))
    };
    let stands_at = |run: &Run| {
        let asked = br#"{"read":"solve.roles"}"#;
        run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
        at(&run.answer(), "value/target/wanted_at").clone()
    };
    let mut copies = 0;
    let mut in_a_copy = |run: &Run| {
        copies += 1;
        let stood = stands_at(run);
        let copied = run.request(copy(&tmp.0.join(format!("copy-{copies}")), false));
        assert_eq!(stands_at(run), stood);
        let there = told(run);
        run.request(back(&copied));
        there
    };
    run.invoke("target.current.set", pair(431, 115));
    run.invoke("target.frame.set", frame(115, "captured"));
    let captured = |stands: &str| Some(["\"captured\"".to_owned(), stands.to_owned()]);
    assert_eq!((told(&run), in_a_copy(&run)), (captured("true"), captured("true")));
    run.close();
    commit(&solve, [vec![-1, 7]]);
    run.resume(&solve);
    assert_eq!((told(&run), in_a_copy(&run)), (captured("false"), None));
    run.invoke("target.current.set", pair(431, 431));
    run.invoke("target.frame.set", frame(431, "home"));
    let home = |stands: &str| Some(["\"home\"".to_owned(), stands.to_owned()]);
    assert_eq!((told(&run), in_a_copy(&run)), (home("false"), home("false")));
    run.close();
}

/// Never 7: a scramble that stands in the draft is the same scramble in the copy, before its commit and after it, and never
/// letters of the solver's own. The names that were given after it stay.
#[test]
fn a_copy_has_the_scramble_that_stands_in_the_draft() {
    let tmp = Temp::new("scrambled");
    let run = Run::new();
    let solve = tmp.0.join("staged");
    run.create(&solve);
    presses(&run, 1);
    let asked = [("seed", number(7)), ("length", number(40)), ("phase", text("Cleanup"))];
    run.invoke("session.scramble", json::object(asked));
    run.invoke("orbit.switch", json::object([("orbit", number(5))]));
    let (_, phases) = named(&run);
    assert_eq!(phases.iter().map(|(_, marks)| marks.len()).collect::<Vec<_>>(), [0, 0, 1]);
    copies_have_what_was_named(&run, &tmp, &solve, "staged");
    // Its commit from the solved state is the way there, letter for letter, and the scramble still stands in the draft.
    let solve = tmp.0.join("mixed");
    run.create(&solve);
    let asked = [("seed", number(7)), ("length", number(40)), ("phase", text("Core"))];
    run.invoke("session.scramble", json::object(asked));
    let (_, phases) = named(&run);
    let letters = phases[1].0.as_array().unwrap().iter().map(|letter| letter.as_i64().unwrap()).collect();
    run.close();
    commit(&solve, [letters]);
    run.resume(&solve);
    assert_eq!(named(&run).0.get("orbit"), Some(&Value::Null));
    run.invoke("orbit.switch", json::object([("orbit", number(33))]));
    run.invoke("target.current.set", json::object([("piece", number(364)), ("destination", number(431))]));
    copies_have_what_was_named(&run, &tmp, &solve, "mixed");
    // A turn later the Target is an old one, and the scramble is no longer the whole way.
    run.resume(&solve);
    presses(&run, 1);
    assert_eq!(at(&named(&run).0, "target/current"), &Value::Bool(false));
    copies_have_what_was_named(&run, &tmp, &solve, "left");
}

/// Never 7: a phase whose macro has changed gives no turns, so half a draft would go over. None does, the copy is made, and
/// the names are there.
#[test]
fn a_draft_that_cannot_be_read_stays_with_its_solve() {
    let tmp = Temp::new("stale");
    let run = Run::new();
    let solve = tmp.0.join("solve");
    run.create(&solve);
    names_and_drafts(&run, "target");
    let saved = json::object([("recipe", Value::Array(vec![word(&[5, 7])]))]);
    let save = [("name", text("mine")), ("word", saved), ("confirm", Value::Bool(true))];
    run.invoke("macro.save", json::object(save));
    let phases = |run: &Run| at(&reading(run, "draft.phases"), "phases").as_array().unwrap().to_vec();
    assert_ne!(at(&phases(&run)[1], "refusal"), &Value::Null, "the macro in Core is another one now");
    let (roles, kept) = (reading(&run, "solve.roles"), phases(&run));
    let copied = run.request(copy(&tmp.0.join("copy"), false));
    for phase in phases(&run) {
        assert_eq!(at(&phase, "parts"), &Value::Array(vec![]), "{}", phase.canonical());
    }
    for key in ["orbit", "target", "buffers"] {
        assert_eq!(at(&reading(&run, "solve.roles"), key), at(&roles, key), "{key}");
    }
    run.request(back(&copied));
    assert_eq!(phases(&run), kept);
    run.close();
}

/// A copy that nobody goes to asks nothing of the open solve: its unsaved text stays open, and its turns go on. Going
/// there is refused over unsaved text, as every way out of a solve is.
#[test]
fn a_copy_beside_the_solve_waits_for_no_unsaved_text() {
    for worker in [false, true] {
        let _worker = worker.then(Beside::on);
        let tmp = Temp::new("unsaved");
        let run = Run::new();
        let solve = tmp.0.join("solve");
        run.create(&solve);
        run.key();
        let id = run.draft();
        run.kept(&solve);
        let (before, bytes) = (run.status(), contents(&solve));
        assert_eq!(run.send(copy(&tmp.0.join("copy"), false)), M6H_E_SESSION);
        assert!(run.error().contains("unsaved documents"), "{}", run.error());
        assert!(!tmp.0.join("copy").exists());
        let answer = run.request(copy(&tmp.0.join("copy"), true));
        same(&before, &answer);
        run.drafted(&id);
        assert!(contents(&solve) == bytes);
        // The text is the solve's and not the copy's.
        assert!(!tmp.0.join("copy").join(SAVES).join("recovery.json").exists());
        run.key();
        assert_ne!(at(&run.status(), "revision/digest"), at(&before, "revision/digest"));
        // The other program has it while this one goes on.
        let other = Run::new();
        assert_eq!(at(&other.resume(&tmp.0.join("copy")), "revision/digest"), at(&before, "revision/digest"));
        other.key();
        other.close();
        run.discard(&id);
        run.close();
    }
}

/// Practice ends where it began, for a copy of the present state and for one of a fixture, also when it is opened again
/// by itself: an undo, a part of an undo, a rollback, a jump and a way to another step stop there and say so.
#[test]
fn nothing_goes_back_past_the_start_of_a_copy() {
    let tmp = Temp::new("floor");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    let fixture = tmp.0.join("record");
    let menu = menu();
    fixture::write(kernel, &assets, Path::new(menu.as_str().unwrap()), &fixture, &["KeyK", "KeyJ"]).unwrap();
    let run = Run::new();
    run.create(&tmp.0.join("solve"));
    presses(&run, 2);
    for name in ["present", "fixture"] {
        let practice = tmp.0.join(name);
        let Value::Object(mut asked) = copy(&practice, false) else { unreachable!() };
        if name == "fixture" {
            let Some(Value::Object(args)) = asked.get_mut("args") else { unreachable!() };
            args.insert("fixture".into(), path(&fixture.join("fixture.json")));
        }
        if let Some(Value::Object(args)) = asked.get_mut("args") {
            // Beside the solve first, and then where practice goes on.
            let there = args.insert("session".into(), path(&tmp.0.join(format!("{name}-beside"))));
            args.insert("open".into(), Value::Bool(false));
            let made = run.request(Value::Object(asked.clone()));
            assert_eq!(at(&made, "copy"), &Value::Bool(false));
            assert_eq!(at(&made, "made/folder"), &path(&tmp.0.join(format!("{name}-beside"))));
            let Some(Value::Object(args)) = asked.get_mut("args") else { unreachable!() };
            args.remove("open");
            args.extend(there.map(|there| ("session".to_owned(), there)));
        }
        let start = run.request(Value::Object(asked));
        let made = written(&practice).0.len() as u64;
        let the_start = |run: &Run, what: &str| {
            let now = run.status();
            assert_eq!(at(&now, "revision/digest"), at(&start, "revision/digest"), "{name}: {what}");
            for side in ["mechanical", "desk"] {
                assert_eq!(at(&now, &format!("{side}/undo")), &Value::Null, "{name}: {what}");
                assert_eq!(at(&now, &format!("{side}/cursor")), &Value::Int(0), "{name}: {what}");
            }
            now
        };
        let ways = |step: u64| {
            let to = json::object([("head", number(step)), ("confirm", Value::Bool(true))]);
            [("session.branch.select", to), ("session.branch.open", json::object([("at", number(step))]))]
        };
        let ends = |run: &Run, what: &str| {
            let now = the_start(run, what);
            let order = at(&now, "revision").clone();
            let written = contents(&practice);
            for target in 0..=made {
                // The host's reading names no target here: a caller that names one made it up.
                let hint = json::object([("order", number(made)), ("target", number(target))]);
                for row in ["session.undo", "session.rollback", "desk.undo"] {
                    let why = refused(run, row, json::object([("hint", hint.clone()), ("confirm", Value::Bool(true))]));
                    assert!(why.contains(START), "{name}: {what}: {row} to {target}: {why}");
                }
                if target > 0 {
                    let part = json::object([("entry", number(target)), ("move", number(0))]);
                    let why = refused(run, "session.undo.partial", part);
                    assert!(why.contains(START), "{name}: {what}: a part of {target}: {why}");
                }
                for (row, args) in ways(target) {
                    // What the copy was made with ends at the start itself, where the solver is.
                    if target == 0 || row == "session.branch.select" {
                        let why = refused(run, row, args);
                        let there = target > 0 && why.contains("You are there already.");
                        assert!(there || why.contains(START), "{name}: {what}: {row} to {target}: {why}");
                    }
                }
            }
            let (undo, mut key) = ("Ctrl+KeyZ", M6hKey::default());
            run.ok(unsafe { m6h_key_down(run.0, undo.as_ptr(), undo.len(), 0, &mut key) });
            run.ok(unsafe { m6h_key_up(run.0, undo.as_ptr(), undo.len()) });
            run.ok(unsafe { m6h_receipts(run.0, 0, ptr::null_mut()) });
            let told = run.answer().canonical();
            assert!(told.contains(START), "{name}: {what}: the key says {told}");
            assert_eq!(at(&the_start(run, what), "revision"), &order, "{name}: {what}");
            assert!(contents(&practice) == written, "{name}: {what}: a refused undo wrote");
        };
        ends(&run, "as it was made");
        // Turns of one's own are undone, one by one and all at once.
        presses(&run, 2);
        let ahead = run.status();
        assert_eq!(at(&ahead, "mechanical/cursor"), &Value::Int(2));
        let inside = json::object([("entry", number(made)), ("move", number(0))]);
        assert!(refused(&run, "session.undo.partial", inside.clone()).contains(START));
        run.invoke("session.undo", step(&run.status(), "undo"));
        run.invoke("session.undo", step(&run.status(), "undo"));
        ends(&run, "after two undos");
        run.invoke("session.redo", step(&run.status(), "redo"));
        run.invoke("session.redo", step(&run.status(), "redo"));
        assert_eq!(at(&run.status(), "revision/digest"), at(&ahead, "revision/digest"));
        for target in 1..=made {
            let hint = json::object([("order", number(made + 6)), ("target", number(target))]);
            let why = refused(&run, "session.rollback", json::object([("hint", hint)]));
            assert!(why.contains(START), "{name}: a jump to {target}: {why}");
        }
        let hint = json::object([("order", number(made + 6)), ("target", number(0))]);
        run.invoke("session.rollback", json::object([("hint", hint)]));
        ends(&run, "after a jump to the start");
        // A change that turns nothing leaves the head inside what the copy was made with.
        protect(&run, "strict", &[]);
        assert!(refused(&run, "session.undo.partial", inside).contains(START), "{name}");
        // The policy stands in no history, so there is still nothing to take back.
        ends(&run, "after a change of the policy");
        run.invoke("protection.policy.set", json::object([("confirm", Value::Bool(true)), ("policy", text("net"))]));
        run.key();
        let left = run.status();
        run.request(back(&start));

        let other = Run::new();
        let alone = other.resume(&practice);
        assert_eq!(at(&alone, "copy"), &Value::Bool(true));
        same_state(&left, &alone);
        other.invoke("session.undo", step(&alone, "undo"));
        ends(&other, "opened again by itself");
        // The solver's own two turns are still there. A way leads to them and back to the start, and no further.
        for (step, state) in [(made + 2, &ahead), (made, &start)] {
            let [(row, args), _] = ways(step);
            other.invoke(row, args);
            assert_eq!(at(&other.status(), "revision/digest"), at(state, "revision/digest"), "{name}: to {step}");
            assert!(
                ways(0).into_iter().all(|(row, args)| refused(&other, row, args).contains(START)),
                "{name}: {step}"
            );
        }
        let [_, (row, args)] = ways(made);
        other.invoke(row, args);
        (0..3).for_each(|_| {
            other.invoke("session.undo", step(&other.status(), "undo"));
        });
        ends(&other, "after ways to other steps");
        other.close();
    }
    run.close();
}

/// Never 1 and 4: whatever happens at a step of the making, the program's end included, the solve's folder stays as it
/// was, and what stands is a whole copy, with the solver's things, or a folder that is named and that nobody opens.
fn walk_a_copy(beside: bool, steps: &str, part: (usize, usize)) {
    let tmp = Temp::new(&format!("copy-walk-{beside}-{}", part.0));
    let (solve, above) = (tmp.0.join("solve"), tmp.0.join("above"));
    let place = above.join("copy");
    let run = Run::new();
    run.create(&solve);
    presses(&run, 2);
    protect(&run, "strict", &[3]);
    run.save_macro("m", &[3, 4]);
    let (before, library) = (run.status(), run.library());
    let bytes = std::cell::RefCell::new(contents(&solve));
    let other = std::rc::Rc::new(Run::new());
    let rival = other.clone();
    walk::Walk {
        prepare: &|| {
            let _ = fs::remove_dir_all(&above);
            fs::create_dir(&above).unwrap();
        },
        make: &|| {
            let made = run.send(copy(&place, beside));
            let why = run.error();
            c600_session::fresh::watch(None);
            assert!(contents(&solve) == *bytes.borrow(), "the solve's folder changed: {why}");
            if made != M6H_OK {
                return Err(why);
            }
            if !beside {
                run.request(back(&run.status()));
                *bytes.borrow_mut() = contents(&solve);
            }
            Ok(())
        },
        rival: std::rc::Rc::new(move |place| rival.shortly("session.new", new_args(place))),
        opens: &|place| {
            let asked = json::object([("session", path(place)), ("menu", menu())]);
            if other.send(request("session.resume", asked)) != M6H_OK {
                return Err(other.error());
            }
            // The rival's are solves of their own.
            if at(&other.answer(), "copy") == &Value::Bool(true) {
                assert_eq!(other.library(), library, "a copy without the solver's things opened");
            }
            other.close();
            Ok(())
        },
        still: &|what| {
            same(&before, &run.status());
            assert!(contents(&solve) == *bytes.borrow(), "{what}");
        },
        nested: true,
        steps,
        part,
    }
    .walk();
    run.close();
}

fn walk_in_threads(beside: bool, steps: &'static str) {
    std::thread::scope(|scope| {
        for part in 0..3 {
            scope.spawn(move || walk_a_copy(beside, steps, (part, 3)));
        }
    });
}

#[test]
fn every_step_of_a_copy_of_the_present_state() {
    walk_in_threads(false, "Barrier 3, Check 4, File 7, Folder 3, Open 1, Publish 1, Sync 13, Write 12");
}

#[test]
fn every_step_of_a_copy_beside_the_solve() {
    walk_in_threads(true, "Barrier 3, Check 4, File 7, Folder 3, Publish 1, Sync 13, Write 12");
}

/// Never 1 and 4, for a stop by the solver at each step of the worker, and at the end before anybody took the copy.
#[test]
fn a_stopped_copy_leaves_nothing() {
    for beside in [false, true] {
        let tmp = Temp::new("copy-stop");
        let run = Run::new();
        run.create(&tmp.0.join("solve"));
        presses(&run, 2);
        protect(&run, "strict", &[3]);
        let asked = copy(&tmp.0.join("copy"), beside);
        let hand = Hand::on(&run);
        let (all, open) = (contents(&tmp.0), run.status());
        let whole = run.opens(&asked);
        run.stands();
        assert!(!tmp.0.join("copy").exists(), "a copy that nobody took stands already");
        let mut steps = Vec::new();
        for (step, _) in hand.seen() {
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
        assert!(steps.len() > 6, "{steps:?}");
        assert!(run.stop(whole));
        run.ends(whole);
        for step in steps {
            let job = hand.hold(&run, &asked, step);
            // The solve goes on meanwhile, and its folder has nothing of the copy.
            same(&open, &run.status());
            assert!(run.stop(job), "{step:?}");
            assert_eq!(at(&run.ends(job), "outcome"), &text("cancelled"), "{step:?}");
            assert!(contents(&tmp.0) == all, "beside {beside}, stopped at {step:?}: something is left");
            assert_eq!(run.take(job), M6H_E_SESSION, "{step:?}");
        }
        let job = run.opens(&asked);
        run.stands();
        run.ok(run.enters(job));
        assert!(tmp.0.join("copy").exists());
        assert_eq!(run.receipts(job).len(), 1);
        run.close();
    }
}

/// What the window is told while the worker gives the solve of its opening `job` its place.
fn is_placed(run: &Run, job: u64) {
    assert_eq!(run.take(job), M6H_E_SESSION);
    assert!(run.error().starts_with(LANE_FULL), "{}", run.error());
}

/// Never 5, at the end too: the window's thread gives a copy its place, where each of its files is read again, or waits for
/// that.
#[test]
fn a_copy_gets_its_place_beside_the_frame() {
    for beside in [false, true] {
        let tmp = Temp::new("copy-place");
        let (run, folder) = (Run::new(), tmp.0.join("copy"));
        run.create(&tmp.0.join("solve"));
        presses(&run, 2);
        let (before, hand) = (run.status(), Hand::on(&run));
        let job = run.opens(&copy(&folder, beside));
        run.stands();
        hand.holds(OpeningStep::Standing);
        is_placed(&run, job);
        hand.stands();
        // The solve was asked first, and its answer is told at the end.
        run.ok(unsafe { m6h_receipts(run.0, 0, ptr::null_mut()) });
        let word = at(&run.answer(), "receipts").as_array().unwrap().last().unwrap().clone();
        assert_eq!((at(&word, "row"), at(&word, "job")), (&text("session.practice"), &Value::Null));
        // The solve goes on while the worker stands still, and nobody asks twice.
        presses(&run, 1);
        let turned = run.status();
        is_placed(&run, job);
        assert!(!folder.exists());
        hand.go();
        run.stands();
        let here = std::thread::current().id();
        let steps: Vec<_> =
            hand.seen().into_iter().filter(|(_, thread)| *thread != here).map(|(step, _)| step).collect();
        assert_eq!(steps, [OpeningStep::Standing, OpeningStep::Done]);
        // It stands, the solve is still the open one, and only a copy that the window goes to is held.
        assert!(folder.join("journal").exists());
        same(&turned, &run.status());
        assert_eq!(SessionDisk::existing(&folder).is_ok(), beside);
        run.ok(run.take(job));
        let answer = run.answer();
        assert_eq!(at(&answer, "receipt/command") == at(&word, "command"), beside);
        let digest = if beside { at(&answer, "made/fixture") } else { at(&answer, "revision/digest") };
        assert_eq!(digest, at(&before, "revision/digest"));
        assert_eq!(run.receipts(job).len(), 1);
        if !beside {
            run.request(back(&answer));
        }
        same(&turned, &run.status());
        run.close();
    }
}

/// Never 4, at the end too: after a stop a copy that has no place yet is left, or the window goes to one that got its
/// place meanwhile. That one stays there, whole and free, and its opening says so.
#[test]
fn a_stop_while_a_copy_gets_its_place() {
    let tmp = Temp::new("copy-place-stop");
    let (run, solve) = (Run::new(), tmp.0.join("solve"));
    run.create(&solve);
    presses(&run, 2);
    let (open, hand, all) = (run.status(), Hand::on(&run), contents(&tmp.0));
    for beside in [false, true] {
        let job = run.opens(&copy(&tmp.0.join("copy"), beside));
        run.stands();
        hand.holds(OpeningStep::Standing);
        is_placed(&run, job);
        hand.stands();
        assert!(run.stop(job));
        assert_eq!((at(&run.ends(job), "outcome"), run.take(job)), (&text("cancelled"), M6H_E_SESSION), "{beside}");
        assert!(run.error().contains(BY_USER), "{}", run.error());
        assert!(contents(&tmp.0) == all, "beside {beside}: something is left");
        same(&open, &run.status());
    }
    // It has its place: once while the worker is not back yet, and once while it waits for the window.
    for waits in [false, true] {
        let folder = tmp.0.join(format!("stands {waits}"));
        let job = run.opens(&copy(&folder, false));
        run.stands();
        hand.holds(if waits { OpeningStep::Reading } else { OpeningStep::Done });
        is_placed(&run, job);
        if waits {
            run.stands();
        } else {
            hand.stands();
        }
        assert!(folder.join("journal").exists());
        run.stop(job);
        let receipt = run.ends(job);
        assert_eq!((at(&receipt, "outcome"), run.take(job)), (&text("cancelled"), M6H_E_SESSION), "{waits}");
        assert!(run.error().contains("was made, but it is not open"), "{}", run.error());
        same(&open, &run.status());
        let other = Run::new();
        assert_eq!(at(&other.resume(&folder), "revision/digest"), at(&open, "revision/digest"));
        other.close();
    }
    run.close();
}

/// The handle of `run` ends, as when its window closes. Another thread does that, so that an end which never comes fails.
fn window_closes(run: Run, when: &str) {
    struct Sent(Run);
    // SAFETY: nothing else has the handle, and no thread of its own uses it.
    unsafe impl Send for Sent {}
    let (sent, (told, ended)) = (Sent(run), std::sync::mpsc::channel());
    std::thread::spawn(move || {
        let sent = sent;
        drop(sent);
        let _ = told.send(());
    });
    assert!(ended.recv_timeout(Duration::from_secs(60)).is_ok(), "{when}: the window does not close");
}

/// Never 4 and 5, when the window closes before it went to the copy: its end waits for a worker that has nothing to do, a
/// copy that has no place yet stays, or one that has its place is not whole and free.
#[test]
fn the_window_closes_before_it_goes_to_the_copy() {
    for when in ["no place yet", "the worker is not back", "it waits in its place", "an unsaved text is in the way"] {
        let tmp = Temp::new("copy-window-closes");
        let (run, solve, folder) = (Run::new(), tmp.0.join("solve"), tmp.0.join("copy"));
        run.create(&solve);
        presses(&run, 2);
        let (open, hand) = (run.status(), Hand::on(&run));
        let job = run.opens(&copy(&folder, false));
        run.stands();
        if when != "no place yet" {
            hand.holds(OpeningStep::Done);
            is_placed(&run, job);
            hand.stands();
        }
        if when.starts_with("it waits") || when.starts_with("an unsaved") {
            hand.go();
            run.stands();
            assert_eq!(at(&run.opening().unwrap(), "state"), &text("waiting"), "{when}");
        }
        if when.starts_with("an unsaved") {
            run.draft();
            assert_eq!(run.take(job), M6H_E_SESSION);
            assert!(run.error().contains(CONFIRMATION_REQUIRED), "{}", run.error());
        }
        window_closes(run, when);
        let placed = when != "no place yet";
        let mut left: Vec<_> = fs::read_dir(&tmp.0).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, if placed { vec!["copy", "solve"] } else { vec!["solve"] }, "{when}");
        for folder in [Some(&solve), placed.then_some(&folder)].into_iter().flatten() {
            let other = Run::new();
            assert_eq!(at(&other.resume(folder), "revision/digest"), at(&open, "revision/digest"), "{when}");
            other.close();
        }
    }
}

/// Never 2: what the solver turns while the copy is made stays in the solve and does not come into the copy, which is the
/// solve of the moment that it was asked for.
#[test]
fn a_turn_that_is_made_meanwhile_is_not_in_the_copy() {
    for beside in [false, true] {
        let tmp = Temp::new("copy-meanwhile");
        let run = Run::new();
        run.create(&tmp.0.join("solve"));
        presses(&run, 2);
        let (before, asked) = (run.status(), written(&tmp.0.join("solve")).1);
        let hand = Hand::on(&run);
        let job = hand.hold(&run, &copy(&tmp.0.join("copy"), beside), OpeningStep::Reading);
        presses(&run, 1);
        let turned = run.status();
        assert_ne!(at(&turned, "revision/digest"), at(&before, "revision/digest"));
        hand.go();
        run.stands();
        run.ok(run.enters(job));
        let answer = run.answer();
        assert_eq!(written(&tmp.0.join("copy")).1, asked, "beside {beside}");
        if beside {
            assert_eq!(at(&answer, "made/fixture"), at(&before, "revision/digest"));
        } else {
            assert_eq!(at(&answer, "revision/digest"), at(&before, "revision/digest"));
            run.request(back(&answer));
        }
        same(&turned, &run.status());
        run.close();
    }
}

/// Never 5: a solve of 100,000 turns is copied letter for letter, and the window's thread waits for none of it: the call
/// returns while the worker has not yet begun.
#[test]
fn a_long_way_is_copied_letter_for_letter_beside_the_frame() {
    let tmp = Temp::new("long");
    let run = Run::new();
    let solve = tmp.0.join("solve");
    run.create(&solve);
    run.close();
    let way = turns(100_001);
    commit(&solve, [way[..99_990].to_vec(), way[99_990..].to_vec()]);
    let before = run.resume(&solve);
    let bytes = contents(&solve);
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &copy(&tmp.0.join("copy"), true), OpeningStep::Reading);
    run.pump();
    hand.go();
    run.stands();
    run.ok(run.enters(job));
    same(&before, &run.answer());
    assert!(contents(&solve) == bytes);
    let (rows, copied) = written(&tmp.0.join("copy"));
    assert_eq!(rows, ["session.practice", "operation.execute"]);
    assert!(copied == way, "the way is another one");
    run.close();
}

/// Never 6: a copy is made of the solve that is open, and of nothing else; with Jumble on it is refused in words. A
/// refused one makes nothing.
#[test]
fn a_copy_is_made_of_a_solve_alone() {
    let tmp = Temp::new("sources");
    let refuses = |run: &Run, what: &str, words: &str| {
        for beside in [false, true] {
            let all = contents(&tmp.0);
            assert_eq!(run.send(copy(&tmp.0.join("refused"), beside)), M6H_E_SESSION, "{what}");
            assert!(run.error().contains(words), "{what}: {}", run.error());
            assert_eq!(run.start(&copy(&tmp.0.join("refused"), beside)), (M6H_E_SESSION, 0), "{what}");
            assert!(run.error().contains(words), "{what}: {}", run.error());
            assert!(contents(&tmp.0) == all, "{what}: something was written");
        }
    };
    let run = Run::new();
    refuses(&run, "no open solve", "practice requires an open solve");
    let (folder, menu_file) = (tmp.0.join("measured"), menu());
    let (folder, menu_file) = (folder.to_str().unwrap(), menu_file.as_str().unwrap());
    let ((folder, folder_len), (menu_file, menu_len)) =
        ((folder.as_ptr(), folder.len()), (menu_file.as_ptr(), menu_file.len()));
    run.ok(unsafe {
        let (puzzle, none) = (M6H_PUZZLE_JUMBLE_OFF, ptr::null());
        m6h_open_session(run.0, puzzle, folder, folder_len, menu_file, menu_len, none, 0, ptr::null_mut())
    });
    refuses(&run, "a measured run", "a measured run");
    run.ok(unsafe { m6h_close_session(run.0, 0, &mut 0) });

    run.create(&tmp.0.join("solve"));
    run.key();
    let copied = run.request(copy(&tmp.0.join("copy"), false));
    refuses(&run, "a copy that is open", "this is a practice copy");
    let Value::Object(mut away) = at(&copied, "practice").clone() else { unreachable!() };
    away.extend([("confirm".into(), Value::Bool(true)), ("open".into(), Value::Bool(false))]);
    assert_eq!(run.send(request("session.practice", Value::Object(away))), M6H_E_SESSION, "a return goes there");
    run.request(back(&copied));
    run.close();
    run.resume(&tmp.0.join("copy"));
    refuses(&run, "a copy that was opened by itself", "this is a practice copy");
    run.close();

    run.jumble(&tmp.0.join("jumbled"));
    run.key();
    refuses(&run, "Jumble on", "needs Jumble off");
    let Value::Object(mut args) = at(&copy(&tmp.0.join("refused"), false), "args").clone() else { unreachable!() };
    args.insert("fixture".into(), text(""));
    assert_eq!(run.send(request("session.practice", Value::Object(args.clone()))), M6H_E_SESSION);
    assert!(run.error().contains("a practice fixture is required"), "{}", run.error());
    args.remove("fixture");
    args.insert("open".into(), Value::Int(0));
    assert_eq!(run.send(request("session.practice", Value::Object(args))), M6H_E_SESSION);
    assert!(!tmp.0.join("refused").exists());
    run.close();
}

/// Not a check: how long a copy of the present state takes, on the window's thread and beside it. Run it alone.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_copy_by_length() {
    let tmp = Temp::new("copy-time");
    let run = Run::new();
    for (name, count, at_once) in [("5", 5, 1), ("1,000", 1_000, 1), ("10,000", 10_000, 1), ("100,000", 100_000, 1_000)]
    {
        let solve = tmp.0.join(format!("solve-{count}"));
        run.create(&solve);
        run.close();
        commit(&solve, turns(count).chunks(at_once).map(<[i64]>::to_vec));
        run.resume(&solve);
        let mut times = [Vec::new(), Vec::new(), Vec::new()];
        for round in 0..5 {
            let asked = copy(&tmp.0.join(format!("copy-{count}-{round}")), true);
            let mut now = Instant::now();
            let mut lap = |part: usize| times[part].push(std::mem::replace(&mut now, Instant::now()).elapsed());
            let job = run.opens(&asked);
            lap(0);
            run.stands();
            lap(1);
            run.ok(run.enters(job));
            lap(2);
        }
        let middle = times.map(|mut all| {
            all.sort();
            all[2].as_secs_f64() * 1e3
        });
        let [asks, makes, takes] = middle;
        println!(
            "{name} turns, {at_once} a step: {asks:.1} ms the request, {makes:.0} ms beside, {takes:.1} ms taken over"
        );
        run.close();
    }
}
