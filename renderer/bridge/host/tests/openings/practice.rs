//! A practice copy of the solve as it is now, `session.practice` without a fixture: what must never happen.
//!
//! 1. The solve's folder changes by a byte, however the making of the copy ends.
//! 2. The copy differs from the solve in its state, its locks or its policy, or a solve with locks makes none.
//! 3. The copy earns something (`tests/scramble.rs`, which has a mixed solve).
//! 4. A half-made folder looks like a solve, or stays after a stop without being named.
//! 5. The way is shortened or computed anew, a long solve is refused without a reason, or the frame waits for its copy.
//! 6. A copy is made of a measured run or of another copy; while a commit is in flight, see the layer's
//!    `tests/lifecycle.rs`.
//!
//! And practice ends where it began: nothing takes a copy back past the state that it was made with.

use super::*;
use c600_command::{CommandLayer, HeadlessFrames, Secret, Shell, Status, Table, TransactionKind};
use c600_session::JournalStore;
use c600_shell_host::readings::m6h_solve_read;
use std::time::Instant;

/// What an undo at the start of a copy is answered.
const START: &str = "the practice starts here";

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn word(moves: &[i64]) -> Value {
    let moves = Value::Array(moves.iter().copied().map(Value::Int).collect());
    json::object([("kind", text("word")), ("moves", moves)])
}

/// The request for a copy of the open solve in `folder`; with `beside` nobody goes there.
fn copy(folder: &Path, beside: bool) -> Value {
    let mut args = vec![("session", path(folder)), ("confirm", Value::Bool(true))];
    args.extend(beside.then_some(("open", Value::Bool(false))));
    request("session.practice", Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()))
}

/// The return from the copy whose report is `copied`.
fn back(copied: &Value) -> Value {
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

/// Why the row is refused.
fn refused(run: &Run, row: &str, args: Value) -> String {
    let args = args.canonical();
    let code = unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut 0) };
    assert_eq!(code, M6H_E_SESSION, "{row} {args} is not refused");
    run.error()
}

/// The rows of the solve in `folder`, and the turns that lead to its head, letter for letter.
fn written(folder: &Path) -> (Vec<String>, Vec<i64>) {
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
        let (before, bytes) = (run.status(), contents(&solve));
        assert_eq!(run.send(copy(&tmp.0.join("copy"), false)), M6H_E_SESSION);
        assert!(run.error().contains("unsaved documents"), "{}", run.error());
        assert!(!tmp.0.join("copy").exists());
        let answer = run.request(copy(&tmp.0.join("copy"), true));
        same(&before, &answer);
        run.drafted(&id);
        assert!(contents(&solve) == bytes);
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
/// by itself: an undo, a part of an undo, a rollback and a jump stop there and say so.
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
            assert_eq!(at(&now, "mechanical/undo"), &Value::Null, "{name}: {what}");
            assert_eq!(at(&now, "mechanical/cursor"), &Value::Int(0), "{name}: {what}");
            now
        };
        let ends = |run: &Run, what: &str| {
            let now = the_start(run, what);
            let order = at(&now, "revision").clone();
            let written = contents(&practice);
            for target in 0..=made {
                // The host's reading names no target here: a caller that names one made it up.
                let hint = json::object([("order", number(made)), ("target", number(target))]);
                for row in ["session.undo", "session.rollback"] {
                    let why = refused(run, row, json::object([("hint", hint.clone()), ("confirm", Value::Bool(true))]));
                    assert!(why.contains(START), "{name}: {what}: {row} to {target}: {why}");
                }
                if target > 0 {
                    let part = json::object([("entry", number(target)), ("move", number(0))]);
                    let why = refused(run, "session.undo.partial", part);
                    assert!(why.contains(START), "{name}: {what}: a part of {target}: {why}");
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
        run.invoke("session.undo", step(&run.status(), "undo"));
        ends(&run, "after the undo of a change of the policy");
        run.key();
        let left = run.status();
        run.request(back(&start));

        let other = Run::new();
        let alone = other.resume(&practice);
        assert_eq!(at(&alone, "copy"), &Value::Bool(true));
        same_state(&left, &alone);
        other.invoke("session.undo", step(&alone, "undo"));
        ends(&other, "opened again by itself");
        other.close();
    }
    run.close();
}

/// Never 1 and 4: whatever happens at a step of the making, the program's end included, the solve's folder stays as it
/// was, and what stands is a whole copy or a folder that is named and that nobody opens.
fn walk_a_copy(beside: bool, steps: &str, part: (usize, usize)) {
    let tmp = Temp::new(&format!("copy-walk-{beside}-{}", part.0));
    let (solve, above) = (tmp.0.join("solve"), tmp.0.join("above"));
    let place = above.join("copy");
    let run = Run::new();
    run.create(&solve);
    presses(&run, 2);
    protect(&run, "strict", &[3]);
    let before = run.status();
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
            let menu = json::object([("session", path(place)), ("menu", menu())]);
            other.shortly("session.resume", menu)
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
    walk_in_threads(false, "Barrier 3, Check 4, File 5, Folder 3, Open 1, Publish 1, Sync 10, Write 9");
}

#[test]
fn every_step_of_a_copy_beside_the_solve() {
    walk_in_threads(true, "Barrier 3, Check 4, File 5, Folder 3, Publish 1, Sync 10, Write 9");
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
        run.ok(run.take(job));
        assert!(tmp.0.join("copy").exists());
        assert_eq!(run.receipts(job).len(), 1);
        run.close();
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
        run.ok(run.take(job));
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
    run.ok(run.take(job));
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
            run.ok(run.take(job));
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
