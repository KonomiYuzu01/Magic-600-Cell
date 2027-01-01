//! The lines of a solve (ADR-D01.15 and .16) as the program writes them: a solve that opens, chooses and takes lines is
//! replayed along them, and a journal in which a line stands where no press of the solver puts it is refused.
mod support;
use c600_command::Direction;
use std::fs;
use support::*;

const OPEN: &str = "session.branch.open";
const SELECT: &str = "session.branch.select";
const TAKE: &str = "session.branch.take";
const YES: (&str, Value) = ("confirm", Value::Bool(true));

fn int(n: u64) -> Value {
    Value::Int(n as i64)
}

fn open(s: &mut Solve, at: u64) {
    s.send(OPEN, object([("at", int(at))]));
}
fn select(s: &mut Solve, head: u64) {
    s.send(SELECT, object([("head", int(head)), YES]));
}
fn take(s: &mut Solve, line: u64) {
    s.send(TAKE, object([("line", int(line))]));
}
fn save(s: &mut Solve, name: &str) {
    let revision = s.layer.revision().to_json();
    s.send("session.checkpoint.save", object([("name", text(name)), ("revision", revision)]));
}
fn mark(name: &str) -> Value {
    let mark = object([("record", text(&format!("checkpoint/{name}"))), ("version", Value::Int(1))]);
    object([("checkpoint", mark), YES])
}

/// Where the program says that the solver is: the line, the step, and the line that stands.
fn place(s: &Solve) -> [Value; 3] {
    let tree = s.layer.solve_tree(&object([])).unwrap();
    let at = v(&tree, "current");
    [v(at, "line").clone(), v(at, "step").clone(), v(&tree, "stands").clone()]
}
/// What the judge says of it after the action `row`.
fn judged(row: &Value) -> [Value; 3] {
    ["line", "step", "stands"].map(|key| v(v(row, "place"), key).clone())
}

/// What the judge says of the copy when action `order` was another one. The whole copy stands again afterwards.
fn forged(copy: &Copy, expect: &Value, orders: &[i64], exit: i32, edit: impl Fn(&mut Value)) -> String {
    let whole = ["journal", "notes"].map(|name| (copy.folder.join(name), fs::read(copy.folder.join(name)).unwrap()));
    orders.iter().for_each(|&order| forge(copy, order, &edit));
    let report = copy.judge(expect, exit);
    whole.iter().for_each(|(path, bytes)| fs::write(path, bytes).unwrap());
    v(&report, "first_difference").canonical()
}

/// A word on the first line, one on the second, and every row of the tree: 15 actions.
fn honest(copy: &Copy) -> Value {
    let mut s = Solve::new(&copy.folder);
    s.word(&[12, -67]); // 1
    s.word(&[1200, 13]); // 2
    s.step("session.undo");
    s.word(&[5]); // 4: a line that stands, since the solver was on the one that stood
    take(&mut s, 0); // 5
    select(&mut s, 2); // 6
    s.step("session.undo");
    s.step("session.redo");
    let mut s = s.reopen();
    s.send(OPEN, object([("at", int(1)), ("name", text("a try"))])); // 9
    s.word(&[-20]); // 10
    s.step("session.undo");
    s.step("session.undo"); // 12: the line that was opened, which leads back to the step 2
    s.step("session.redo"); // 13
    take(&mut s, 9); // 14
    select(&mut s, 2); // 15
    s.close()
}

