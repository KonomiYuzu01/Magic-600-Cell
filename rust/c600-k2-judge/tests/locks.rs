//! The layers of locks in a journal (ADR-D01.65): the judge reads the five rows and the kind `lock`, checks every turn
//! against what the closed layers hold, and proves nothing of what it does not know.
mod support;
use c600_kernel::{Derivation, ProtectedSet};
use c600_session::journal::scan;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use support::*;

const SAVE: &str = "protection.layer.save";
const SWITCH: &str = "protection.layer.switch";
const REMOVE: &str = "protection.layer.remove";
const PROTECT: &str = "protection.position.protect";
const RELEASE: &str = "protection.position.release";
const YES: (&str, Value) = ("confirm", Value::Bool(true));

fn numbers(list: &[u64]) -> Value {
    Value::Array(list.iter().map(|&n| Value::Int(n as i64)).collect())
}

fn fields(list: Vec<(&str, Value)>) -> Value {
    Value::Object(list.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

fn holds(places: &[u64], pieces: &[u64], groups: &[&str], orbits: &[u64]) -> Value {
    let groups = Value::Array(groups.iter().map(|group| text(group)).collect());
    object([("places", numbers(places)), ("pieces", numbers(pieces)), ("groups", groups), ("orbits", numbers(orbits))])
}

/// The places that `letters` change, and their orbits.
fn changed(letters: &[i64]) -> (BTreeSet<u64>, BTreeSet<u64>) {
    let kernel = kernel();
    let turned = kernel.derive(&kernel.solved(), &kernel.word(letters).unwrap(), &ProtectedSet::none()).unwrap();
    let Derivation::Derived(turned) = turned else { panic!("nothing is locked") };
    let moved = turned.state.labels().iter().enumerate().filter(|(slot, label)| *slot as i32 != **label);
    let places: BTreeSet<u64> = moved.map(|(slot, _)| kernel.slot_positions()[slot] as u64).collect();
    let orbits = places.iter().map(|&place| kernel.position_orbits()[place as usize] as u64).collect();
    (places, orbits)
}

/// The first place that `first` changes and `second` does not.
fn only(first: &[i64], second: &[i64]) -> u64 {
    *changed(first).0.difference(&changed(second).0).next().unwrap()
}

fn layer(s: &Solve, record: &str) -> Value {
    let version = s.layer.records()[record].version;
    object([("record", text(record)), ("version", Value::Int(version as i64))])
}

fn save(s: &mut Solve, name: &str, holds: Value, on: bool) {
    s.send(SAVE, object([("name", text(name)), ("holds", holds), ("on", Value::Bool(on))]));
}

fn switch(s: &mut Solve, record: &str, on: bool) {
    let mut args = vec![("layer", layer(s, record)), ("on", Value::Bool(on))];
    args.extend((!on).then_some(YES));
    s.send(SWITCH, fields(args));
}

fn place(s: &mut Solve, row: &str, place: u64) {
    let mut args = vec![("position", Value::Int(place as i64)), ("mode", text("exact"))];
    args.extend((row == RELEASE).then_some(YES));
    s.send(row, fields(args));
}

fn set(s: &mut Solve, name: &str, kind: &str, members: &[u64]) {
    let args =
        [("kind", text(kind)), ("members", numbers(members)), ("name", text(name)), ("replace", Value::Bool(true))];
    s.send("set.save", object(args));
}

fn policy(s: &mut Solve, name: &str) {
    s.send("protection.policy.set", object([("policy", text(name)), YES]));
}

fn transactions(copy: &Copy) -> Vec<Value> {
    let journal = scan(&fs::read(copy.folder.join("journal")).unwrap());
    let frames = journal.payloads.iter().map(|payload| json::parse(payload).unwrap());
    frames.filter_map(|frame| frame.get("transaction").cloned()).collect()
}

/// The order of action `nth` of the row `row`, from 0.
fn order(copy: &Copy, row: &str, nth: usize) -> i64 {
    let all = transactions(copy);
    let mut of_row = all.iter().filter(|tx| v(tx, "row") == &text(row));
    v(of_row.nth(nth).unwrap_or_else(|| panic!("{nth} {row}")), "order").as_i64().unwrap()
}

/// Judges the copy as it lies there, under a seal of its journal.
fn sealed(copy: &Copy, expect: &Value, exit: i32) -> Value {
    let mut expect = expect.clone();
    let journal = fs::read(copy.folder.join("journal")).unwrap();
    *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&journal));
    copy.judge(&expect, exit)
}

