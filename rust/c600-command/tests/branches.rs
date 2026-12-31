//! P3-H: the solve as a tree of lines (ADR-D01.15, .16): lines, heads and counts against a plain model, the pages of the
//! reading and the way to a step. The tree is numbers only, so no kernel is loaded here.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::tree::{Act, Goal, Place, Ref, Said, SolveTree, Stretch, Way, LONGEST};
use c600_kernel::json::{self, Value};

fn at(record: &str, version: u64) -> Ref {
    Ref { record: record.to_owned(), version }
}

fn said(line: u64, version: u64, name: &str, dropped: bool) -> Said {
    let name = (!name.is_empty()).then(|| name.to_owned());
    Said { record: at(&format!("branch/{line}"), version), name, dropped }
}

fn goal(n: u64, name: &str, from: u64, to: Option<u64>) -> Goal {
    Goal { record: at(&format!("goal/{n}"), 1), name: name.to_owned(), done: None, from, to }
}

fn stretch(n: u64, name: &str, line: u64, first: u64, last: u64) -> Stretch {
    let name = (!name.is_empty()).then(|| name.to_owned());
    Stretch { record: at(&format!("stretch/{n}"), 1), name, line, first, last }
}

fn read(text: &str) -> Value {
    json::parse(text.as_bytes()).expect("the test's JSON")
}

fn get<'v>(value: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(value, |value, key| match key.parse::<usize>() {
        Ok(at) => &value.as_array().expect(path)[at],
        Err(_) => value.get(key).unwrap_or_else(|| panic!("no `{path}` in {}", value.canonical())),
    })
}

fn whole(tree: &SolveTree, goals: &[Goal], stretches: &[Stretch]) -> Value {
    tree.page(goals, stretches, 0, 500)
}

/// Undoes the acts `orders`, the newest first, as the actions from `by` on.
fn back(tree: &mut SolveTree, by: u64, orders: impl IntoIterator<Item = u64>) {
    orders.into_iter().zip(by..).for_each(|(order, by)| tree.undone(by, order));
}

/// The acts of the brief's example: line 0 to the step 117, 21 numbers back, and a line that a turn opened at 118. The
/// solver then took line 0 again. A real journal gives each step back a number of its own; the tree needs only that
/// numbers rise.
fn the_briefs_solve() -> (SolveTree, Vec<Goal>, Vec<Stretch>) {
    let mut tree = SolveTree::new();
    (1..=90).for_each(|order| tree.make(order, 0, Act::Turns(1)));
    let steps: Vec<u64> = (91..=96).chain(104..=117).collect();
    for &order in &steps {
        let turns = if order == 104 { 6 } else { 5 - u64::from(order == 91) };
        tree.make(order, 0, Act::Turns(turns));
    }
    back(&mut tree, 117, (104..=117).rev());
    // Eight steps of 40 turns in the goal, then 23 of 172.
    let later: Vec<u64> = (118..=125).chain(132..=153).chain([164]).collect();
    for (n, &order) in later.iter().enumerate() {
        tree.make(order, 0, Act::Turns(if n < 8 { 5 } else { 7 + u64::from(n >= 20) }));
    }
    tree.take(0).unwrap();
    tree.say(118, said(118, 1, "other corner", false));
    let mut first_ring = goal(3, "first ring", 90, Some(131));
    first_ring.record.version = 2;
    (tree, vec![first_ring], vec![stretch(2, "cycle a", 0, 104, 110)])
}

#[test]
fn a_solve_begins_as_one_line() {
    let tree = SolveTree::new();
    let told = r#"{"lines":[{"line":0,"leaves":null,"branch":null,"name":null,"head":0,"steps":0,"turns":0,"dropped":false}],
        "goals":[],"stretches":[],"current":{"line":0,"step":0},"stands":0,"next":null}"#;
    assert_eq!(whole(&tree, &[], &[]), read(told));
}

