//! What the window reads of the lines of a solve. `tests/data/solve-tree.json` holds three solves as this module tells them,
//! press by press, which LookLab's AdrP3 tests read: the model of the time line and the list is held against the engine and
//! not against a form that somebody assumed.

use super::*;

const WRITE: &str = "C600_WRITE_READINGS";

fn tree(from: Value, limit: u64, at: Value) -> Value {
    json::object([("read", text("solve.tree")), ("from", from), ("limit", number(limit)), ("at", at)])
}

fn way(to: u64) -> Value {
    json::object([("read", text("solve.tree")), ("way", number(to))])
}

fn given<'a>(args: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// A page of the moves without what no reader of the tree takes from it: the actions and the witness of an entry.
fn short(page: &Value) -> Value {
    fn strip(value: &Value, inside: bool) -> Value {
        match value {
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(name, value)| {
                        let value = match name.as_str() {
                            "actions" if inside => json::object([]),
                            "witness" if inside => Value::Null,
                            name => strip(value, inside || name == "entries"),
                        };
                        (name.clone(), value)
                    })
                    .collect(),
            ),
            Value::Array(values) => Value::Array(values.iter().map(|value| strip(value, inside)).collect()),
            value => value.clone(),
        }
    }
    strip(page, false)
}

/// A solve and what is told of it: after each press the whole tree, and at some of them every other reading too.
struct Told {
    solve: Solve,
    steps: Vec<Value>,
    epoch: u64,
}

impl Told {
    fn new() -> Told {
        let solve = Solve::new();
        let epoch = solve.layer.revision().epoch;
        let mut told = Told { solve, steps: Vec::new(), epoch };
        told.note("", Value::Null, 0);
        told
    }

    /// The number of the newest action.
    fn order(&mut self) -> u64 {
        let page = self.solve.value(&page("moves", 1, None));
        get(&page, "reading.order").as_i64().unwrap() as u64
    }

    fn note(&mut self, row: &str, args: Value, turns: u64) -> u64 {
        let order = self.order();
        let moves = self.solve.layer.position().moves;
        let tree = self.solve.value(&tree(Value::Null, 500, Value::Null));
        self.steps.push(json::object([
            ("row", text(row)),
            ("args", args),
            ("turns", number(turns)),
            ("order", number(order)),
            ("cursor", number(moves.undo)),
            ("length", number(moves.undo + moves.redo)),
            ("tree", get(&tree, "value").clone()),
            ("reads", list([])),
        ]));
        order
    }

    fn press(&mut self, row: &str, args: Value) -> u64 {
        self.solve.run(row, args.clone());
        self.note(row, args, 0)
    }

    fn commit(&mut self, moves: &[i64]) -> u64 {
        self.solve.commit(moves);
        self.note("operation.execute", Value::Null, moves.len() as u64)
    }

    fn cross(&mut self, row: &str) -> u64 {
        self.solve.cross(row);
        self.note(row, Value::Null, 0)
    }

    fn step(&mut self, direction: Direction) -> u64 {
        let hint = self.solve.layer.undo_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.press(row, json::object([("hint", hint.to_json())]))
    }

    /// Goes back inside the newest entry, to its first `keep` turns.
    fn inside(&mut self, entry: u64, keep: u64) -> u64 {
        let first = self.solve.value(&page("moves", 4, None));
        let Value::Object(mut asked) = action(&first, &number(entry), "partial") else { panic!("a request") };
        asked.insert("move".into(), number(keep));
        let told = self.solve.value(&Value::Object(asked));
        let args = get(&told, "value.args").clone();
        self.press("session.undo.partial", args)
    }

    fn open(&mut self, at: u64, name: Option<&str>) -> u64 {
        let name = name.map(|name| ("name", text(name)));
        self.press("session.branch.open", given([("at", number(at))].into_iter().chain(name)))
    }