/// Judges the copy with action `order` rewritten, puts the copy back, and gives what the judge says is wrong.
fn forged(copy: &Copy, expect: &Value, order: i64, exit: i32, edit: impl Fn(&mut Value)) -> String {
    let whole = ["journal", "notes"].map(|name| (copy.folder.join(name), fs::read(copy.folder.join(name)).unwrap()));
    forge(copy, order, edit);
    let report = sealed(copy, expect, exit);
    whole.iter().for_each(|(path, bytes)| fs::write(path, bytes).unwrap());
    v(&report, "first_difference").canonical()
}

/// The one record that the action writes.
fn record(tx: &mut Value) -> &mut Value {
    if tx.get("record").is_some() {
        return change(tx, "record");
    }
    let Value::Array(records) = change(tx, "records") else { panic!() };
    assert_eq!(records.len(), 1);
    &mut records[0]
}

/// Gives the field `name` of what the action writes into its one record the value `value`, in an object of its own.
fn with<'a>(copy: &'a Copy, name: &'a str, value: Value) -> impl Fn(&mut Value) + 'a {
    move |tx| {
        let (stored, objects) = (change(record(tx), "value"), copy.folder.join("objects"));
        let whole = fs::read(objects.join(v(stored, "object").as_str().unwrap())).unwrap();
        let mut whole = json::parse(&whole).unwrap();
        *change(change(&mut whole, "payload"), name) = value.clone();
        let name = c600_digest::sha256_hex(whole.canonical().as_bytes());
        fs::write(objects.join(&name), whole.canonical()).unwrap();
        *stored = object([("object", text(&name))]);
    }
}

fn closed(copy: &Copy) -> impl Fn(&mut Value) + '_ {
    with(copy, "on", Value::Bool(true))
}

/// A solve whose journal has every kind of action that the program writes, with turns under closed layers in both forms
/// of the puzzle. Its layers are `lock/1` with a place, a piece, two sets and a block, `lock/2` with single places, and
/// `lock/3` with whole orbits, of which every turn moves some piece.
fn every_kind(copy: &Copy) -> Value {
    let mut s = Solve::new(&copy.folder);
    let turned = part(0);
    let moving = |place: &u64| kernel().position_orbits()[*place as usize] >= 0;
    let still: Vec<u64> =
        (0..c600_kernel::PIECES as u64).filter(|p| moving(p) && !turned.contains(p)).take(10).collect();
    set(&mut s, "ring", "position", &[still[4], still[9]]);
    set(&mut s, "own", "identity", &[still[6]]);
    s.send("block.add_home", object([("positions", numbers(&[still[7]])), ("mode", text("exact"))]));
    let groups = ["block/home", "set/own", "set/ring"];
    save(&mut s, "Ring", holds(&[still[0]], &[still[1]], &groups, &[]), true);
    policy(&mut s, "strict");
    s.word(&[1]);
    s.step("session.undo");
    s.step("session.redo");
    s.cross("jumble.on");
    s.pose(1);
    s.step("session.undo");
    s.step("session.redo");
    s.cross("jumble.off");
    place(&mut s, PROTECT, still[2]);
    place(&mut s, PROTECT, still[3]);
    place(&mut s, RELEASE, still[2]);
    s.word(&[1]);
    policy(&mut s, "net");
    let mut s = s.reopen();
    s.word(&[-1]);
    switch(&mut s, "lock/1", false);
    let second = layer(&s, "lock/2");
    s.send(REMOVE, object([("layer", second), YES]));
    s.episode(0, false);
    s.layout();
    s.reset();
    s.reset();
    s.send("protection.orbit.set", object([("orbits", numbers(&[2]))]));
    save(&mut s, "Orbits", holds(&[], &[], &[], &[2, 4]), true);
    switch(&mut s, "lock/1", true);
    s.close()
}