#[test]
fn a_solve_over_its_lines_is_replayed() {
    let copy = Copy::new("lines");
    let report = copy.judge(&honest(&copy), 0);
    let a = actions(&report);
    let of = |key: &str| a.iter().map(|row| v(row, key).clone()).collect::<Vec<_>>();
    let kinds = [
        "word", "word", "undo", "word", "record", "branch", "undo", "redo", "branch", "word", "undo", "undo", "redo",
        "record", "branch",
    ];
    assert_eq!(of("kind"), kinds.map(text));
    assert_eq!(of("head"), [1, 2, 1, 4, 4, 2, 4, 2, 1, 10, 1, 2, 1, 1, 2].map(Value::Int));
    // Only a step back or forward has an action as its target. A line and a step stand under names of their own.
    let some = |said: &[(usize, i64)]| {
        let mut all = vec![Value::Null; a.len()];
        said.iter().for_each(|&(order, number)| all[order - 1] = Value::Int(number));
        all
    };
    assert_eq!(of("target"), some(&[(3, 2), (7, 6), (8, 6), (11, 10), (12, 9), (13, 9)]));
    assert_eq!(of("takes"), some(&[(5, 0), (14, 9)]));
    assert_eq!(of("goes"), some(&[(6, 2), (9, 1), (15, 2)]));
    // The state is that of the head.
    let after = |order: usize| v(a[order - 1], "after");
    assert_eq!([after(6), after(7), after(8), after(12), after(15)], [2, 4, 2, 2, 2].map(after));
    assert_eq!([after(9), after(13), after(14)], [1, 1, 1].map(after));
}

/// The state of a solve is that of the line on which the solver is, whether they took it over or not. There the program has them
/// when it opens the solve again, so a solver who finishes on a line that they only tried has finished, and one who leaves the
/// finished line for another has not.
#[test]
fn the_state_at_the_end_is_where_a_reopened_solve_stands() {
    for leaves in [false, true] {
        let copy = Copy::new(&format!("lines-end-{leaves}"));
        let mut s = Solve::new(&copy.folder);
        s.word(&[12, -67]); // 1
        s.word(&[5]); // 2, on the line that stands from the beginning to the end
        open(&mut s, 1); // 3
        s.word(&[67, -12]); // 4, which solves the puzzle
        if leaves {
            select(&mut s, 2);
        }
        let report = copy.judge(&s.close(), 0);
        let a = actions(&report);
        let last = a[a.len() - 1];
        let solved = v(a[0], "before");
        assert_eq!(judged(last), if leaves { [0, 2, 0] } else { [3, 4, 0] }.map(int));
        assert_eq!(v(last, "after") == solved, !leaves);
        let s = Solve::open(&copy.folder);
        let stands = s.layer.revision().to_json();
        assert_eq!((place(&s), v(&stands, "digest")), (judged(last), v(last, "after")));
    }
}