#[test]
fn the_reading_has_the_form_of_the_brief() {
    let (tree, goals, stretches) = the_briefs_solve();
    let told = whole(&tree, &goals, &stretches);
    let line = r#"{"line":118,"leaves":{"line":0,"after":96},"branch":{"record":"branch/118","version":1},
        "name":"other corner","head":164,"steps":31,"turns":212,"dropped":false}"#;
    assert_eq!(*get(&told, "lines.1"), read(line));
    let ring = r#"{"goal":{"record":"goal/3","version":2},"name":"first ring","done":null,"from":90,"to":131,"undo":null,
        "later":132,"on":[{"line":0,"first":91,"last":117,"steps":20,"turns":100},
        {"line":118,"first":118,"last":125,"steps":8,"turns":40}]}"#;
    assert_eq!(*get(&told, "goals.0"), read(ring));
    let cycle = r#"{"stretch":{"record":"stretch/2","version":1},"name":"cycle a","line":0,"first":104,"last":110,
        "turns":36}"#;
    assert_eq!(*get(&told, "stretches.0"), read(cycle));
    assert_eq!(*get(&told, "current"), read(r#"{"line":118,"step":164}"#));
    assert_eq!((get(&told, "stands"), get(&told, "next")), (&Value::Int(0), &Value::Null));
    assert_eq!(tree.goals(&goals), json::object([("goals", get(&told, "goals").clone())]));

    let way = r#"{"back":31,"forward":14,"turns":283,"crossings":0,"held":[],"possible":true,"why":null}"#;
    assert_eq!(tree.way_answer(117, vec![], None), Some(read(way)));
}

#[test]
fn a_goal_is_undone_as_a_whole_only_while_nothing_follows_it() {
    let row = |tree: &SolveTree, goal: &Goal| {
        let told = whole(tree, std::slice::from_ref(goal), &[]);
        (get(&told, "goals.0.undo").as_i64(), get(&told, "goals.0.later").as_i64())
    };
    let mut tree = SolveTree::new();
    [1, 2].into_iter().for_each(|order| tree.make(order, 0, Act::Turns(1)));
    let ring = goal(1, "ring", 2, Some(5));
    assert_eq!(row(&tree, &ring), (None, None), "a goal without a step here");
    // A crossing made for the goal is one of its acts.
    [(3, Act::Turns(2)), (4, Act::Crossing), (5, Act::Turns(1))].into_iter().for_each(|(n, act)| tree.make(n, 0, act));
    assert_eq!(row(&tree, &ring), (Some(2), None));
    tree.undone(6, 5);
    assert_eq!(row(&tree, &ring), (Some(2), None), "some of its steps are undone already");
    tree.redone(7, 5);
    tree.make(8, 0, Act::Turns(1));
    assert_eq!(row(&tree, &ring), (None, Some(8)));
    tree.undone(9, 8);
    assert_eq!(row(&tree, &ring), (Some(2), None));
    // On a trial after the goal its steps are not the last act, and neither are they after a return into it.
    tree.make(10, 0, Act::Open { at: 5 });
    assert_eq!(row(&tree, &ring), (None, Some(10)));
    tree.undone(11, 10);
    tree.make(12, 0, Act::Go { to: 3 });
    assert_eq!(row(&tree, &ring), (None, Some(12)));
    tree.make(13, 0, Act::Turns(4));
    assert_eq!(row(&tree, &ring), (None, Some(13)));
    let after = goal(2, "after", 12, None);
    assert_eq!(row(&tree, &after), (Some(12), None), "back to where the return led");
}

#[test]
fn a_partial_undo_takes_the_place_of_its_step_and_opens_no_line() {
    let mut tree = SolveTree::new();
    tree.make(1, 0, Act::Turns(3));
    tree.make(2, 0, Act::Turns(12));
    tree.make(3, 0, Act::Kept { of: 2, turns: 5 });
    tree.make(4, 0, Act::Kept { of: 2, turns: 4 });
    let goals = [goal(1, "word", 1, Some(2)), goal(2, "next", 2, None)];
    let told = whole(&tree, &goals, &[]);
    assert_eq!(get(&told, "lines").as_array().unwrap().len(), 1);
    assert_eq!((get(&told, "lines.0.head"), get(&told, "lines.0.steps")), (&Value::Int(4), &Value::Int(2)));
    assert_eq!(*get(&told, "lines.0.turns"), Value::Int(7));
    // The turns that stay belong to the goal in which they were made, and going back in them is an act of the next.
    assert_eq!(*get(&told, "goals.0.on"), read(r#"[{"line":0,"first":4,"last":4,"steps":1,"turns":4}]"#));
    assert_eq!((get(&told, "goals.0.undo"), get(&told, "goals.0.later")), (&Value::Null, &Value::Int(3)));
    assert_eq!(*get(&told, "goals.1.on"), Value::Array(vec![]));
    assert_eq!([2, 3, 4].map(|step| tree.holder(step)), [Some(0); 3], "the line holds all three");
    assert_eq!(tree.way(2), Some(Way { back: 1, forward: 1, turns: 16, crossings: 0 }));
    // All its turns taken back: it is no step any more.
    tree.make(5, 0, Act::Kept { of: 2, turns: 0 });
    let told = whole(&tree, &goals, &[]);
    assert_eq!((get(&told, "lines.0.head"), get(&told, "lines.0.steps")), (&Value::Int(5), &Value::Int(1)));
    assert_eq!(*get(&told, "goals.0.on"), Value::Array(vec![]));
    tree.make(6, 0, Act::Turns(1));
    assert_eq!(tree.holder(6), Some(0));
    // Inside a step that others follow, it leaves them.
    [(7, 6), (8, 5), (9, 4), (10, 3), (11, 2)].into_iter().for_each(|(by, order)| tree.undone(by, order));
    assert_eq!(tree.current(), Place { line: 0, step: 1 });
    tree.redone(12, 2);
    tree.make(13, 0, Act::Kept { of: 2, turns: 9 });
    assert_eq!(*get(&whole(&tree, &[], &[]), "lines.1.leaves"), read(r#"{"line":0,"after":1}"#));
    assert_eq!((tree.current(), tree.stands()), (Place { line: 13, step: 13 }, 13));
}

#[test]
fn a_solve_shows_its_own_lines_and_an_undo_past_its_beginning_the_older_ones() {
    let mut tree = SolveTree::new();
    tree.make(1, 0, Act::Turns(1));
    tree.make(2, 2, Act::Given(1000));
    let first = r#"{"line":2,"leaves":null,"branch":null,"name":null,"head":2,"steps":0,"turns":0,"dropped":false}"#;
    assert_eq!(*get(&whole(&tree, &[], &[]), "lines"), Value::Array(vec![read(first)]));
    tree.make(3, 2, Act::Turns(4));
    let goals = [goal(1, "old", 0, Some(1)), goal(2, "new", 2, None)];
    let names = |tree: &SolveTree| {
        let told = whole(tree, &goals, &[stretch(1, "s", 0, 1, 1), stretch(2, "t", 2, 3, 3)]);
        let named = |list: &str| -> Vec<String> {
            get(&told, list).as_array().unwrap().iter().map(|row| get(row, "name").canonical()).collect()
        };
        (get(&told, "stands").as_i64().unwrap(), named("goals"), named("stretches"))
    };
    let told = |goal: &str, stretch: &str| (vec![format!("\"{goal}\"")], vec![format!("\"{stretch}\"")]);
    let ((new, new_s), (old, old_s)) = (told("new", "t"), told("old", "s"));
    assert_eq!(names(&tree), (2, new.clone(), new_s.clone()));
    let other = tree.way_answer(1, vec![], None).unwrap();
    assert_eq!(*get(&other, "possible"), Value::Bool(false), "a step of another solve");
    tree.undone(4, 3);
    tree.undone(5, 2);
    assert_eq!((tree.current(), names(&tree)), (Place { line: 0, step: 1 }, (0, old, old_s)));
    tree.redone(6, 2);
    assert_eq!((tree.current(), names(&tree)), (Place { line: 2, step: 2 }, (2, new, new_s)));
    // A scramble taken back in part leaves the solve mixed, and taken back whole leaves it. The step 3 follows it, so it
    // begins another line, which leaves none of this solve.
    tree.make(7, 2, Act::Kept { of: 2, turns: 10 });
    assert_eq!((tree.current(), tree.stands()), (Place { line: 7, step: 7 }, 7));
    let told = whole(&tree, &[], &[]);
    assert_eq!((get(&told, "lines.1.leaves"), get(&told, "lines.1.turns")), (&Value::Null, &Value::Int(0)));
    assert_eq!(tree.way(3), Some(Way { back: 1, forward: 2, turns: 1014, crossings: 0 }));
    tree.make(8, 0, Act::Kept { of: 2, turns: 0 });
    assert_eq!((tree.current(), tree.stands()), (Place { line: 0, step: 8 }, 0));
    assert_eq!(get(&whole(&tree, &[], &[]), "lines").as_array().unwrap().len(), 1);
    tree.undone(9, 8);
    assert_eq!((tree.current(), tree.stands()), (Place { line: 7, step: 7 }, 7), "and back into it");
    // Where nothing follows it, the line goes on.
    tree.make(10, 10, Act::Given(1000));
    tree.make(11, 10, Act::Kept { of: 10, turns: 1 });
    tree.make(12, 10, Act::Turns(2));
    let told = whole(&tree, &[], &[]);
    assert_eq!(get(&told, "lines").as_array().unwrap().len(), 1);
    assert_eq!((get(&told, "lines.0.line"), get(&told, "lines.0.turns")), (&Value::Int(10), &Value::Int(2)));
}

#[test]
fn going_somewhere_keeps_the_line_that_leads_there() {
    let mut tree = SolveTree::new();
    (1..=9).for_each(|order| tree.make(order, 0, Act::Turns(1)));
    back(&mut tree, 10, (5..=9).rev());
    tree.make(15, 0, Act::Turns(1));
    assert_eq!((tree.current(), tree.stands()), (Place { line: 15, step: 15 }, 15), "a turn after steps back");
    tree.make(16, 0, Act::Open { at: 2 });
    tree.make(17, 0, Act::Turns(1));
    assert_eq!((tree.current(), tree.stands()), (Place { line: 16, step: 17 }, 15), "a trial stands only once taken");
    let went = |tree: &SolveTree, to| tree.going(to).map(|place| place.line);
    assert_eq!(went(&tree, 1), Ok(16), "on the trial's own way");
    assert_eq!(went(&tree, 4), Ok(15), "not there, but on the way of the line that stands");
    assert_eq!(went(&tree, 9), Ok(0), "on neither");
    // A turn from the trial's way leaves the trial, so the line that stands does not change.
    tree.make(18, 0, Act::Go { to: 1 });
    tree.make(19, 0, Act::Turns(1));
    assert_eq!((tree.current(), tree.stands()), (Place { line: 19, step: 19 }, 15));
    assert_eq!(*get(&whole(&tree, &[], &[]), "lines.3.leaves"), read(r#"{"line":0,"after":1}"#));
    tree.undone(20, 19);
    tree.undone(21, 18);
    assert_eq!(tree.current(), Place { line: 16, step: 17 }, "back to where the solver stood");

    // Neither of the two can be dropped. A dropped line is nowhere to go to, but the steps that it shares are.
    assert!(tree.keeps(16).is_some() && tree.keeps(15).is_some() && tree.keeps(0).is_none());
    tree.say(0, said(0, 1, "", true));
    assert!(went(&tree, 9).is_err() && tree.take(0).is_err());
    assert_eq!((went(&tree, 4), went(&tree, 2)), (Ok(15), Ok(16)));
    let why = tree.way_answer(9, vec![], None).unwrap();
    assert_eq!((get(&why, "possible"), get(&why, "back")), (&Value::Bool(false), &Value::Int(1)));
    assert_eq!(*get(&whole(&tree, &[], &[]), "lines.0.dropped"), Value::Bool(true), "it is listed all the same");
    tree.take(16).unwrap();
    assert_eq!(tree.stands(), 16);
}

#[test]
fn the_way_says_why_it_cannot_be_gone() {
    let mut tree = SolveTree::new();
    tree.make(1, 0, Act::Turns(LONGEST));
    tree.make(2, 0, Act::Crossing);
    tree.make(3, 0, Act::Turns(2));
    let asked = |tree: &SolveTree, to, held: Vec<Value>, barred| {
        let told = tree.way_answer(to, held, barred).expect("a step");
        let why = get(&told, "why").as_str().map(str::to_owned);
        assert_eq!(*get(&told, "possible"), Value::Bool(why.is_none()));
        (get(&told, "turns").as_i64().unwrap(), get(&told, "crossings").as_i64().unwrap(), why)
    };
    assert_eq!(asked(&tree, 1, vec![], None), (2, 1, None));
    assert!(asked(&tree, 3, vec![], None).2.is_some(), "the solver is there");
    let (turns, _, why) = asked(&tree, 0, vec![], None);
    assert_eq!(turns as u64, LONGEST + 2);
    assert!(why.unwrap().contains("3000002 turns"));
    assert_eq!(asked(&tree, 1, vec![], Some("No.")).2.as_deref(), Some("No."));
    let held = read(r#"{"layer":null,"orbit":3}"#);
    assert!(asked(&tree, 1, vec![held.clone()], None).2.is_some());
    let told = tree.way_answer(1, vec![held.clone()], None).unwrap();
    assert_eq!(*get(&told, "held"), Value::Array(vec![held]));
    assert_eq!((tree.way(99), tree.way_answer(99, vec![], None)), (None, None), "no such step");
}

// ----- against a plain model

/// A small fixed generator (SplitMix64), so that a failure names its seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }

    fn of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }
}

/// A step of the model with its whole way written out.
struct Written {
    way: Vec<u64>,
    turns: u64,
    crossing: bool,
    /// The step whose turns these are: itself, or the one that a partial undo went back in.
    of: u64,
    line: u64,
}

/// A line of the model with its whole way written out.
struct Row {
    leaves: Option<(u64, u64)>,
    way: Vec<u64>,
}

#[derive(Clone, Copy)]
struct Done {
    order: u64,
    before: Place,
    after: Place,
    /// Whether it took the solver to another line by itself, so that its undo leads back to the older one.
    moved: bool,
}

/// One solve kept as plainly as possible: every way is a list, and everything is searched for.
struct Model {
    clock: u64,
    steps: BTreeMap<u64, Written>,
    lines: BTreeMap<u64, Row>,
    place: Place,
    stands: u64,
    dropped: BTreeSet<u64>,
    said: BTreeMap<u64, Said>,
    undo: Vec<Done>,
    redo: Vec<Done>,
    goals: Vec<Goal>,
    stretches: Vec<Stretch>,
}

impl Model {
    fn new() -> Model {
        let start = Written { way: vec![0], turns: 0, crossing: false, of: 0, line: 0 };
        Model {
            clock: 0,
            steps: BTreeMap::from([(0, start)]),
            lines: BTreeMap::from([(0, Row { leaves: None, way: vec![0] })]),
            place: Place { line: 0, step: 0 },
            stands: 0,
            dropped: BTreeSet::new(),
            said: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            goals: Vec::new(),
            stretches: Vec::new(),
        }
    }

    fn done(&mut self, order: u64, before: Place, moved: bool) {
        self.undo.push(Done { order, before, after: self.place, moved });
        self.redo.clear();
    }

    /// A step made where the solver is, or in the place of the step there.
    fn step(&mut self, order: u64, turns: u64, crossing: bool, of: Option<u64>) {
        let before = self.place;
        let mut way = self.steps[&before.step].way.clone();
        if of.is_some() {
            way.pop();
        }
        let after = *way.last().unwrap();
        way.push(order);
        let line = if self.lines[&before.line].way.last() == Some(&before.step) {
            before.line
        } else {
            self.lines.insert(order, Row { leaves: Some((self.steps[&after].line, after)), way: vec![] });
            if self.stands == before.line {
                self.stands = order;
            }
            order
        };
        self.lines.get_mut(&line).unwrap().way = way.clone();
        self.steps.insert(order, Written { way, turns, crossing, of: of.unwrap_or(order), line });
        self.place = Place { line, step: order };
        self.done(order, before, false);
    }

    fn open(&mut self, order: u64, at: u64) {
        let before = self.place;
        let mut way = self.steps[&at].way.clone();
        way.push(order);
        self.lines.insert(order, Row { leaves: Some((self.steps[&at].line, at)), way: way.clone() });
        self.steps.insert(order, Written { way, turns: 0, crossing: false, of: order, line: order });
        self.place = Place { line: order, step: order };
        self.done(order, before, true);
    }

    fn going(&self, to: u64) -> Option<Place> {
        let has = |line: &u64| self.lines[line].way.contains(&to);
        let first = [self.place.line, self.stands].into_iter().find(|line| has(line));
        let own = Some(self.steps[&to].line).filter(|line| !self.dropped.contains(line));
        let other = || self.lines.keys().copied().find(|line| has(line) && !self.dropped.contains(line));
        first.or(own).or_else(other).map(|line| Place { line, step: to })
    }

    fn go(&mut self, order: u64, to: Place) {
        let before = self.place;
        self.place = to;
        self.done(order, before, true);
    }

    fn back(&mut self) -> Option<u64> {
        let done = self.undo.pop()?;
        let line = if done.moved { done.before.line } else { self.place.line };
        self.place = Place { line, step: done.before.step };
        self.redo.push(done);
        Some(done.order)
    }

    fn forward(&mut self) -> Option<u64> {
        let done = self.redo.pop()?;
        let line = if done.moved { done.after.line } else { self.place.line };
        self.place = Place { line, step: done.after.step };
        self.undo.push(done);
        Some(done.order)
    }

    fn counts(&self, steps: &[u64]) -> (u64, u64) {
        let turns = steps.iter().map(|step| self.steps[step].turns).filter(|turns| *turns > 0);
        turns.fold((0, 0), |(steps, sum), turns| (steps + 1, sum + turns))
    }

    /// The steps that a line has of its own on its way.
    fn own(&self, line: u64) -> Vec<u64> {
        let row = &self.lines[&line];
        let from = row.leaves.map_or(0, |(_, after)| 1 + row.way.iter().position(|step| *step == after).unwrap());
        row.way[from..].to_vec()
    }

    fn way(&self, to: u64) -> Way {
        let (from, to) = (&self.steps[&self.place.step].way, &self.steps[&to].way);
        let shared = from.iter().zip(to).take_while(|(one, other)| one == other).count();
        let (back, forward) = (self.counts(&from[shared..]), self.counts(&to[shared..]));
        let crossings = from[shared..].iter().chain(&to[shared..]).filter(|step| self.steps[step].crossing).count();
        Way { back: back.0, forward: forward.0, turns: back.1 + forward.1, crossings: crossings as u64 }
    }

    fn goal(&self, goal: &Goal) -> Value {
        let number = |n: u64| Value::Int(n as i64);
        let within = |n: u64| n > goal.from && goal.to.is_none_or(|to| n <= to);
        let member = |step: &u64| within(self.steps[step].of) && *step != 0;
        let mut on = Vec::new();
        for line in self.lines.keys() {
            let mine: Vec<u64> = self.own(*line).into_iter().filter(member).collect();
            let mine: Vec<u64> = mine.into_iter().filter(|step| self.steps[step].turns > 0).collect();
            let (steps, turns) = self.counts(&mine);
            if let (Some(first), Some(last)) = (mine.first(), mine.last()) {
                let row = [("line", *line), ("first", *first), ("last", *last), ("steps", steps), ("turns", turns)];
                on.push(json::object(row.map(|(name, n)| (name, number(n)))));
            }
        }
        let opened = |step: &u64| self.lines[&self.steps[step].line].way.first() != Some(step) && self.is_open(*step);
        let way = &self.steps[&self.place.step].way;
        let mine: Vec<usize> = (0..way.len()).filter(|n| member(&way[*n]) && !opened(&way[*n])).collect();
        let (mut undo, mut later) = (Value::Null, Value::Null);
        if let (Some(first), Some(last)) = (mine.first(), mine.last()) {
            let begins = self.undo.iter().position(|done| done.order == self.steps[&way[*first]].of);
            let whole = begins.filter(|at| self.undo[*at..].iter().all(|done| within(done.order)));
            let next = || {
                let on_way = way[last + 1..].iter().copied().find(|step| !within(self.steps[step].of));
                let after = |outside: bool| {
                    let mut acts = self.undo.iter().map(|done| done.order);
                    acts.find(|order| if outside { *order > goal.from && !within(*order) } else { *order > way[*last] })
                };
                on_way.or_else(|| after(true)).or_else(|| after(false))
            };
            match whole {
                Some(0) => undo = number(0),
                Some(at) => undo = number(self.undo[at - 1].order),
                None => later = next().map_or(Value::Null, number),
            }
        }
        json::object([
            ("goal", reference(&goal.record)),
            ("name", Value::String(goal.name.clone())),
            ("done", Value::Null),
            ("from", number(goal.from)),
            ("to", goal.to.map_or(Value::Null, number)),
            ("undo", undo),
            ("later", later),
            ("on", Value::Array(on)),
        ])
    }

    fn is_open(&self, step: u64) -> bool {
        let written = &self.steps[&step];
        step != 0 && written.turns == 0 && !written.crossing && written.of == step
    }

    /// Every row with the action at which it begins, in the order of a page.
    fn rows(&self) -> Vec<(u64, &'static str, Value)> {
        let number = |n: u64| Value::Int(n as i64);
        let mut rows = Vec::new();
        for (line, row) in &self.lines {
            let ((steps, turns), said) = (self.counts(&self.own(*line)), self.said.get(line));
            let leaves = |(line, after)| json::object([("line", number(line)), ("after", number(after))]);
            let name = said.and_then(|said| said.name.clone());
            let row = json::object([
                ("line", number(*line)),
                ("leaves", row.leaves.map_or(Value::Null, leaves)),
                ("branch", said.map_or(Value::Null, |said| reference(&said.record))),
                ("name", name.map_or(Value::Null, Value::String)),
                ("head", number(*row.way.last().unwrap())),
                ("steps", number(steps)),
                ("turns", number(turns)),
                ("dropped", Value::Bool(self.dropped.contains(line))),
            ]);
            rows.push((*line, "lines", row));
        }
        rows.extend(self.goals.iter().map(|goal| (goal.from, "goals", self.goal(goal))));
        for stretch in &self.stretches {
            let way = &self.steps[&stretch.last].way;
            let from = way.iter().position(|step| *step == stretch.first).unwrap();
            let row = json::object([
                ("stretch", reference(&stretch.record)),
                ("name", stretch.name.clone().map_or(Value::Null, Value::String)),
                ("line", number(stretch.line)),
                ("first", number(stretch.first)),
                ("last", number(stretch.last)),
                ("turns", number(self.counts(&way[from..]).1)),
            ]);
            rows.push((stretch.first, "stretches", row));
        }
        rows.sort_by_key(|(begins, ..)| *begins);
        rows
    }
}

fn reference(at: &Ref) -> Value {
    json::object([("record", Value::String(at.record.clone())), ("version", Value::Int(at.version as i64))])
}

/// Reads all pages of `limit` rows and checks each against the model's rows.
fn pages_are(tree: &SolveTree, model: &Model, limit: usize) {
    let (rows, mut from, mut at) = (model.rows(), 0, 0);
    loop {
        let page = tree.page(&model.goals, &model.stretches, from, limit);
        let place = json::object([
            ("line", Value::Int(model.place.line as i64)),
            ("step", Value::Int(model.place.step as i64)),
        ]);
        assert_eq!((get(&page, "current"), get(&page, "stands")), (&place, &Value::Int(model.stands as i64)));
        // As many whole groups as the limit holds, and one at least.
        let mut end = at;
        while end < rows.len() {
            let group = rows[end..].iter().take_while(|row| row.0 == rows[end].0).count();
            if end > at && end + group - at > limit {
                break;
            }
            end += group;
        }
        for list in ["lines", "goals", "stretches"] {
            let told: Vec<Value> = rows[at..end].iter().filter(|row| row.1 == list).map(|row| row.2.clone()).collect();
            assert_eq!(*get(&page, list), Value::Array(told), "{list} from {from}, up to {limit}");
        }
        at = end;
        match get(&page, "next").as_i64() {
            Some(next) => {
                assert_eq!(rows.get(at).map(|row| row.0), Some(next as u64), "the next page's beginning");
                from = next as u64;
            }
            None => return assert_eq!(at, rows.len(), "the last page ends the list"),
        }
    }
}

/// How often each kind of act was made, so that the test says when it stopped trying one.
type Made = BTreeMap<&'static str, usize>;

fn act(dice: &mut Dice, tree: &mut SolveTree, model: &mut Model, made: &mut Made) {
    let order = model.clock + 1;
    let steps: Vec<u64> = model.steps.keys().copied().collect();
    let lines: Vec<u64> = model.lines.keys().copied().collect();
    let line = dice.of(&lines);
    let name = match dice.below(100) {
        0..=34 => {
            let turns = 1 + dice.below(6);
            model.step(order, turns, false, None);
            tree.make(order, 0, Act::Turns(turns));
            "turn"
        }
        35..=59 => {
            let Some(undone) = model.back() else { return };
            tree.undone(order, undone);
            "back"
        }
        60..=69 => {
            let Some(redone) = model.forward() else { return };
            tree.redone(order, redone);
            "forward"
        }
        70..=73 => {
            model.step(order, 0, true, None);
            tree.make(order, 0, Act::Crossing);
            "crossing"
        }
        74..=78 => {
            let here = &model.steps[&model.place.step];
            if here.turns == 0 {
                return;
            }
            let (of, turns) = (here.of, dice.below(here.turns));
            model.step(order, turns, false, Some(of));
            tree.make(order, 0, Act::Kept { of, turns });
            "part"
        }
        79..=82 => {
            let at = dice.of(&steps);
            model.open(order, at);
            tree.make(order, 0, Act::Open { at });
            "open"
        }
        83..=87 => {
            let to = dice.of(&steps);
            let going = model.going(to);
            assert_eq!(tree.going(to).ok(), going, "going to {to}");
            let Some(place) = going else { return };
            model.go(order, place);
            tree.make(order, 0, Act::Go { to });
            "go"
        }
        88..=90 => {
            let may = !model.dropped.contains(&line);
            assert_eq!(tree.take(line).is_ok(), may, "taking {line}");
            if !may {
                return;
            }
            model.stands = line;
            "take"
        }
        91..=94 => {
            let kept = line == model.stands || line == model.place.line;
            assert_eq!(tree.keeps(line).is_some(), kept, "dropping {line}");
            let dropped = !kept && dice.below(3) > 0;
            if dropped {
                model.dropped.insert(line);
            } else {
                model.dropped.remove(&line);
            }
            let name = dice.of(&["", "a corner", "Ring \"2\""]);
            let version = model.said.get(&line).map_or(1, |said| said.record.version + 1);
            model.said.insert(line, said(line, version, name, dropped));
            tree.say(line, said(line, version, name, dropped));
            if dropped {
                "drop"
            } else {
                "name"
            }
        }
        95..=97 => {
            let open = model.goals.last().is_some_and(|goal| goal.to.is_none());
            if open {
                model.goals.last_mut().unwrap().to = Some(model.clock);
            }
            if !open || dice.below(2) == 0 {
                let n = model.goals.len() as u64 + 1;
                model.goals.push(goal(n, &format!("goal {n}"), model.clock, None));
            }
            "goal"
        }
        _ => {
            let way = &model.lines[&line].way;
            let mut ends = [dice.of(way), dice.of(way)];
            ends.sort_unstable();
            let n = model.stretches.len() as u64 + 1;
            model.stretches.push(stretch(n, "", line, ends[0], ends[1]));
            "stretch"
        }
    };
    model.clock = order;
    *made.entry(name).or_default() += 1;
}

/// 500 acts, 60 times over: after each the same place and the same line that stands as in the model, at every tenth the same
/// rows on pages of any size, and at every fiftieth the same way to every step.
#[test]
fn random_acts_leave_what_a_plain_model_has() {
    let mut made = Made::new();
    for seed in 0..60 {
        let (mut dice, mut tree, mut model) = (Dice(seed), SolveTree::new(), Model::new());
        for count in 0..500 {
            act(&mut dice, &mut tree, &mut model, &mut made);
            let now = (tree.current(), tree.stands());
            assert_eq!(now, (model.place, model.stands), "seed {seed}, act {count}");
            if count % 10 != 9 {
                continue;
            }
            pages_are(&tree, &model, 500);
            pages_are(&tree, &model, 1 + dice.below(12) as usize);
            for (step, written) in model.steps.iter().filter(|_| count % 50 == 49) {
                assert_eq!(tree.holder(*step), Some(written.line), "seed {seed}: the line of {step}");
                assert_eq!(tree.way(*step), Some(model.way(*step)), "seed {seed}: the way to {step}");
            }
        }
        let still = |line: &u64| !model.dropped.contains(line);
        assert!(still(&model.place.line) && still(&model.stands), "seed {seed}");
    }
    assert_eq!(made.len(), 12, "{made:?}");
    assert!(made.values().all(|times| *times > 200), "{made:?}");
}

/// A page of 20,000 steps on 200 lines with 200 goals and 200 stretches, for the record of what it costs.
#[test]
#[ignore = "a measurement: cargo test --release -p c600-command --test branches -- --ignored --nocapture"]
fn measure_a_page_of_a_long_solve() {
    let mut order = 0;
    let mut next = || {
        order += 1;
        order
    };
    let mut acts = Vec::new();
    // 199 times 100 steps and 40 of them back, so that 200 lines leave each other in a row, the worst to walk.
    for line in 0..200 {
        let steps: Vec<u64> = (0..100).map(|_| next()).collect();
        acts.extend(steps.iter().map(|&step| (step, None)));
        if line < 199 {
            acts.extend(steps.iter().rev().take(40).map(|&step| (next(), Some(step))));
        }
    }
    let begun = std::time::Instant::now();
    let mut tree = SolveTree::new();
    for &(order, undone) in &acts {
        match undone {
            Some(step) => tree.undone(order, step),
            None => tree.make(order, 0, Act::Turns(1 + order % 9)),
        }
    }
    let built = begun.elapsed();
    let last = acts.last().unwrap().0;
    let goals: Vec<Goal> =
        (0..200).map(|n| goal(n + 1, "a goal", n * last / 200, Some((n + 1) * last / 200))).collect();
    let stretches: Vec<Stretch> = (0..200).map(|n| stretch(n + 1, "a stretch", 0, 1 + n % 50, 60)).collect();
    let mut told = Vec::new();
    let mut time = |name: &str, read: &dyn Fn() -> usize| {
        let mut times: Vec<_> = (0..50).map(|_| (std::time::Instant::now(), read()).0.elapsed()).collect();
        times.sort_unstable();
        told.push(format!("{name}: middle {:?}, longest {:?}, {} bytes", times[25], times[49], read()));
    };
    time("the first page of 500 rows", &|| tree.page(&goals, &stretches, 0, 500).canonical().len());
    let from = get(&tree.page(&goals, &stretches, 0, 500), "next").as_i64().unwrap() as u64;
    time("the page after it", &|| tree.page(&goals, &stretches, from, 500).canonical().len());
    time("a page of 20 rows", &|| tree.page(&goals, &stretches, 0, 20).canonical().len());
    time("the goals alone", &|| tree.goals(&goals).canonical().len());
    time("the longest way", &|| tree.way(100).unwrap().turns as usize);
    let page = tree.page(&goals, &stretches, from, 500);
    assert_eq!(*get(&page, "current.step"), Value::Int(last as i64));
    println!("20,000 steps on 200 lines, built in {built:?}\n{}", told.join("\n"));
}