/// Never: an action of the program that the judge takes for something else, or one that it does not know and lets pass.
/// The list of kinds is that of the program's own store, so a new one is missed here first.
#[test]
fn a_journal_with_every_kind_of_action_is_read() {
    let copy = Copy::new("every-kind");
    let expect = every_kind(&copy);
    let all = transactions(&copy);
    let kinds: BTreeSet<&str> = all.iter().map(|tx| v(tx, "kind").as_str().unwrap()).collect();
    let known = [
        "commit",
        "crossing",
        "exit",
        "jumble_move",
        "jumble_word",
        "lock",
        "policy",
        "protection",
        "record",
        "redo",
        "undo",
        "workspace",
    ];
    assert_eq!(kinds.into_iter().collect::<Vec<_>>(), known);
    let report = copy.judge(&expect, 0);
    let entries = actions(&report);
    assert_eq!(v(entries.last().unwrap(), "orbits"), &numbers(&[2, 4]), "the orbit by itself and those of the layer");
    let mut told = BTreeMap::new();
    for (tx, entry) in all.iter().zip(entries) {
        if v(tx, "kind") == &text("lock") {
            assert_eq!((v(entry, "kind"), v(entry, "history")), (&text("protection"), &text("none")));
            assert_eq!(v(entry, "before"), v(entry, "after"));
            *told.entry(v(tx, "row").as_str().unwrap().to_owned()).or_insert(0) += 1;
        }
    }
    let rows = [(REMOVE, 1), (SAVE, 2), (SWITCH, 2), (PROTECT, 2), (RELEASE, 1)];
    assert_eq!(told, rows.map(|(row, n)| (row.to_owned(), n)).into());

    // Whatever its kind is, an action whose kind nobody knows proves nothing, and so does a lock by another row.
    let mut seen = BTreeSet::new();
    for tx in all.iter().filter(|tx| seen.insert(v(tx, "kind").as_str().unwrap())) {
        let at = v(tx, "order").as_i64().unwrap();
        let said = forged(&copy, &expect, at, 4, |tx| *change(tx, "kind") = text("future_lock"));
        assert!(said.contains("unsupported transaction future_lock"), "{said}");
        if v(tx, "kind") != &text("lock") {
            let said = forged(&copy, &expect, at, 4, |tx| *change(tx, "kind") = text("lock"));
            assert!(said.contains("unsupported transaction lock"), "{said}");
        }
    }
    let first = order(&copy, SAVE, 0);
    let said = forged(&copy, &expect, first, 4, |tx| *change(tx, "row") = text("protection.layer.merge"));
    assert!(said.contains("unsupported transaction lock"), "{said}");

    // The first journals with layers called their kind `workspace`.
    let locks: Vec<i64> =
        all.iter().filter(|tx| v(tx, "kind") == &text("lock")).map(|tx| v(tx, "order").as_i64().unwrap()).collect();
    for at in locks {
        forge(&copy, at, |tx| *change(tx, "kind") = text("workspace"));
    }
    sealed(&copy, &expect, 0);
}

/// Never: a turn passes that moved what a closed layer held. A layer that was open during the turn is closed in the
/// forged copy, for each thing that a layer may hold, and for a turn, a word, an undo and a redo.
#[test]
fn a_turn_against_a_closed_layer_is_refused() {
    let (moved, other) = (only(&[1], &[3]), only(&[3], &[1]));
    let orbit = kernel().position_orbits()[moved as usize] as u64;
    let set_of = |kind: &'static str, member: u64| move |s: &mut Solve| set(s, "ring", kind, &[member]);
    type Before = Box<dyn Fn(&mut Solve)>;
    let none = || -> Before { Box::new(|_| {}) };
    let cases: [(&str, Value, Before, bool); 8] = [
        ("place", holds(&[moved], &[], &[], &[]), none(), false),
        ("piece", holds(&[], &[moved], &[], &[]), none(), false),
        ("orbit", holds(&[], &[], &[], &[orbit]), none(), false),
        ("places", holds(&[], &[], &["set/ring"], &[]), Box::new(set_of("position", moved)), false),
        ("pieces", holds(&[], &[], &["set/ring"], &[]), Box::new(set_of("identity", moved)), false),
        ("other-place", holds(&[other], &[], &[], &[]), none(), true),
        ("other-piece", holds(&[], &[other], &[], &[]), none(), true),
        ("other-places", holds(&[], &[], &["set/ring"], &[]), Box::new(set_of("position", other)), true),
    ];
    for (name, held, before, passes) in cases {
        for strict in [false, true] {
            let copy = Copy::new(&format!("held-{name}-{strict}"));
            let mut s = Solve::new(&copy.folder);
            before(&mut s);
            if strict {
                policy(&mut s, "strict");
            }
            save(&mut s, "Ring", held.clone(), false);
            s.word(&[1]);
            s.step("session.undo");
            s.step("session.redo");
            let expect = s.close();
            copy.judge(&expect, 0);
            let at = order(&copy, SAVE, 0);
            if passes {
                forge(&copy, at, closed(&copy));
                sealed(&copy, &expect, 0);
                continue;
            }
            let said = forged(&copy, &expect, at, 2, closed(&copy));
            assert!(said.contains(if strict { "protected prefix" } else { "protected net" }), "{name}: {said}");
        }
    }
}