/// Every press is one that the program lets through, and after each the judge has the solver on the same step of the same
/// line, with the same line standing.
#[test]
fn a_long_way_over_the_lines_is_the_programs_own() {
    let mut did = std::collections::BTreeSet::new();
    for seed in 1..=3u64 {
        let copy = Copy::new(&format!("walk-{seed}"));
        let (mut s, mut dice) = (Solve::new(&copy.folder), seed);
        let mut draw = |n: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(seed * 2 + 1);
            (dice >> 33) % n
        };
        let named = |key: &str, of: u64| object([(key, int(of)), ("name", text(&format!("try {of}")))]);
        let (mut told, mut marks) = (Vec::new(), 0);
        // The lines, and the word in which each partial undo ended.
        let (mut lines, mut inside) = (vec![0], std::collections::BTreeMap::new());
        for _ in 0..180 {
            let (order, on) = (s.layer.position().order, s.layer.jumbled().is_some());
            let (any, line) = (draw(order + 1), lines[draw(lines.len() as u64) as usize]);
            let letter = 1 + draw(1200) as i64;
            let what = match draw(24) {
                0..5 if on => {
                    // A turn that another piece blocks is refused.
                    if !s.tried("jumble.twist.menu", s.pose_args(letter)) {
                        continue;
                    }
                    "pose"
                }
                0..2 => {
                    s.word(&[letter, 1 + draw(1200) as i64, -letter]);
                    "word"
                }
                2..5 => {
                    s.turn(letter);
                    "turn"
                }
                roll @ 5..10 => {
                    let (row, way) =
                        if roll < 8 { ("session.undo", Direction::Undo) } else { ("session.redo", Direction::Redo) };
                    let Some(hint) = s.layer.undo_hint(way) else { continue };
                    if !s.tried(row, object([("hint", hint.to_json())])) {
                        continue;
                    }
                    row
                }
                roll @ 10..12 if s.tried(OPEN, if roll < 11 { object([("at", int(any))]) } else { named("at", any) }) => OPEN,
                12..14 if s.tried(SELECT, object([("head", int(any)), YES])) => SELECT,
                14..16 if s.tried(TAKE, object([("line", int(line))])) => TAKE,
                16 => {
                    let hide = object([("line", int(line)), ("on", Value::Bool(draw(3) > 0))]);
                    if !s.tried("session.branch.drop", hide) {
                        continue;
                    }
                    "drop"
                }
                17 => {
                    marks += 1;
                    save(&mut s, &format!("m{marks}"));
                    "save"
                }
                18 if marks > 0 && s.tried("session.checkpoint.restore", mark(&format!("m{}", 1 + draw(marks)))) => {
                    "return"
                }
                19 => {
                    let row = if on { "jumble.off" } else { "jumble.on" };
                    if !s.tried(row, object([("revision", s.layer.revision().to_json())])) {
                        continue;
                    }
                    row
                }
                23 if s.tried("session.branch.name", named("line", line)) => "name",
                20 if !on && draw(3) == 0 => {
                    // The draft keeps the scramble, so that a later one may be the same again.
                    let args = [("seed", int(any)), ("length", Value::Int(5)), ("phase", text("Core"))];
                    s.tried("session.scramble", object(args));
                    s.play_draft(c600_command::solving::draft_ref());
                    "scramble"
                }
                _ => {
                    // A word that the solver made, taken back in part.
                    let head = s.layer.revision().to_json();
                    let head: u64 = v(&head, "head").as_str().unwrap().trim_start_matches('e').parse().unwrap();
                    let entry = *inside.get(&head).unwrap_or(&head);
                    let (part, next) = (object([("entry", int(entry)), ("move", int(1 + draw(2)))]), order + 1);
                    if on || entry == 0 || !s.tried("session.undo.partial", part) {
                        continue;
                    }
                    inside.insert(next, entry);
                    "partial"
                }
            };
            did.insert(what);
            let here = place(&s);
            if let Some(line) = here[0].as_i64().map(|line| line as u64).filter(|line| !lines.contains(line)) {
                lines.push(line);
            }
            told.push((s.layer.position().order, here));
            if draw(40) == 0 {
                let here = place(&s);
                s = s.reopen();
                assert_eq!(place(&s), here, "seed {seed}");
            }
        }
        let report = copy.judge(&s.close(), 0);
        let a = actions(&report);
        for (order, place) in told {
            assert_eq!(judged(a[order as usize - 1]), place, "seed {seed}, after action {order}: {:?}", a[order as usize - 1]);
        }
    }
    let all = [
        "drop", "jumble.off", "jumble.on", "name", "partial", "pose", "return", "save", "scramble", "session.branch.open",
        "session.branch.select", "session.branch.take", "session.redo", "session.undo", "turn", "word",
    ];
    assert_eq!(did.into_iter().collect::<Vec<_>>(), all);
}