    fn select(&mut self, head: u64) -> u64 {
        self.press("session.branch.select", json::object([("head", number(head)), ("confirm", Value::Bool(true))]))
    }

    fn of_line(&mut self, row: &str, line: u64, more: Option<(&str, Value)>) -> u64 {
        self.press(row, given([("line", number(line))].into_iter().chain(more)))
    }

    fn goal(&mut self, name: &str) -> u64 {
        self.press("solve.goal.begin", json::object([("name", text(name))]))
    }

    fn stretch(&mut self, of: Option<u64>, line: u64, name: &str, ends: Option<(u64, u64)>) -> u64 {
        let mut args = vec![("line", number(line)), ("name", text(name))];
        if let Some(version) = of {
            args.push(("stretch", json::object([("record", text("stretch/1")), ("version", number(version))])));
        }
        args.extend(ends.into_iter().flat_map(|(first, last)| [("first", number(first)), ("last", number(last))]));
        self.press("recording.stretch.set", given(args))
    }

    /// Every reading of the tree at this moment: the pages of two rows, the moves, how far each of `steps` is, and what a
    /// jump to it would do.
    fn stop(&mut self, steps: impl IntoIterator<Item = u64>) {
        let (mut reads, mut from, mut at) = (Vec::new(), Value::Null, Value::Null);
        loop {
            let asked = tree(from, 2, at.clone());
            let told = self.solve.value(&asked);
            from = get(&told, "value.next").clone();
            at = get(&told, "reading").clone();
            reads.push(told);
            if from == Value::Null {
                break;
            }
        }
        let moves = self.solve.value(&page("moves", 200, None));
        reads.push(short(&moves));
        for step in steps {
            reads.push(self.solve.read(&way(step)));
            reads.push(self.solve.read(&action(&moves, &number(step), "rollback")));
        }
        let Some(Value::Object(last)) = self.steps.last_mut() else { panic!("no step") };
        last.insert("reads".into(), list(reads));
    }

    fn told(self, name: &str) -> String {
        let steps: Vec<String> = self.steps.iter().map(Value::canonical).collect();
        let steps = steps.join(",\n").replace(&format!("\"epoch\":{}", self.epoch), "\"epoch\":7");
        let steps = steps.replace(&format!("\"shell/{}", self.epoch), "\"shell/7");
        format!("{{\"name\":\"{name}\",\"steps\":[\n{steps}\n]}}")
    }
}

/// Goals, lines, stretches, steps back inside a step, a change of Jumble and closed locks, in one solve.
fn lines() -> Told {
    let mut told = Told::new();
    let first = told.commit(&[1, 2]);
    told.goal("ring");
    let second = told.commit(&[3]);
    let third = told.commit(&[4, 5, 6]);
    told.inside(third, 1);
    let fourth = told.commit(&[7]);
    told.stop([0, first, second, third, fourth, 99]);
    let opened = told.open(second, Some("other corner"));
    told.stop([second, opened, fourth]);
    let fifth = told.commit(&[8, 9]);
    let ring = get(&rows(told.steps.last().unwrap(), "tree.goals")[0], "goal").clone();
    told.press("solve.goal.end", json::object([("goal", ring)]));
    let sixth = told.commit(&[10]);
    told.of_line("session.branch.name", 0, Some(("name", text("first"))));
    told.stretch(None, opened, "", Some((fifth, sixth)));
    told.stop([0, first, second, third, fourth, opened, fifth, sixth]);
    told.stretch(Some(1), opened, "cycle", Some((fifth, sixth)));
    told.select(fourth);
    told.stop([0, first, second, fourth, fifth, sixth]);
    told.step(Direction::Undo);
    told.step(Direction::Redo);
    told.step(Direction::Undo);
    told.step(Direction::Undo);
    told.step(Direction::Undo);
    told.goal("cross");
    let seventh = told.commit(&[11, 12]);
    told.of_line("session.branch.take", seventh, None);
    told.step(Direction::Undo);
    told.step(Direction::Redo);
    told.of_line("session.branch.take", opened, None);
    told.of_line("session.branch.drop", 0, Some(("on", Value::Bool(true))));
    told.stop([first, fourth, sixth, seventh]);
    told.of_line("session.branch.drop", 0, Some(("on", Value::Bool(false))));
    told.stretch(Some(2), opened, "cycle", None);
    let on = told.cross("jumble.on");
    told.solve.turn("jumble.twist.menu", "letter", 1);
    let eighth = told.note("jumble.twist.menu", Value::Null, 1);
    told.stop([0, seventh, on, sixth]);
    told.select(sixth);
    told.solve.protect(&[30, 5]);
    told.note("protection.orbit.set", Value::Null, 0);
    told.stop([fifth, fourth, eighth]);
    told
}