/// Under Net a word may carry away what a layer holds and bring it back. Under Strict it may not, and the judge tells the
/// two apart by the policy that stood then.
#[test]
fn a_word_that_brings_back_what_it_took_passes_under_net_alone() {
    let word = [1, 3, -1, -3];
    let held = *changed(&[1]).0.difference(&changed(&word).0).next().unwrap();
    let copy = Copy::new("net-and-strict");
    let mut s = Solve::new(&copy.folder);
    policy(&mut s, "strict");
    policy(&mut s, "net");
    save(&mut s, "Ring", holds(&[held], &[], &[], &[]), true);
    s.word(&word);
    s.cross("jumble.on");
    s.step("session.undo");
    s.step("session.undo");
    let expect = s.close();
    copy.judge(&expect, 0);
    let said = forged(&copy, &expect, 2, 2, |tx| *change(tx, "policy") = text("strict"));
    assert!(said.contains("protected prefix"), "{said}");
}

/// With Jumble on a place holds the piece that stands whole on it. Where none does, no turn is proved.
#[test]
fn a_layer_holds_with_jumble_on_as_well() {
    let moved = only(&[1], &[3]);
    for (name, held) in [("place", holds(&[moved], &[], &[], &[])), ("piece", holds(&[], &[moved], &[], &[]))] {
        let copy = Copy::new(&format!("jumble-{name}"));
        let mut s = Solve::new(&copy.folder);
        save(&mut s, "Ring", held, false);
        s.cross("jumble.on");
        s.pose(1);
        s.step("session.undo");
        let expect = s.close();
        copy.judge(&expect, 0);
        let said = forged(&copy, &expect, order(&copy, SAVE, 0), 2, closed(&copy));
        assert!(said.contains("protected"), "{name}: {said}");
    }

    let copy = Copy::new("jumble-empty");
    let mut s = Solve::new(&copy.folder);
    s.cross("jumble.on");
    s.off_lattice();
    let gone = s.empty_place();
    save(&mut s, "Ring", holds(&[gone], &[], &[], &[]), false);
    s.step("session.undo");
    let expect = s.close();
    copy.judge(&expect, 0);
    let said = forged(&copy, &expect, order(&copy, SAVE, 0), 4, closed(&copy));
    assert!(said.contains("no whole piece"), "{said}");
}