/// The way to a step may lead over Jumble, and a later entry into Jumble still has every frame where it was on that line.
#[test]
fn a_way_over_jumble_is_replayed() {
    let copy = Copy::new("lines-jumble");
    let mut s = Solve::new(&copy.folder);
    s.turn(1); // 1
    s.cross("jumble.on"); // 2
    s.pose(3); // 3
    let turns = s.off_lattice() as u64; // 4 and 5
    let off = 3 + turns;
    select(&mut s, 1); // with Jumble off
    s.turn(40);
    s.cross("jumble.on");
    s.pose(41);
    s.cross("jumble.off");
    s.turn(7);
    let line = s.layer.position().order;
    select(&mut s, off); // back among the pieces that stand askew
    s.step("session.undo");
    s.step("session.redo");
    select(&mut s, line);
    s.cross("jumble.on");
    s.cross("jumble.off");
    open(&mut s, 2);
    s.pose(3);
    select(&mut s, 0);
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    let after = |order: u64| (v(a[order as usize - 1], "after"), v(a[order as usize - 1], "after_domain"));
    assert_eq!(after(off + 1), after(1));
    assert_eq!(after(line + 1), after(off));
    assert_eq!(v(a[line as usize], "off_lattice"), &Value::Int(1));
    assert_eq!(after(line + 4), after(line));
    assert_eq!(v(a[a.len() - 1], "after"), v(a[0], "before"));
}

/// A scramble begins a solve, whose lines are its own, and a practice copy begins where it was made.
#[test]
fn the_lines_of_one_solve_are_not_those_of_another() {
    let copy = Copy::new("lines-solves");
    let mut s = Solve::new(&copy.folder);
    s.word(&[12]); // 1
    s.scramble(7, 20); // 2 and 3, the draft is kept by itself
    let begun = s.layer.position().order;
    s.turn(9);
    s.step("session.undo");
    s.turn(11);
    let other = s.layer.position().order;
    s.refused(SELECT, object([("head", int(1)), YES]));
    select(&mut s, begun + 1);
    let gone = s.layer.position().order;
    let places = place(&s);
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    assert_eq!(judged(a[gone as usize - 1]), places);
    assert_eq!(places, [int(begun), int(begun + 1), int(other)]);
    let said = forged(&copy, &expect, &[gone as i64], 2, |tx| *change(tx, "target") = int(1));
    assert!(said.contains("another solve"), "{said}");

    // So does a scramble with Jumble on.
    let copy = Copy::new("lines-jumbled-solves");
    let mut s = Solve::new(&copy.folder);
    s.cross("jumble.on"); // 1
    s.pose(3); // 2
    s.jumble_scramble(7, 2); // 3 and 4
    s.refused(SELECT, object([("head", int(1)), YES]));
    s.step("session.undo");
    select(&mut s, 1); // 6
    let places = place(&s);
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    assert_eq!(judged(actions(&report)[5]), places);
    assert_eq!(places, [int(0), int(1), int(0)]);
    let said = forged(&copy, &expect, &[6], 2, |tx| *change(tx, "target") = int(4));
    assert!(said.contains("another solve"), "{said}");

    let copy = Copy::new("lines-practice");
    let mut s = Solve::new(&copy.folder).starting();
    s.send("session.practice", object([("session", text("proof-a")), ("fixture", text("digest")), YES]));
    s.word(&[12, 5]);
    drop(s);
    let mut s = Solve::open(&copy.folder);
    s.refused(SELECT, object([("head", int(1)), YES]));
    s.turn(9); // 3
    select(&mut s, 2);
    s.turn(11); // 5
    select(&mut s, 3);
    let expect = s.close();
    copy.judge(&expect, 0);
    let said = forged(&copy, &expect, &[4], 2, |tx| *change(tx, "target") = int(1));
    assert!(said.contains("before the start of the practice copy"), "{said}");
}

