//! What a step moved (`history.moved`, `readings/moved.rs`), against the states before and after it, which the test keeps
//! while it makes the solve and compares piece by piece. What must never happen:
//!
//! 1. The mask has a piece that the step left as it was, or lacks one that it moved or turned in its place.
//! 2. An answer changes with what the solver does later, or is that of another step.
//! 3. A step that has no answer gets a mask, or one that moved nothing is refused.
//! 4. An answer waits for the journal, or the reading changes the solve.

use std::collections::BTreeMap;
use std::sync::mpsc::channel;

use c600_command::code::{ARGUMENT_FORM, ENGINE_LOST, RETAINED_TOOL_NEEDS_JUMBLE_OFF, REVISION_GONE};
use c600_kernel::{Snapshot, PIECES, SLOTS};

use super::super::moved::Moved;
use super::super::piece::Source;
use super::piece::{Kept, NEVER};
use super::*;

/// A solve whose states the test writes down.
struct Told {
    solve: Kept,
    source: Source,
    moved: Moved,
    /// The states before and after each action, by its number.
    steps: BTreeMap<u64, [Snapshot; 2]>,
}

impl Told {
    fn new(name: &str) -> Told {
        let (_, exact, menu) = model();
        let mut solve = Kept::new(name);
        solve.layer.pin_menu(exact.clone(), Menu::from_record(exact, menu).unwrap()).unwrap();
        let source = solve.source();
        Told { solve, source, moved: Moved::default(), steps: BTreeMap::new() }
    }

    /// What `act` does, as one action. Gives its number.
    #[track_caller]
    fn act(&mut self, act: impl FnOnce(&mut Kept)) -> u64 {
        let (before, last) = (self.solve.layer.snapshot().clone(), self.solve.layer.position().order);
        act(&mut self.solve);
        let order = self.solve.layer.position().order;
        assert_eq!(order, last + 1, "one action");
        self.steps.insert(order, [before, self.solve.layer.snapshot().clone()]);
        order
    }

    #[track_caller]
    fn commit(&mut self, moves: &[i64]) -> u64 {
        self.act(|solve| solve.commit(moves))
    }

    #[track_caller]
    fn run(&mut self, row: &str, args: Value) -> u64 {
        self.act(|solve| drop(solve.run(row, args)))
    }

    #[track_caller]
    fn step(&mut self, direction: Direction) -> u64 {
        let hint = self.solve.layer.undo_hint(direction).unwrap().to_json();
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.run(row, json::object([("hint", hint), ("confirm", Value::Bool(true))]))
    }

    #[track_caller]
    fn cross(&mut self, row: &str) -> u64 {
        let revision = self.solve.layer.revision().to_json();
        self.run(row, json::object([("revision", revision)]))
    }

    fn turn(&mut self, item: u64) -> u64 {
        let row = "jumble.twist.menu";
        let args = turn_args(row, "letter", item, self.solve.layer.revision().to_json());
        self.run(row, args)
    }

    fn asked(&mut self, request: &Value) -> Value {
        let (effects, names) = Default::default();
        let (moved, source) = (self.moved.clone(), Some(self.source.clone()));
        let beside = Beside { moved, source, ..beside(&effects, &names) };
        let (generation, position) = (self.solve.layer.generation(), self.solve.layer.position());
        let answer = answer(&mut self.solve.layer, beside, &request.canonical()).unwrap();
        assert_eq!((self.solve.layer.generation(), self.solve.layer.position()), (generation, position));
        answer
    }

    fn once(&mut self, entry: u64) -> Value {
        self.asked(&request(entry))
    }