/// Never: a change of a layer passes that the row does not make, that nobody confirmed, or that another row wrote.
#[test]
fn a_change_of_a_layer_is_the_one_that_its_row_makes() {
    let copy = Copy::new("rows");
    let mut s = Solve::new(&copy.folder);
    set(&mut s, "ring", "position", &[7]); // 1
    save(&mut s, "Ring", holds(&[5], &[], &["set/ring"], &[3]), true); // 2
    switch(&mut s, "lock/1", false);
    set(&mut s, "ring", "position", &[8]);
    switch(&mut s, "lock/1", true);
    place(&mut s, PROTECT, 9); // 6
    place(&mut s, RELEASE, 9);
    let args = [
        ("layer", layer(&s, "lock/1")),
        ("name", text("Ring")),
        ("holds", holds(&[5], &[], &[], &[])),
        ("on", Value::Bool(true)),
        YES,
    ];
    s.send(SAVE, object(args)); // 8
    let first = layer(&s, "lock/1");
    s.send(REMOVE, object([("layer", first), YES])); // 9
    s.word(&[1]);
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let orbits: Vec<_> = actions(&report).iter().map(|entry| v(entry, "orbits").canonical()).collect();
    assert_eq!(
        orbits,
        ["[]", "[3]", "[]", "[]", "[3]", "[3]", "[3]", "[]", "[]", "[]"],
        "the orbits of the closed layers"
    );

    for release in [3, 7, 8, 9] {
        let said = forged(&copy, &expect, release, 2, |tx| *change(tx, "confirm") = Value::Bool(false));
        assert!(said.contains("unconfirmed release"), "{release}: {said}");
    }
    let said = forged(&copy, &expect, 3, 2, closed(&copy));
    assert!(said.contains("a group that a closed layer holds"), "{said}");
    let not_its = "a change of a layer that its row does not make";
    let forms = [
        (5, not_its, "name", text("Cross")),
        (5, not_its, "holds", holds(&[5, 6], &[], &["set/ring"], &[3])),
        (6, not_its, "holds", holds(&[9, 10], &[], &[], &[])),
        (6, not_its, "on", Value::Bool(false)),
        (7, not_its, "holds", holds(&[9], &[], &[], &[])),
        (2, "does not read", "holds", holds(&[5, 5], &[], &["set/ring"], &[3])),
        (2, "does not read", "holds", holds(&[177_120], &[], &[], &[])),
        (2, "does not read", "on", text("yes")),
    ];
    for (at, told, name, value) in forms {
        let said = forged(&copy, &expect, at, 2, with(&copy, name, value));
        assert!(said.contains(told), "{at}: {said}");
    }
    // A layer that a row of another work wrote, and one under a name that none has.
    let named = |name: &'static str| move |tx: &mut Value| *change(record(tx), "name") = text(name);
    let said = forged(&copy, &expect, 1, 4, named("lock/4"));
    assert!(said.contains("a layer of locks that set.save wrote"), "{said}");
    for name in ["lock/0", "lock/01", "lock/x", "set/ring"] {
        let said = forged(&copy, &expect, 2, 2, named(name));
        assert!(said.contains("a layer without a number"), "{name}: {said}");
    }
}

/// A turn under a closed layer whose group nobody can read is not proved, whoever the turn moves.
#[test]
fn a_group_that_does_not_read_proves_no_turn() {
    let copy = Copy::new("group");
    let mut s = Solve::new(&copy.folder);
    let still = only(&[3], &[1]);
    set(&mut s, "ring", "position", &[still]);
    save(&mut s, "Ring", holds(&[], &[], &["set/ring"], &[]), true);
    s.word(&[1]);
    let expect = s.close();
    copy.judge(&expect, 0);
    for (name, value) in [("kind", text("cell")), ("members", numbers(&[3]))] {
        let said = forged(&copy, &expect, 1, 4, with(&copy, name, value));
        assert!(said.contains("whose group does not read"), "{said}");
    }
}

/// A practice copy gets the layers of its solve as layers of its own before it is opened. No step back reaches them, they
/// hold in the copy, and the solver opens them there.
#[test]
fn a_practice_copy_with_layers_of_its_own_is_read() {
    let copy = Copy::new("practice-layers");
    let (own, others) = (part(0), part(1).union(&part(2)).copied().collect());
    let moving = |place: &&u64| kernel().position_orbits()[**place as usize] >= 0;
    let held = *own.difference(&others).find(moving).unwrap();
    let mut s = Solve::new(&copy.folder).starting();
    s.send("session.practice", object([("session", text("proof-a")), ("fixture", text("digest")), YES]));
    s.word(&[3]);
    save(&mut s, "Ring", holds(&[held], &[], &[], &[]), true);
    let mut s = s.reopen();
    s.resume();
    s.word(&[5]);
    s.step("session.undo");
    assert_eq!(s.layer.position().moves.undo, 0, "the start of the practice");
    s.step("session.redo");
    switch(&mut s, "lock/1", false);
    s.word(&[1]);
    let expect = s.close();
    copy.judge(&expect, 0);
    let said = forged(&copy, &expect, order(&copy, SWITCH, 0), 2, closed(&copy));
    assert!(said.contains("protected net"), "{said}");
}