/// Each says a line or a step that no press of the solver can have named there.
#[test]
fn a_forged_line_or_step_is_refused() {
    let copy = Copy::new("lines-forged");
    let expect = honest(&copy);
    let target = |order, to: Value| forged(&copy, &expect, &[order], 2, |tx| *change(tx, "target") = to.clone());
    // A take of a line that stands already, of one that is none, of one that begins later, and of nothing.
    for (order, to, why) in [
        (5, int(4), "stands already"),
        (5, int(2), "no line"),
        (5, int(9), "no line"),
        (14, int(0), "stands already"),
        (5, Value::Null, "target"),
        (5, text("0"), "unreadable"),
        (5, Value::Int(-1), "unreadable"),
    ] {
        let said = target(order, to.clone());
        assert!(said.contains(why), "{order} takes {to:?}: {said}");
    }
    // A move to a step that comes later, to an action that is none, to the step on which the solver is, and to nothing.
    for (order, to, why) in [
        (6, int(9), "no step"),
        (6, int(3), "no step"),
        (6, int(5), "no step"),
        (6, int(4), "already"),
        (6, Value::Null, "unreadable"),
        (9, Value::Null, "unreadable"),
    ] {
        let said = target(order, to.clone());
        assert!(said.contains(why), "{order} goes to {to:?}: {said}");
    }
    // One to another step than that of the head, in each direction.
    for (order, to) in [(6, 0), (6, 1), (9, 0), (9, 2), (15, 0), (15, 10)] {
        let said = target(order, int(to));
        assert!(said.contains("head") || said.contains("post"), "{order} goes to {to}: {said}");
    }
    // An undo takes back a move of the head by its own number and not by that of the step.
    for (order, to) in [(7, 2), (12, 1), (8, 2)] {
        assert!(target(order, int(to)).contains("inverse target is not the history top"));
    }
    copy.judge(&expect, 0);
}

/// Only the three rows name a line or a step, and only an undo and a redo an action.
#[test]
fn a_line_in_a_row_of_another_name_is_refused() {
    let copy = Copy::new("lines-other-rows");
    let mut s = Solve::new(&copy.folder);
    s.word(&[12, -67]); // 1
    s.step("session.undo");
    s.word(&[5]); // 3
    s.send("session.branch.name", object([("line", int(0)), ("name", text("the first"))])); // 4
    s.send("session.branch.drop", object([("line", int(0)), ("on", Value::Bool(true))])); // 5
    s.set("sample", "one"); // 6
    save(&mut s, "here"); // 7
    s.send("session.timer.start", object([])); // 8
    s.send("session.branch.drop", object([("line", int(0)), ("on", Value::Bool(false))])); // 9
    take(&mut s, 0); // 10
    select(&mut s, 1); // 11
    let expect = s.close();
    copy.judge(&expect, 0);
    for order in [1, 3, 4, 5, 6, 7, 8, 9] {
        let said = forged(&copy, &expect, &[order], 2, |tx| *change(tx, "target") = int(0));
        assert!(said.contains("target"), "{order}: {said}");
    }
    // The row that takes a line, under another name or as another kind.
    for row in ["session.branch.name", "session.branch.drop", "workspace.set"] {
        let said = forged(&copy, &expect, &[10], 2, |tx| *change(tx, "row") = text(row));
        assert!(said.contains("target"), "{row}: {said}");
    }
    let said = forged(&copy, &expect, &[10], 2, |tx| *change(tx, "kind") = text("branch"));
    assert!(said.contains("line"), "{said}");
    for (kind, row) in [("branch", TAKE), ("branch", "session.undo"), ("workspace", SELECT), ("commit", SELECT)] {
        let said = forged(&copy, &expect, &[11], 2, |tx| {
            *change(tx, "kind") = text(kind);
            *change(tx, "row") = text(row);
        });
        assert!(!said.contains("null"), "{kind} on {row}: {said}");
    }
}