    /// The answer of `entry` once it is there.
    #[track_caller]
    fn answer(&mut self, entry: u64) -> Value {
        let start = Instant::now();
        loop {
            let answer = self.once(entry);
            let pending = json::object([("entry", number(entry)), ("pending", Value::Bool(true))]);
            if get(&answer, "value") != &pending {
                return answer;
            }
            assert!(start.elapsed() < NEVER, "no answer comes");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[track_caller]
    fn refused(&mut self, entry: u64, code: &str) {
        let answer = self.answer(entry);
        assert_eq!(get(&answer, "refused.code"), &text(code), "entry {entry}: {}", answer.canonical());
        assert!(!get(&answer, "refused.message").as_str().unwrap().is_empty());
        assert_eq!(get(&answer, "value"), &Value::Null);
    }

    #[track_caller]
    fn all_agree(&mut self, entries: &[u64]) {
        for &entry in entries {
            self.agrees(entry);
        }
    }

    /// Whether the answer of `entry` is what its states say, and how many pieces it has.
    #[track_caller]
    fn agrees(&mut self, entry: u64) -> usize {
        let answer = self.answer(entry);
        assert_eq!(get(&answer, "refused"), &Value::Null, "entry {entry}: {}", answer.canonical());
        let [before, after] = &self.steps[&entry];
        let (before, after) = (stands(before), stands(after));
        let moved: Vec<usize> = (0..PIECES).filter(|&piece| before[piece] != after[piece]).collect();
        let value = get(&answer, "value");
        assert_eq!(value.as_object().unwrap().len(), 5);
        let now = self.solve.layer.snapshot();
        if self.solve.layer.revision().mode == c600_command::layer::JUMBLE_ON_MODE {
            assert_eq!(get(value, "stands"), &Value::Null, "with Jumble on a piece may stand on no place");
        } else {
            let (now, of) = (stands(now), model().0.slot_positions());
            let mut places: Vec<usize> = moved.iter().map(|&piece| of[now[piece][0]] as usize).collect();
            places.sort_unstable();
            assert!(pieces(get(value, "stands").as_str().unwrap()) == places, "where the pieces of entry {entry} are");
        }
        assert_eq!(get(value, "entry"), &number(entry));
        assert!(pieces(get(value, "mask").as_str().unwrap()) == moved, "the mask of entry {entry}");
        assert_eq!(get(value, "count"), &number(moved.len() as u64));
        let mut orbits = BTreeMap::<i32, u64>::new();
        moved.iter().for_each(|&piece| *orbits.entry(model().0.position_orbits()[piece]).or_default() += 1);
        let row = |(orbit, count): (&i32, &u64)| list([Value::Int((*orbit).into()), number(*count)]);
        assert_eq!(get(value, "orbits"), &list(orbits.iter().map(row)));
        assert_eq!(orbits.values().sum::<u64>(), moved.len() as u64);
        moved.len()
    }

    fn end(self) {
        let Told { solve, source, moved, .. } = self;
        drop((source, moved));
        solve.end();
    }
}

fn request(entry: u64) -> Value {
    json::object([("read", text("history.moved")), ("entry", number(entry))])
}

/// Where each sticker of each piece is, the piece by its home.
fn stands(state: &Snapshot) -> Vec<Vec<usize>> {
    let mut now = vec![0; SLOTS];
    state.labels().iter().enumerate().for_each(|(slot, &sticker)| now[sticker as usize] = slot);
    let of = |piece: usize| model().0.home_slots(piece).unwrap().iter().map(|&home| now[home as usize]).collect();
    (0..PIECES).map(of).collect()
}

/// The pieces of a mask as it is written in an answer.
fn pieces(mask: &str) -> Vec<usize> {
    assert_eq!(mask.len(), PIECES.div_ceil(8).div_ceil(3) * 4);
    let digit = |byte: u8| match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("{byte} is no digit"),
    };
    // The first digit of a byte's bits is the highest.
    let plain = mask.trim_end_matches('=').bytes().map(digit);
    let bits: Vec<bool> = plain.flat_map(|digit| (0..6).rev().map(move |bit| digit >> bit & 1 == 1)).collect();
    (0..PIECES).filter(|piece| bits[piece / 8 * 8 + 7 - piece % 8]).collect()
}

/// Never 1 and 2: the steps of two lines, when they were made and after everything that the solver did later.
#[test]
fn a_mask_has_the_pieces_that_its_step_moved() {
    let mut told = Told::new("moved-steps");
    let first = told.commit(&[2]);
    let turned = told.agrees(first);
    assert!(turned > 0);
    let first_answer = told.answer(first);
    // Not from home any more: a piece has another number than the place from which the step takes it.
    let word = told.commit(&[4, 2, -6, 1]);
    let none = told.commit(&[1, 1]);
    let same = told.commit(&[2, 4, -2, -4]);
    let [before, after] = &told.steps[&same];
    let (before, after) = (stands(before), stands(after));
    let place = |slots: &[usize]| model().0.slot_positions()[slots[0]];
    let in_place = |piece: &usize| before[*piece] != after[*piece] && place(&before[*piece]) == place(&after[*piece]);
    assert!((0..PIECES).any(|piece| in_place(&piece)), "a piece that is only turned in its place");
    assert!(told.agrees(word) > turned);
    assert_eq!(told.agrees(none), 0, "the pieces are back where they were");
    told.agrees(same);

    let back = told.step(Direction::Undo);
    told.step(Direction::Undo);
    let again = told.step(Direction::Redo);
    let last = told.commit(&[7, 9]);
    let all = [first, word, none, same, last];
    told.all_agree(&all);
    assert_eq!(get(&told.answer(first), "value.mask"), get(&first_answer, "value.mask"));
    assert_ne!(
        get(&told.answer(first), "value.stands"),
        get(&first_answer, "value.stands"),
        "they are elsewhere by now"
    );
    // Nor is there an entry of a step back, of one that is still to come, or of the start.
    for entry in [0, back, again, last + 1] {
        told.refused(entry, REVISION_GONE);
    }

    // Another line, and a return to the first one.
    let open = json::object([("at", number(first)), ("name", text("other corner"))]);
    let opened = told.run("session.branch.open", open);
    let other = told.commit(&[11, 3]);
    let went =
        told.run("session.branch.select", json::object([("head", number(last)), ("confirm", Value::Bool(true))]));
    let all = [first, word, none, same, last, opened, other, went];
    // More of them than are kept.
    for _ in 0..2 {
        told.all_agree(&all);
    }
    assert!(told.agrees(opened) > 0 && told.agrees(went) > 0, "to go to another step moves pieces");

    // A new thread knows no state, and begins at the head or at the start.
    told.moved = Moved::default();
    told.all_agree(&all);
    told.end();
}

/// Never 3: an act of the desk and a switch of Jumble moved nothing, and turns with Jumble on are refused. The steps before
/// and after such a time have their answers.
#[test]
fn a_time_with_jumble_on_has_no_mask() {
    let mut told = Told::new("moved-jumble");
    let first = told.commit(&[2, 4]);
    let orbits = json::object([("orbits", letters(&[0])), ("confirm", Value::Bool(true))]);
    let desk = told.run("protection.orbit.set", orbits);
    let none = json::object([("orbits", letters(&[])), ("confirm", Value::Bool(true))]);
    told.run("protection.orbit.set", none);
    assert_eq!(told.agrees(desk), 0);
    let on = told.cross("jumble.on");
    assert_eq!(told.agrees(on), 0);
    let turn = told.turn(1);
    told.refused(turn, RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    assert!(told.agrees(first) > 0, "while Jumble is on");
    told.step(Direction::Undo);
    let turns = [told.turn(1), told.turn(1)];
    let off = told.cross("jumble.off");
    assert_eq!(told.answer(off).get("refused"), Some(&Value::Null));
    let last = told.commit(&[6]);
    for turn in turns {
        told.refused(turn, RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    }
    told.agrees(first);
    assert!(told.agrees(last) > 0);
    // Over that time, and into it.
    let select = |to: u64| json::object([("head", number(to)), ("confirm", Value::Bool(true))]);
    let over = told.run("session.branch.select", select(first));
    told.agrees(over);
    let into = told.run("session.branch.select", select(turns[0]));
    told.refused(into, RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    let out = told.run("session.branch.select", select(last));
    told.refused(out, RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    told.agrees(last);

    // The layer keeps the states of sixteen such times, and then no turns lead to the step after the first one.
    for _ in 0..16 {
        told.cross("jumble.on");
        told.turn(1);
        told.turn(1);
        told.cross("jumble.off");
    }
    told.agrees(last);
    told.moved = Moved::default();
    told.refused(last, REVISION_GONE);
    told.agrees(first);
    told.end();
}

/// Never 4, and never 3 for a request of another form. Somebody else has the journal until the answers were given.
#[test]
fn an_answer_about_a_step_does_not_wait_for_the_journal() {
    let mut told = Told::new("moved-held");
    let steps = [told.commit(&[2]), told.commit(&[4])];
    let ((holds, held), (go_on, waits)) = (channel(), channel::<()>());
    let journal = told.source.journal.clone();
    let holder = std::thread::spawn(move || {
        let hold = |_: &c600_command::Actions| {
            holds.send(()).unwrap();
            waits.recv_timeout(NEVER).is_ok()
        };
        journal.read_transactions(hold).unwrap()
    });
    held.recv_timeout(NEVER).unwrap();
    for _ in 0..50 {
        for entry in steps {
            assert_eq!(get(&told.once(entry), "value.pending"), &Value::Bool(true));
        }
    }
    go_on.send(()).unwrap();
    assert!(holder.join().unwrap(), "an answer waited until the journal was free");
    told.all_agree(&steps);

    let form = |entry: Value| json::object([("read", text("history.moved")), ("entry", entry)]);
    let more = json::object([("read", text("history.moved")), ("entry", number(1)), ("at", Value::Null)]);
    for wrong in [form(Value::Null), form(Value::Int(-1)), form(text("1")), bare("history.moved"), more] {
        assert_eq!(get(&told.asked(&wrong), "refused.code"), &text(ARGUMENT_FORM), "{}", wrong.canonical());
    }
    told.end();

    // A session without a journal has nothing that a thread could read.
    let mut solve = Solve::new();
    solve.commit(&[2]);
    solve.refused(&request(1), ENGINE_LOST);
}