/// A solve after another one: its steps alone are in the tree, and it is left by an undo of what began it.
fn solves() -> Told {
    let mut told = Told::new();
    told.commit(&[1]);
    told.goal("before");
    let before = told.commit(&[2, 3]);
    let session = json::object([("session", text("solve")), ("confirm", Value::Bool(true))]);
    let began = told.press("session.reset", session);
    told.stop([0, before]);
    let first = told.commit(&[4, 5]);
    told.goal("after");
    let second = told.commit(&[6, 7, 8]);
    // A line that opens where the solver stands, and right away a step back inside the step before it.
    told.step(Direction::Undo);
    let opened = told.open(first, None);
    told.stop([0, before, began, first, second, opened]);
    told.inside(first, 1);
    told.stop([first]);
    told.step(Direction::Undo);
    let inside = told.commit(&[9, 10, 11]);
    told.inside(inside, 2);
    told.open(told_at(&told), None);
    for _ in 0..5 {
        told.step(Direction::Undo);
    }
    told.stop([0, before, began, first]);
    told.step(Direction::Undo);
    told.stop([0, before, began]);
    told
}

fn told_at(told: &Told) -> u64 {
    get(told.steps.last().unwrap(), "tree.current.step").as_i64().unwrap() as u64
}

/// A way that is so long that the closed locks are not asked before the solver goes it, over a return to a marked place.
fn long() -> Told {
    let mut told = Told::new();
    let first = told.commit(&[1]);
    told.solve.mark("here", false);
    told.note("session.checkpoint.save", Value::Null, 0);
    let far: Vec<i64> = (0..36_002).map(|n| n % 2 + 1).collect();
    let second = told.commit(&far);
    let marks = told.solve.value(&checkpoints(1, Value::Null));
    let mark = get(&rows(&marks, "value.marks")[0], "checkpoint").clone();
    let mark = json::object([("checkpoint", mark), ("confirm", Value::Bool(true))]);
    let back = told.press("session.checkpoint.restore", mark);
    let third = told.commit(&[2]);
    told.stop([first, second, back, third]);
    told.solve.protect(&[30]);
    told.note("protection.orbit.set", Value::Null, 0);
    told.stop([first, second]);
    told
}

/// `tests/data/solve-tree.json` is what this module answers now, but for the epoch, which is random: 7 stands for it. Run
/// with `C600_WRITE_READINGS=1` to write it anew, and run LookLab's AdrP3 tests on it then.
#[cfg(debug_assertions)]
#[test]
fn the_tracked_tree_is_this_modules() {
    let solves = [lines().told("lines"), solves().told("solves"), long().told("long")].join(",\n");
    let made = format!("{{\"format\":\"magic600-solve-tree/1\",\"solves\":[\n{solves}\n]}}\n");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/solve-tree.json");
    if std::env::var_os(WRITE).is_some() {
        std::fs::write(&path, &made).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    let differs = kept.lines().zip(made.lines()).position(|(kept, made)| kept != made);
    assert!(kept == made, "{} is not what the host answers now: line {differs:?}", path.display());
}