/// Nothing but a row of the history moves the head, and a move of the head says what it is as the program does.
#[test]
fn a_head_that_moves_without_its_row_is_refused() {
    let copy = Copy::new("lines-head");
    let expect = honest(&copy);
    let [e1, e2] = ["e1", "e2"].map(text);
    // The take of the line 0 as if it had led there as well, with the state of that line and without it.
    let report = copy.judge(&expect, 0);
    let there = v(actions(&report)[1], "after").clone();
    for whole in [false, true] {
        let said = forged(&copy, &expect, &[5], 2, |tx| {
            let revision = change(tx, "revision");
            *change(revision, "head") = e2.clone();
            if whole {
                *change(revision, "digest") = there.clone();
                *change(tx, "post") = there.clone();
            }
        });
        assert!(said.contains("differs at"), "{said}");
    }
    // A move that says it stayed, and one that ends beside its step.
    for (order, key, to) in [(6, "head", text("e4")), (6, "head", text("e6")), (9, "head", e2), (15, "head", e1)] {
        let said = forged(&copy, &expect, &[order], 2, |tx| *change(change(tx, "revision"), key) = to.clone());
        assert!(said.contains("revision head"), "{order}: {said}");
    }
    // What a press of the row always has.
    let forms: [(i64, &str, Value, &str); 9] = [
        (6, "confirm", Value::Bool(false), "confirm"),
        (9, "confirm", Value::Bool(true), "confirm"),
        (6, "literal", text("x"), "literal"),
        (6, "recipe", Value::Array(vec![]), "unreadable"),
        (6, "caller", text("run"), "unreadable"),
        (6, "job", int(1), "job"),
        (9, "records", Value::Null, "unreadable"),
        (5, "confirm", Value::Bool(true), "confirm"),
        (5, "job", Value::Null, "job"),
    ];
    for (order, key, to, why) in forms {
        let said = forged(&copy, &expect, &[order], 2, |tx| {
            let Value::Object(fields) = tx else { panic!() };
            fields.insert(key.into(), to.clone());
        });
        assert!(said.contains(why), "{order} with {key}: {said}");
    }
}

/// A closed lock holds on a way as in a commit: what it holds is the same at the end of each part, and under Strict no turn
/// on the way takes it along.
#[test]
fn a_lock_holds_on_the_way_to_a_line() {
    let lock = |s: &mut Solve, orbits: &[i64]| {
        let orbits = Value::Array(orbits.iter().copied().map(Value::Int).collect());
        s.send("protection.orbit.set", object([("orbits", orbits), YES]));
    };
    for jumbled in [false, true] {
        let copy = Copy::new(&format!("lines-locked-{jumbled}"));
        let mut s = Solve::new(&copy.folder);
        if jumbled {
            s.cross("jumble.on");
        }
        let first = s.layer.position().order + 1;
        if jumbled { s.pose(12) } else { s.turn(12) }
        select(&mut s, first - 1);
        lock(&mut s, &[2]);
        s.refused(SELECT, object([("head", int(first)), YES]));
        lock(&mut s, &[]); // the last action but one
        select(&mut s, first);
        let order = s.layer.position().order as i64;
        let expect = s.close();
        copy.judge(&expect, 0);
        let still = Value::Array(vec![Value::Int(2)]);
        let said = forged(&copy, &expect, &[order - 1, order], 2, |tx| *change(tx, "orbits") = still.clone());
        assert!(said.contains("protected"), "{said}");
    }
    // The program's way leads on from a mark and not over the return to it, so nothing is turned here. Each of the turns
    // of the return would take the locked orbit along.
    for strict in [false, true] {
        let copy = Copy::new(&format!("lines-return-{strict}"));
        let mut s = Solve::new(&copy.folder);
        s.turn(12); // 1
        save(&mut s, "here"); // 2
        s.turn(40); // 3
        s.tried("session.checkpoint.restore", mark("here")); // 4
        let policy = if strict { "strict" } else { "net" };
        if strict {
            s.send("protection.policy.set", object([("policy", text(policy)), YES]));
        }
        lock(&mut s, &[2]);
        open(&mut s, 1);
        let end = s.layer.position().order;
        let report = copy.judge(&s.close(), 0);
        let last = actions(&report)[end as usize - 1];
        assert_eq!((v(last, "head"), v(last, "goes")), (&int(1), &int(1)), "{policy}");
    }
}
