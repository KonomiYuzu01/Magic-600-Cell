//! ES on made records: a scramble that two or three stars solve, played as the solver's own scripts, and one change for each fault.
use c600_digest::sha256_hex;
mod attack;
use c600_k2_judge::{
    es::{self, Judged, Lost, Made, Model},
    m1::{Outcome::{self, *}, Picture},
    stream::Kept,
};
use c600_kernel::{
    json::{object, Value},
    Derivation, Kernel, Snapshot,
};
use std::{collections::BTreeMap, path::Path, sync::OnceLock};

const TOOL: &str = "tool.6cs";
const SEED: i64 = 4711;
/// Two stars of the kernel's own table, on two of the three orbits of run 1. The second leaves the first one's orbit alone.
const SMALL: Step = Step::Star(6, 0);
const MIDDLE: Step = Step::Star(22, 1);

#[derive(Clone, Copy)]
enum Step {
    Star(usize, usize),
    /// More than one in one word.
    Stars(&'static [(usize, usize)]),
    Lock(&'static [i64]),
    /// The solver names the orbit to work on, or a place in one by the record and the field that has it.
    Switch(usize),
    Place(&'static str, &'static str, usize),
    /// A turn of the solver's own hand, without a preview.
    Turn(i64),
    Undo,
    Redo,
    /// So many keys that do nothing here.
    Keys(usize),
    /// A document saved under a name, in the window of the solve or in a practice copy.
    Note,
    Copied,
    /// A preview that is not committed, of one star, of more in one word, or of one in a practice copy.
    Preview(usize, usize),
    Tried(&'static [(usize, usize)]),
    Practised(usize, usize),
    /// Stars saved as a macro.
    Saved(&'static [(usize, usize)]),
    /// The return to the checkpoint that was saved before the last action.
    Return,
    /// A checkpoint is saved.
    Mark,
    /// The solver goes to the line that ends with this action, or begins a line behind it.
    Select(usize),
    Open(usize),
}

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn hash(s: &str) -> Value {
    text(&sha256_hex(s.as_bytes()))
}
/// The digest of a word's letters, as the program makes it.
fn literal(word: &[i64]) -> Value {
    text(&sha256_hex(&word.iter().flat_map(|&letter| (letter as i32).to_le_bytes()).collect::<Vec<_>>()))
}
fn ints(list: &[i64]) -> Value {
    Value::Array(list.iter().copied().map(Value::Int).collect())
}
fn v<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap()
}
fn set(value: &mut Value, key: &str, to: Value) {
    let Value::Object(fields) = value else { panic!() };
    fields.insert(key.into(), to);
}
fn is(row: &Value, kind: &str) -> bool {
    row.get("kind") == Some(&text(kind))
}

fn kernel() -> &'static Kernel {
    static K: OnceLock<Kernel> = OnceLock::new();
    K.get_or_init(|| Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap())
}
fn model() -> &'static Model {
    static M: OnceLock<Model> = OnceLock::new();
    M.get_or_init(|| Model::load().unwrap())
}

fn star(orbit: usize, node: usize) -> Value {
    object([("kind", text("star")), ("node", int(node)), ("orbit", int(orbit)), ("sign", int(1))])
}
fn letters(recipe: &Value) -> Vec<i64> {
    let recipe = kernel().recipe(recipe).unwrap();
    kernel().letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}
/// The stars as one word.
fn joined(stars: &[(usize, usize)]) -> Vec<i64> {
    letters(&Value::Array(stars.iter().map(|&(orbit, node)| star(orbit, node)).collect()))
}
fn play(state: &Snapshot, word: &[i64]) -> Snapshot {
    let recipe = kernel().word(word).unwrap();
    match kernel().derive(state, &recipe, &kernel().protected_set(&[]).unwrap()).unwrap() {
        Derivation::Derived(done) => done.state,
        Derivation::Refused(_) => panic!(),
    }
}

fn solve(stars: &[Step]) -> Vec<i64> {
    let word = stars.iter().flat_map(|step| match *step {
        Step::Star(orbit, node) => letters(&Value::Array(vec![star(orbit, node)])),
        Step::Stars(stars) => joined(stars),
        _ => panic!(),
    });
    word.collect()
}

/// What the steps bring home again. As it stands it is their inverse. Otherwise a word that moves nothing stands behind that, so that no
/// step takes the scramble back turn by turn, and after every five letters a turn there and back.
fn scramble(steps: &[Step], plain: bool) -> Vec<i64> {
    let mut inverse: Vec<i64> = solve(steps).into_iter().rev().map(|m| -m).collect();
    if plain { return inverse }
    // A star three times, between turns of the cells with which each step begins, by their other letter.
    let around: Vec<i64> = steps.iter().flat_map(|&step| solve(&[step]).into_iter().take(8)).map(|m| (m.abs() - 1 ^ 1) + 1).collect();
    let nothing = [around.clone(), solve(&[Step::Star(22, 300); 3]), around.iter().rev().map(|m| -m).collect()].concat();
    assert_eq!(play(&kernel().solved(), &nothing).digest(), kernel().solved().digest());
    inverse.extend(nothing);
    let free = (1..=1200).find(|g| !inverse.iter().any(|m| m.abs() == *g)).unwrap();
    inverse.chunks(5).flat_map(|chunk| chunk.iter().copied().chain([free, -free])).collect()
}

fn block() -> String {
    let producer = object([("entry", text("next")), ("kind", text("program")), ("module", object([("sha256", hash("the tool"))]))]);
    object([("author", text("own")), ("producer", producer)]).canonical() + "\n"
}

/// A played unit in memory, as the general part of the judge hands it on.
struct Played {
    run: &'static str,
    entries: Vec<Value>,
    rows: Vec<Value>,
    choices: Vec<Value>,
    pictures: Vec<Picture>,
    log: Vec<Value>,
    made: BTreeMap<u64, Made>,
    lost: Vec<Lost>,
    prepared: u64,
    state: Snapshot,
    launch: usize,
    at: usize,
    count: usize,
    revision: usize,
}

impl Played {
    /// The solver saves a plan, plays `steps` against the scramble that `solution` solves, locks, and saves a report.
    fn new(solution: &[Step], steps: &[Step], plain: bool) -> Self {
        let mut played = Self {
            run: "run1", entries: vec![], rows: vec![], choices: vec![], pictures: vec![], log: vec![], made: BTreeMap::new(), lost: vec![], prepared: 1,
            state: kernel().solved(), launch: 1, at: 1000, count: 100, revision: 10,
        };
        let word = scramble(solution, plain);
        let origin = object([("kind", text("scramble")), ("length", int(word.len())), ("seed", Value::Int(SEED))]);
        played.enter("word", "operation.execute", origin, &word, 1);
        played.host("opening", [("epoch", int(1)), ("opening", int(1))]);
        played.revision(1);
        played.save("plan.6cs");
        for step in steps {
            match *step {
                Step::Star(orbit, node) => played.star(vec![star(orbit, node)]),
                Step::Stars(stars) => played.star(stars.iter().map(|&(orbit, node)| star(orbit, node)).collect()),
                Step::Lock(orbits) => played.lock(orbits),
                Step::Switch(orbit) => played.name("orbit.switch", "work_orbit", int(orbit)),
                Step::Place(record, key, piece) => {
                    let place = object([("value", object([(key, int(piece))]))]);
                    played.name("workspace.set", "records", object([(record, place)]));
                }
                Step::Turn(turn) => played.act("turn", "puzzle.twist", object([("kind", text("direct"))]), &[turn], 0),
                Step::Undo => played.undo(),
                Step::Redo => played.redo(),
                Step::Return => {
                    let word = played.back();
                    played.act("return", "session.checkpoint.restore", Value::Null, &word, 0);
                }
                Step::Mark => played.act("record", "session.checkpoint.save", Value::Null, &[], 0),
                Step::Select(to) => played.go("session.branch.select", to),
                Step::Open(at) => played.go("session.branch.open", at),
                Step::Keys(count) => (0..count).for_each(|_| { played.key("Down"); }),
                Step::Note => played.save("notes.6cs"),
                Step::Copied => {
                    played.launch = 1 << 32 | 1;
                    played.save("copied.6cs");
                    played.launch = 1;
                }
                Step::Preview(orbit, node) => played.tried(&[(orbit, node)]),
                Step::Tried(stars) => played.tried(stars),
                Step::Practised(orbit, node) => {
                    played.launch = 1 << 32 | 1;
                    played.tried(&[(orbit, node)]);
                    played.launch = 1;
                }
                Step::Saved(stars) => {
                    let saved = object([("value", ints(&joined(stars)))]);
                    played.name("macro.save", "records", object([("macro/one", saved)]));
                }
            }
        }
        played.lock(&[6, 21, 22]);
        played.save("report.6cs");
        played.host("stop", [("lost", int(0))]);
        played.rows.push(object([("code", int(0)), ("from", text("driver")), ("kind", text("exit")), ("launch", int(1))]));
        played
    }

    fn solved() -> Self {
        Self::new(&[SMALL, MIDDLE], &[SMALL, MIDDLE], false)
    }

    fn row<const N: usize>(&mut self, from: &str, kind: &str, own: [(&str, Value); N]) -> Value {
        self.at += 10;
        let mut row = object(own);
        for (key, to) in [("at", int(self.at)), ("from", text(from)), ("kind", text(kind)), ("launch", int(1)), ("seq", int(self.at))] {
            set(&mut row, key, to);
        }
        row
    }
    fn host<const N: usize>(&mut self, kind: &str, own: [(&str, Value); N]) {
        let mut row = self.row("host", kind, own);
        set(&mut row, "launch", int(self.launch));
        self.rows.push(row);
    }
    fn driver<const N: usize>(&mut self, kind: &str, own: [(&str, Value); N]) {
        let row = self.row("driver", kind, own);
        self.choices.push(row);
    }
    fn next(&mut self) -> usize {
        self.count += 1;
        self.count
    }
    fn write<const N: usize>(&mut self, kind: &str, own: [(&str, Value); N]) -> usize {
        let mut row = object(own);
        set(&mut row, "kind", text(kind));
        set(&mut row, "n", int(self.log.len() + 1));
        set(&mut row, "active", int(self.log.len()));
        self.log.push(row);
        self.log.len()
    }

    /// One input of the solver. Gives the number under which the window heard it.
    fn input(&mut self, action: Value) -> usize {
        let row = self.write("input", [("action", action)]);
        let (press, heard) = (self.next(), self.next());
        let decision = self.choices.iter().rfind(|r| is(r, "decision")).map_or(int(0), |r| v(r, "decision").clone());
        self.driver("press", [("decision", decision), ("keys", int(1)), ("press", int(press)), ("row", int(row))]);
        self.host("press", [("id", int(heard))]);
        self.driver("pressed", [("events", int(1)), ("outcome", text("done")), ("press", int(press))]);
        heard
    }
    fn key(&mut self, key: &str) -> usize {
        self.input(object([("do", text("press")), ("key", text(key)), ("with", Value::Array(vec![]))]))
    }

    /// A command that a key starts, up to its end.
    fn begin(&mut self, key: usize, row: &str, preview: usize) -> (usize, Value) {
        let (id, command) = (self.next(), hash(&format!("command {}", self.count)));
        self.host("begin", [("command", command.clone()), ("id", int(id)), ("opening", int(1)), ("work", text("dispatch"))]);
        self.host("dispatch", [("events", int(0)), ("id", int(id)), ("press", int(key)), ("previews", int(preview)), ("row", hash(row))]);
        (id, command)
    }
    fn end(&mut self, work: &str, id: usize, fate: &str) {
        self.host("end", [("fate", text(fate)), ("id", int(id)), ("work", text(work))]);
    }

    fn save(&mut self, name: &str) {
        self.input(object([("do", text("type")), ("text", text(&format!(">file.document.save_as {name}")))]));
        let key = self.key("Enter");
        let (id, _) = self.begin(key, "file.document.save_as", 0);
        self.end("dispatch", id, "completed");
        if self.launch != 1 { return }
        let file = Value::Array(vec![int(name.len()), hash(name)]);
        self.write("sealed", [("files", object([(format!("files/{name}").as_str(), file)]))]);
    }

    /// The program names each document that it saved, and the text that it wrote.
    fn named(mut self) -> Self {
        let names: Vec<_> = self.log.iter().filter_map(|r| r.get("action")?.get("text")?.as_str()?.strip_prefix(">file.document.save_as ")).collect();
        let saves = self.rows.iter().filter(|r| r.get("row") == Some(&hash("file.document.save_as"))).map(|r| v(r, "id").clone());
        for (id, name) in saves.collect::<Vec<_>>().iter().zip(names) {
            let end = self.rows.iter().position(|r| is(r, "end") && r.get("id") == Some(id)).unwrap();
            let mut row = object([("kind", text("saved")), ("row", hash(&format!("files/{name}"))), ("last", hash(name))]);
            for key in ["id", "launch", "at", "seq", "from"] { set(&mut row, key, v(&self.rows[end], key).clone()); }
            self.rows.insert(end, row);
        }
        self
    }

    /// The puzzle as an action left it, on the screen.
    fn revision(&mut self, order: usize) {
        self.revision += 1;
        let state = text(self.state.digest());
        self.host("handed", [("id", int(self.revision)), ("opening", int(1)), ("order", int(order))]);
        self.host("done", [("id", int(self.revision)), ("state", state)]);
        self.frame(0);
    }
    fn frame(&mut self, preview: usize) {
        let place = || [("epoch", int(7)), ("id", int(8)), ("row", int(9))];
        let ([a, b, c], number) = (place(), self.next());
        self.host("frame", [a, b, c, ("actions", int(1)), ("frame", int(number)), ("order", int(self.revision)), ("previews", int(preview))]);
        let [a, b, c] = place();
        self.host("delivery", [a, b, c, ("frame", int(number))]);
    }
    /// The solver gets a picture of what stands on the screen, and answers.
    fn look(&mut self) {
        let shown = v(self.rows.iter().rfind(|r| is(r, "delivery")).unwrap(), "frame").as_i64().unwrap() as u64;
        let (number, image) = (self.next(), hash(&format!("picture {}", self.count)));
        let row = self.write("decision", []);
        self.driver("look", [("frame", image.clone()), ("look", int(number)), ("row", int(row))]);
        self.driver("delivery", [("delivery", int(number)), ("look", int(number)), ("row", int(row))]);
        self.driver("decision", [("decision", int(number)), ("delivery", int(number)), ("handed", int(number)), ("row", int(row))]);
        self.pictures.push((number as u64, image, [7, 8, 9, shown], 0));
    }

    fn enter(&mut self, kind: &str, row: &str, origin: Value, word: &[i64], epoch: usize) {
        let before = text(self.state.digest());
        if !word.is_empty() { self.state = play(&self.state, word); }
        let number = self.entries.len() + 1;
        let locks = self.entries.last().map_or(ints(&[]), |e| v(e, "orbits").clone());
        // What has turns makes a step of its own. An undo, a redo and a move to a line set the head themselves.
        let head = if word.is_empty() || matches!(kind, "undo" | "redo" | "branch") { self.head(number - 1) } else { number };
        self.entries.push(object([
            ("after", text(self.state.digest())), ("before", before), ("caller", text("shell")), ("domain", text("full")),
            ("effect_size", int(word.len())), ("epoch", int(epoch)),
            ("head", int(head)), ("history", text(if matches!(kind, "protection" | "record") { "none" } else { "moves" })),
            ("import", Value::Null), ("kind", text(kind)), ("literal", literal(word)), ("number", int(number)),
            ("orbits", locks), ("origin", origin), ("partial", Value::Null), ("rollback", Value::Null), ("row", text(row)),
            ("steps", ints(word)), ("target", Value::Null),
        ]));
    }
    fn act(&mut self, kind: &str, row: &str, origin: Value, word: &[i64], preview: usize) {
        let key = self.key("F5");
        let (id, _) = self.begin(key, row, preview);
        self.enter(kind, row, origin, word, 1);
        let order = self.entries.len();
        let state = text(self.state.digest());
        self.host("action", [("id", int(id)), ("order", int(order)), ("state", state), ("work", text("dispatch"))]);
        self.end("dispatch", id, "committed");
        if !matches!(kind, "protection" | "record") { self.revision(order); }
    }

    /// The solver runs the tool, sees the preview that it gives and commits it.
    fn star(&mut self, steps: Vec<Value>) {
        let recipe = Value::Array(steps);
        let word = letters(&recipe);
        let key = self.key("F9");
        let preview = self.preview(key, &word);
        self.look();
        let origin = object([("document", text(TOOL)), ("kind", text("script")), ("source", hash("the tool"))]);
        self.act("word", "operation.execute", origin, &word, preview);
        self.made.insert(self.entries.len() as u64, Made { recipe, block: Some(block()) });
    }
    fn preview(&mut self, key: usize, word: &[i64]) -> usize {
        let (id, command) = self.begin(key, "program.run", 0);
        self.end("dispatch", id, "running");
        let (job, preview) = (self.next(), self.next());
        self.host("begin", [("command", command), ("id", int(job)), ("opening", int(1)), ("work", text("job"))]);
        let given = object([("letters", ints(word)), ("provenance", text(&block()))]).canonical();
        let state = text(self.state.digest());
        self.host("previews", [
            ("actions", int(word.len())), ("command", hash(&given)), ("id", int(preview)), ("last", literal(word)),
            ("opening", int(1)), ("order", int(self.entries.len())), ("state", state),
        ]);
        self.end("job", job, "completed");
        self.host("look", [("previews", int(preview))]);
        self.frame(preview);
        preview
    }

    fn tried(&mut self, stars: &[(usize, usize)]) {
        let key = self.key("F9");
        self.preview(key, &joined(stars));
        self.frame(0);
    }

    /// The word that takes the last move back.
    fn back(&self) -> Vec<i64> {
        v(self.entries.iter().rfind(|e| !is(e, "record")).unwrap(), "steps").as_array().unwrap().iter().rev().map(|m| -m.as_i64().unwrap()).collect()
    }
    fn undo(&mut self) {
        let (gone, word) = (self.entries.len(), self.back());
        self.act("undo", "session.undo", Value::Null, &word, 0);
        let below = int(self.head(gone - 1));
        let entry = self.entries.last_mut().unwrap();
        set(entry, "target", int(gone));
        set(entry, "head", below);
    }
    /// What the last undo took back stands again.
    fn redo(&mut self) {
        let (again, word) = (v(self.entries.last().unwrap(), "target").clone(), self.back());
        self.act("redo", "session.redo", Value::Null, &word, 0);
        let entry = self.entries.last_mut().unwrap();
        set(entry, "head", again.clone());
        set(entry, "target", again);
    }
    /// The head after the action `order`, and 0 before the first one.
    fn head(&self, order: usize) -> usize {
        order.checked_sub(1).map_or(0, |at| v(&self.entries[at], "head").as_i64().unwrap() as usize)
    }
    /// The turns that lead from the solved puzzle to a step.
    fn way(&self, step: usize) -> Vec<i64> {
        if step == 0 { return vec![] }
        let mut way = self.way(self.head(step - 1));
        way.extend(v(&self.entries[step - 1], "steps").as_array().unwrap().iter().map(|m| m.as_i64().unwrap()));
        way
    }
    /// The solver goes to a step of a line, over every turn between. The action has none of them itself.
    fn go(&mut self, row: &str, to: usize) {
        let back = self.way(self.head(self.entries.len())).into_iter().rev().map(|m| -m);
        let word: Vec<i64> = back.chain(self.way(to)).collect();
        self.act("branch", row, Value::Null, &word, 0);
        let entry = self.entries.last_mut().unwrap();
        for (key, to) in [("effect_size", int(0)), ("goes", int(to)), ("head", int(to)), ("literal", text("")), ("steps", ints(&[]))] { set(entry, key, to); }
    }
    /// The solver names an orbit or a place in it.
    fn name(&mut self, row: &str, key: &str, to: Value) {
        self.act("record", row, Value::Null, &[], 0);
        let entry = self.entries.last_mut().unwrap();
        set(entry, "history", text("moves"));
        set(entry, key, to);
    }
    fn lock(&mut self, orbits: &[i64]) {
        self.act("protection", "protection.orbit.set", object([("kind", text("workspace"))]), &[], 0);
        set(self.entries.last_mut().unwrap(), "orbits", ints(orbits));
    }

    /// The answer from all rows, which is also that from the rows that a long unit keeps.
    fn judge(&self) -> Judged {
        let places = self.pictures.iter().map(|picture| picture.2).collect();
        let mut kept = Kept::new(&places);
        self.rows.iter().for_each(|row| kept.add(row.clone()));
        let [said, less] = [&self.rows, &kept.rows()].map(|rows| self.with(rows));
        assert_eq!((said.lines, &said.failed, &said.open, &said.facts), (less.lines, &less.failed, &less.open, &less.facts));
        said
    }
    fn with(&self, rows: &[Value]) -> Judged {
        let report = object([("entries", Value::Array(self.entries.clone())), ("exit", int(0))]);
        let unit = es::Unit {
            run: self.run, report: &report, rows, choices: &self.choices, pictures: &self.pictures, log: &self.log, prepared: self.prepared,
            made: &self.made, lost: &self.lost,
        };
        es::judge(&unit, model())
    }

    #[track_caller]
    fn lines(&self, expect: [Outcome; 4]) -> Judged {
        let judged = self.judge();
        assert_eq!(judged.lines, expect, "{:?} {:?}", judged.failed, judged.open);
        judged
    }
    /// One line has the outcome, and the three others pass.
    #[track_caller]
    fn only(&self, line: usize, outcome: Outcome) -> Judged {
        let mut expect = [Passed; 4];
        expect[line - 1] = outcome;
        let judged = self.lines(expect);
        let (said, silent) = if outcome == Unprovable { (&judged.open, &judged.failed) } else { (&judged.failed, &judged.open) };
        assert!(said.iter().any(|why| why.starts_with(&format!("line {line}: "))), "{said:?}");
        assert!(outcome == Unprovable || silent.iter().all(|why| why.contains("a reader has to judge")), "{silent:?}");
        judged
    }

    fn entry(&mut self, number: usize) -> &mut Value {
        &mut self.entries[number - 1]
    }
    /// Turns the last command of a row into another one that means nothing here.
    fn forget(&mut self, row: &str, nth: usize) {
        let row = hash(row);
        let found = self.rows.iter_mut().filter(|r| r.get("row") == Some(&row)).nth(nth).unwrap();
        set(found, "row", hash("view.reset"));
    }
    fn count(&self, judged: &Judged, key: &str) -> [i64; 2] {
        let pair = v(&judged.facts, key).as_array().unwrap();
        [0, 1].map(|i| pair[i].as_i64().unwrap())
    }
}

#[test]
fn a_whole_unit_passes_every_line_and_stays_open_for_its_reader() {
    let played = Played::solved();
    let judged = played.lines([Passed; 4]);
    assert_eq!(judged.outcome, Unprovable);
    assert!(judged.failed.is_empty() && judged.open.iter().all(|why| why.contains("a reader has to judge")), "{:?}", judged.open);
    assert_eq!((played.count(&judged, "credits")[0], played.count(&judged, "handwork")), (2, [0, 0]));
    let documents = v(&judged.facts, "documents").as_array().unwrap();
    let said = |i: usize| ["name", "sealed", "before_first_action", "after_last_commit"].map(|key| v(&documents[i], key).clone());
    assert_eq!(said(0), [text("plan.6cs"), Value::Array(vec![int(8), hash("plan.6cs")]), Value::Bool(true), Value::Bool(false)]);
    assert_eq!(said(1)[2..], [Value::Bool(false), Value::Bool(true)]);
    let points: Vec<_> = v(&judged.facts, "reader").as_array().unwrap().iter().map(|p| v(p, "name").as_str().unwrap()).collect();
    assert_eq!(points, ["plan", "T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "automation", "convenience", "report"]);
}

#[test]
fn line_1_needs_a_document_that_was_saved_before_the_first_action() {
    let mut played = Played::solved();
    played.forget("file.document.save_as", 0);
    played.only(1, Failed);
    // A launch that lost commands behind its exit may have lost this one.
    played.lost = vec![(0, 9, 2)];
    let judged = played.only(1, Unprovable);
    assert_eq!(v(v(&judged.facts, "gaps").as_array().unwrap().first().unwrap(), "name"), &text("rows.0"));

    let mut played = Played::solved();
    let seal = played.log.iter().position(|r| is(r, "sealed")).unwrap();
    set(&mut played.log[seal], "files", object([]));
    played.only(1, Unprovable);
}

/// A launch whose end nobody saw may have lost a save with its last rows, or a preview. What cannot be told then is no fault, and nothing
/// that came before its end or after its successor is taken for lost.
#[test]
fn what_a_launch_can_have_lost_is_no_fault() {
    let broken = |played: &mut Played, launch: usize| {
        for row in played.rows.iter_mut().filter(|r| is(r, "exit") && r.get("launch") == Some(&int(launch))) {
            set(row, "unseen", Value::Bool(true));
        }
    };
    let exit = |launch: usize, at: usize| object([("at", int(at)), ("code", int(0)), ("from", text("driver")), ("kind", text("exit")), ("launch", int(launch))]);
    // The plan: in a launch before the first action, not in that of the action itself.
    let mut played = Played::solved().named();
    played.forget("file.document.save_as", 0);
    broken(&mut played, 1);
    played.only(1, Failed);
    played.rows.insert(0, exit(0, 1));
    played.only(1, Failed);
    broken(&mut played, 0);
    let judged = played.only(1, Unprovable);
    let gaps = v(&judged.facts, "gaps").as_array().unwrap();
    assert_eq!(gaps.iter().map(|gap| v(gap, "name").as_str().unwrap()).collect::<Vec<_>>(), ["rows.0", "rows.1"]);
    // The report: in the launch of the last commit or a later one.
    let mut played = Played::solved().named();
    played.forget("file.document.save_as", 1);
    played.rows.insert(0, exit(0, 1));
    broken(&mut played, 0);
    played.only(4, Failed);
    broken(&mut played, 1);
    played.only(4, Unprovable);
    // The preview: between the commit that finished an orbit and the launch of the next one that is known.
    let large = Step::Star(21, 0);
    let mut played = Played::new(&[MIDDLE, large], &[MIDDLE, Step::Keys(10), large], false).named();
    broken(&mut played, 1);
    played.only(4, Failed);
    let next = played.rows.iter().filter(|r| is(r, "previews")).nth(1).and_then(|r| v(r, "at").as_i64()).unwrap();
    let last = played.choices.iter().rfind(|r| is(r, "press") && v(r, "at").as_i64().unwrap() <= next).unwrap();
    let from = v(last, "at").as_i64().unwrap() as usize;
    let later = |r: &Value| v(r, "at").as_i64().is_some_and(|at| at as usize >= from);
    let cut = played.rows.iter().position(later).unwrap();
    let mut between = vec![exit(1, from), object([("epoch", int(2)), ("kind", text("opening")), ("opening", int(1))])];
    between.extend(["handed", "done", "frame", "delivery"].map(|kind| played.rows[..cut].iter().rfind(|r| is(r, kind)).unwrap().clone()));
    for row in between.iter_mut().skip(1) {
        for (key, to) in [("at", int(from)), ("from", text("host")), ("launch", int(2)), ("seq", int(from))] { set(row, key, to); }
    }
    let end = played.rows.last_mut().unwrap();
    set(end, "at", int(usize::MAX >> 1));
    for row in played.rows[cut..].iter_mut().chain(played.choices.iter_mut().filter(|r| later(r))) { set(row, "launch", int(2)); }
    played.rows.splice(cut..cut, between);
    for number in [3, 4] { set(played.entry(number), "epoch", int(2)); }
    for (outcome, lost) in [(Failed, false), (Unprovable, true)] {
        if lost { broken(&mut played, 1) }
        let judged = played.only(4, outcome);
        let line = &v(&judged.facts, "transitions").as_array().unwrap()[1];
        assert_eq!((v(line, "rows_lost"), v(v(line, "preview"), "launch"), v(line, "inputs")), (&Value::Bool(lost), &int(2), &int(11)));
    }
}

/// Each input has a row that says what became of it. Only the last one of a launch whose end nobody saw can lack that.
#[test]
fn line_2_needs_the_receipt_of_every_input() {
    let mut played = Played::solved().named();
    let exit = played.rows.len() - 1;
    played.key("Down");
    let receipt = played.choices.pop().unwrap();
    assert!(is(&receipt, "pressed"));
    played.only(2, Unprovable);
    set(&mut played.rows[exit], "unseen", Value::Bool(true));
    played.lines([Passed; 4]);
    played.choices.push(receipt);
    played.lines([Passed; 4]);
    let first = played.choices.iter().position(|r| is(r, "pressed")).unwrap();
    played.choices.remove(first);
    assert_eq!(played.judge().lines[1], Unprovable);
}

/// A plain save types no name. The program's row names the document and the text that it wrote.
#[test]
fn the_row_of_a_save_names_its_document_and_its_text() {
    let saved = |name: &str, wrote: &str| {
        let mut played = Played::solved();
        for row in played.log.iter_mut().filter(|r| r.get("action").and_then(|a| a.get("text")?.as_str()).is_some_and(|t| t.contains("save_as"))) {
            set(row, "action", object([("do", text("press")), ("key", text("S")), ("with", Value::Array(vec![text("Ctrl")]))]));
        }
        let other = hash("file.document.save");
        let ends: Vec<_> = played.rows.iter_mut().filter(|r| r.get("row") == Some(&hash("file.document.save_as")))
            .map(|r| { set(r, "row", other.clone()); v(r, "id").clone() }).collect();
        played.lines([Unprovable, Passed, Passed, Unprovable]);
        for (id, name, wrote) in [(&ends[0], name, wrote), (&ends[1], "files/report.6cs", "report.6cs")] {
            let end = played.rows.iter().position(|r| is(r, "end") && r.get("id") == Some(id)).unwrap();
            let mut row = object([("kind", text("saved")), ("row", hash(name)), ("last", hash(wrote))]);
            for key in ["id", "launch", "at", "seq", "from"] { set(&mut row, key, v(&played.rows[end], key).clone()); }
            played.rows.insert(end, row);
        }
        played
    };
    let judged = saved("files/plan.6cs", "plan.6cs").lines([Passed; 4]);
    let documents = v(&judged.facts, "documents").as_array().unwrap();
    assert_eq!(v(&documents[0], "name"), &text("plan.6cs"));
    saved("files/other.6cs", "plan.6cs").only(1, Unprovable);
    saved("files/plan.6cs", "another text").only(1, Unprovable);
}

#[test]
fn a_practice_copy_saves_at_the_time_of_its_parent_and_among_its_own_texts() {
    let mut played = Played::new(&[SMALL, MIDDLE], &[Step::Copied, SMALL, MIDDLE], false);
    played.lines([Passed; 4]);
    // No plan of the solve's own, and nobody knows what the copy saved.
    played.forget("file.document.save_as", 0);
    played.only(1, Unprovable);

    // The copy saved before the last commit, so that was no report.
    let mut played = Played::new(&[SMALL, MIDDLE], &[SMALL, Step::Copied, MIDDLE], false);
    played.forget("file.document.save_as", 2);
    played.only(4, Failed);
}

#[test]
fn line_2_needs_the_preview_in_the_picture_before_the_press() {
    let mut played = Played::solved();
    let old = played.pictures[0].2;
    played.pictures[1].2 = [old[0], old[1], old[2], old[3] - 1];
    played.only(2, Unprovable);
    let first = v(played.rows.iter().find(|r| is(r, "frame")).unwrap(), "frame").as_i64().unwrap() as u64;
    played.pictures[1].2[3] = first;
    played.only(2, Failed);
    played.pictures.remove(1);
    played.only(2, Unprovable);
}

#[test]
fn line_2_needs_a_press_of_the_solvers_own() {
    // The keys of the lock and of the report come after the one of the last commit.
    let mut played = Played::solved();
    let sent = played.choices.iter_mut().filter(|r| is(r, "pressed")).nth_back(3).unwrap();
    set(sent, "outcome", text("unknown"));
    played.only(2, Unprovable);

    let mut played = Played::solved();
    let execute = hash("operation.execute");
    let mut commits = played.rows.iter_mut().filter(|r| r.get("row") == Some(&execute));
    let first = v(commits.next().unwrap(), "press").clone();
    set(commits.next().unwrap(), "press", first);
    played.only(2, Failed);
}

#[test]
fn line_2_finds_a_scramble_that_is_taken_back_turn_by_turn() {
    let start = scramble(&[SMALL, MIDDLE], false);
    let last = &start[start.len() - 30..];
    let turns = |back: usize| {
        let (back, again) = (last.iter().rev().take(back).map(|m| Step::Turn(-m)), last[30 - back..].iter().map(|m| Step::Turn(*m)));
        Played::new(&[SMALL, MIDDLE], &back.chain(again).chain([SMALL, MIDDLE]).collect::<Vec<_>>(), false)
    };
    turns(30).lines([Passed, Failed, Failed, Passed]);
    turns(3).lines([Passed, Passed, Failed, Passed]);
    let hidden: Vec<_> = solve(&[SMALL, MIDDLE]).into_iter().take(12)
        .flat_map(|m| [Step::Turn(m), Step::Turn(1199), Step::Turn(-1199)]).collect();
    let played = Played::new(&[SMALL,MIDDLE], &hidden, true);
    assert_eq!(played.judge().lines[1], Failed);
}

/// Turns that do not touch change places, and a turn by another power of its letter is the same turn. What takes the scramble back takes it
/// back with those too.
#[test]
fn line_2_finds_a_scramble_that_is_taken_back_in_other_letters() {
    let cell = |letter: i64| (letter.abs() - 1) / 2;
    let apart = |a: i64, b: i64| cell(a) != cell(b) && play(&play(&kernel().solved(), &[a]), &[b]).digest() == play(&play(&kernel().solved(), &[b]), &[a]).digest();
    let word = solve(&[SMALL, MIDDLE]);
    // A turn that touches none of them stands between them, or each is written by another power of its letter.
    let cells: BTreeMap<i64, i64> = word.iter().map(|&m| (cell(m), m)).collect();
    let far = (0..600).map(|c| 2 * c + 1).find(|&far| cells.values().all(|&m| apart(far, m))).unwrap();
    let others: Vec<i64> = word.chunks(5).flat_map(|chunk| chunk.iter().copied().chain([far])).collect();
    let powers: Vec<i64> = word.iter().flat_map(|&m| if m % 2 == 0 { vec![-m, -m] } else { vec![-m] }).collect();
    let direct = || object([("kind", text("direct"))]);
    let said = |judged: &Judged| judged.failed.iter().any(|why| why.contains("of the scramble"));
    for (name, taken) in [("order", &others), ("powers", &powers)] {
        for undo in [false, true] {
            let mut played = Played::new(&[SMALL, MIDDLE], &[], true);
            let (first, rest) = taken.split_at(taken.len() / 2);
            for part in [first, rest] { played.act("word", "operation.execute", direct(), part, 0); }
            if undo { played.undo(); }
            let judged = played.judge();
            assert!(said(&judged) && judged.lines[1] == Failed, "{name} {undo}: {:?} {}", judged.failed, judged.facts.canonical());
        }
    }
    // A turn that is taken back and comes again is none of them, however often the solver does it.
    let mut played = Played::new(&[SMALL, MIDDLE], &[], true);
    let there: Vec<i64> = word[..3].iter().copied().chain(word[..3].iter().rev().map(|m| -m)).collect();
    for _ in 0..9 { played.act("word", "operation.execute", direct(), &there, 0); }
    let judged = played.judge();
    assert!(!said(&judged), "{:?} {}", judged.failed, judged.facts.canonical());
    assert_eq!(v(&judged.facts, "scramble_back"), &int(3));
}

/// What `mechanics.rs` says of the turns of one cell, for each of the 600.
#[test]
fn the_letters_of_a_cell_are_the_turns_of_a_tetrahedron() {
    let all: Vec<i64> = (0..600).flat_map(|c| { let (a, b) = (2 * c + 1, 2 * c + 2); [a, a, b, b, b, a, b, a, b, a, b] }).collect();
    assert_eq!(play(&kernel().solved(), &all).digest(), kernel().solved().digest());
    let once: Vec<i64> = (0..600).flat_map(|c| [2 * c + 1, 2 * c + 1, 2 * c + 2, 2 * c + 2]).collect();
    assert_ne!(play(&kernel().solved(), &once).digest(), kernel().solved().digest());
}

/// The window hears a key a little after the driver's receipt. What comes much later is nobody's.
#[test]
fn line_2_bears_a_key_that_the_window_heard_after_its_receipt() {
    for (by, outcome) in [(9_000_000, Passed), (3_000_000_000, Unprovable)] {
        let mut unit = Played::solved();
        let row = unit.rows.iter().position(|r| r.get("row") == Some(&hash("operation.execute"))).unwrap();
        let from = unit.rows[..row].iter().rposition(|r| is(r, "press")).unwrap();
        let start = v(&unit.rows[from], "at").as_i64().unwrap();
        // Its receipt stays where it was, right behind it.
        for r in unit.rows.iter_mut().filter(|r| v_at(r) >= start) { let at = v_at(r) + by; set(r, "at", Value::Int(at)); }
        for r in unit.choices.iter_mut().filter(|r| v_at(r) > start + 10) { let at = v_at(r) + by; set(r, "at", Value::Int(at)); }
        assert_eq!(unit.judge().lines[1], outcome, "{by}");
    }
}

fn v_at(row: &Value) -> i64 {
    row.get("at").and_then(Value::as_i64).unwrap_or(0)
}

/// A practice copy that died, or was still there when the program went, has no known end.
#[test]
fn line_2_needs_the_end_of_every_copy() {
    for (fate, outcome) in [("completed", Passed), ("cancelled", Passed), ("refused", Passed), ("failed", Unprovable), ("unknown_outcome", Unprovable)] {
        let mut played = Played::solved();
        played.host("outcome", [("id", int((1 << 32) + 1)), ("fate", text(fate)), ("code", int(0))]);
        assert_eq!(played.judge().lines[1], outcome, "{fate}");
    }
}

#[test]
fn attack_unresolved_macro() {
    let mut played = Played::solved();
    set(played.entry(3), "origin", object([("kind",text("macro")), ("record",text("macro/unresolved")), ("version",int(8))]));
    assert_eq!(played.judge().lines[2], Unprovable);
}

#[test]
fn attack_long_unit() {
    let played = Played::solved();
    let report = object([("entries", Value::Array(played.entries.clone())), ("exit", int(0))]);
    let mut failed = played.rows.clone();
    set(failed.iter_mut().rfind(|r| is(r,"previews")).unwrap(),"command",hash("another word"));
    attack::pair("ES",8,&played.rows,&played.choices,&failed,|rows,choices| {
        let result = es::judge(&es::Unit { run:played.run, report:&report, rows, choices, pictures:&played.pictures,
            log:&played.log, prepared:1, made:&played.made, lost:&played.lost },model());
        // ES always reserves the final decision for a human reader.
        if result.lines==[Passed;4] { Passed } else { result.outcome }
    });
}

#[test]
fn line_2_knows_a_launch_that_the_driver_closed_for_a_rest_or_after_the_end() {
    let closed = |code: usize, class: &str| {
        let mut played = Played::solved();
        set(played.rows.last_mut().unwrap(), "code", int(code));
        played.rows.insert(0, object([("from", text("driver")), ("kind", text("launch")), ("launch", int(1))]));
        played.write("opened", []);
        played.write("end", [("class", text(class))]);
        played.write("closed", [("code", int(code)), ("ended", Value::Bool(false))]);
        played
    };
    closed(4, "paused").lines([Passed; 4]);
    closed(4, "finished").lines([Passed; 4]);
    // The unit rests over every end of the program that the driver saw, and a `finish` counts whatever goes wrong behind it.
    closed(3, "paused").lines([Passed; 4]);
    closed(3, "finished").lines([Passed; 4]);
    closed(3, "solver").only(2, Unprovable);
    for class in ["paused", "finished"] {
        let mut other = closed(3, class);
        set(other.log.last_mut().unwrap(), "code", int(4));
        other.only(2, Unprovable);
    }
}

#[test]
fn line_2_allows_nothing_from_outside() {
    for (key, bad, outcome) in [
        ("import", text("whole"), Failed), ("caller", text("mcp"), Failed), ("target", int(1), Failed), ("import", int(1), Unprovable),
    ] {
        let mut played = Played::solved();
        set(played.entry(2), key, bad);
        played.only(2, outcome);
    }
}

#[test]
fn line_2_knows_the_scramble_and_its_seed() {
    Played::new(&[SMALL, MIDDLE], &[SMALL, MIDDLE], true).only(2, Failed);
    let mut played = Played::solved();
    played.input(object([("do", text("type")), ("text", text(&format!("let s = {SEED};")))]));
    played.only(2, Unprovable);
    let mut played = Played::solved();
    set(played.entry(1), "origin", object([("kind", text("draft"))]));
    played.only(2, Unprovable);
}

/// The start of ES is mixed before the solver has it, and the window goes on with a mix that a restart cut only where the solve still has
/// no turn. So a scramble that is committed behind the start is an action like any other: the window that sends it by itself names no
/// press, and nothing in the record makes it the start's.
#[test]
fn a_scramble_behind_the_start_belongs_to_the_solvers_part() {
    for press in [false, true] {
        let mut played = Played::solved();
        played.prepared = 0;
        let opened = v(&played.rows[0], "at").as_i64().unwrap();
        let (command, state) = (hash("mix"), v(&played.entries[0], "after").clone());
        let mut rows = vec![
            object([("command", command), ("id", int(1)), ("kind", text("begin")), ("opening", int(1)), ("work", text("dispatch"))]),
            object([("events", int(0)), ("id", int(1)), ("kind", text("dispatch")), ("press", int(0)), ("previews", int(0)), ("row", hash("operation.execute"))]),
            object([("id", int(1)), ("kind", text("action")), ("order", int(1)), ("state", state), ("work", text("dispatch"))]),
            object([("fate", text("committed")), ("id", int(1)), ("kind", text("end")), ("work", text("dispatch"))]),
        ];
        for (i, row) in rows.iter_mut().enumerate() {
            for (key, to) in [("at", Value::Int(opened + 1 + i as i64)), ("from", text("host")), ("launch", int(1)), ("seq", Value::Int(opened + 1 + i as i64))] {
                set(row, key, to);
            }
        }
        if press {
            let heard = v(played.rows.iter().find(|r| is(r, "press")).unwrap(), "id").clone();
            set(&mut rows[1], "press", heard);
        }
        played.rows.splice(1..1, rows);
        let judged = played.judge();
        assert_eq!((judged.outcome, judged.lines[1], judged.lines[2]), (Failed, Failed, Failed), "{:?} {:?}", judged.failed, judged.open);
        let nobodys = judged.failed.iter().any(|why| why.contains("commit 1 has no press"));
        assert_eq!(nobodys, !press, "{:?}", judged.failed);
        assert!(judged.open.iter().any(|why| why.contains("the start has no scramble")), "{:?}", judged.open);
        assert!(judged.failed.iter().any(|why| why.contains("units of handwork")), "{:?}", judged.failed);
    }
}

#[test]
fn line_3_counts_what_no_script_made_as_handwork() {
    let mut played = Played::solved();
    set(played.entry(3), "origin", object([("kind", text("draft"))]));
    let judged = played.only(3, Failed);
    let turns = v(&played.entries[2], "steps").as_array().unwrap().len() as i64;
    assert_eq!((played.count(&judged, "credits")[0], played.count(&judged, "handwork")), (1, [turns, turns]));

    // The preview has another word than the one that the journal has for it.
    let mut played = Played::solved();
    let preview = played.rows.iter_mut().rfind(|r| is(r, "previews")).unwrap();
    set(preview, "command", hash("another word"));
    played.only(3, Failed);
}

#[test]
fn line_3_counts_a_turn_that_was_taken_back() {
    let played = |rounds: usize| {
        let turns = (0..rounds).flat_map(|_| [Step::Turn(5), Step::Undo]);
        Played::new(&[SMALL, MIDDLE], &[SMALL].into_iter().chain(turns).chain([MIDDLE]).collect::<Vec<_>>(), false)
    };
    // Two steps are factors, and the two bring some fifty pieces home.
    let judged = played(1).only(3, Unprovable);
    assert_eq!((played(1).count(&judged, "handwork"), v(&judged.facts, "commit_count")), ([1, 1], &int(3)));
    played(4).only(3, Failed);
}

#[test]
fn drill_expert_counts_the_macro_even_when_later_steps_displace_its_pieces() {
    let mut p = Played::new(&[SMALL], &[SMALL, SMALL], false);
    set(p.entry(2),"origin",object([("kind",text("macro")),("record",text("macro/test")),("version",int(1))]));
    set(p.entry(2),"origin_digest",hash("own"));
    let judged = p.judge();
    assert!(p.count(&judged,"handwork")[0] >= 3);
}

#[test]
fn drill_expert_does_not_invent_the_start_of_what_next_or_a_persons_time() {
    let mut p = Played::new(&[SMALL,MIDDLE], &[SMALL, Step::Keys(1), MIDDLE], false);
    p.write("input",[("action",object([("do",text("wait"))]))]);
    let facts = p.judge().facts;
    assert_eq!(facts.get("what_next"), Some(&Value::Null));
    assert_eq!(facts.get("person_seconds"), Some(&Value::Null));
    assert_eq!(facts.get("active_seconds"),p.log.last().unwrap().get("active"));
    let inputs = v(&facts,"inputs").as_array().unwrap();
    assert_eq!(inputs.len(),p.log.iter().filter(|r|is(r,"input")).count());
    assert_eq!(inputs.last().unwrap().get("do"),Some(&text("wait")));
    assert!(inputs.iter().all(|r|r.get("text").is_none()));
    let marker=p.log.iter_mut().find(|r|r.get("action").and_then(|a|a.get("key"))==Some(&text("Down"))).unwrap();
    set(marker,"kind",text("what next"));
    let judged=p.judge();
    assert_eq!(v(&judged.facts,"what_next"),&Value::Array(vec![Value::Null,int(1)]));
    set(p.log.last_mut().unwrap(),"active",int(0));
    assert_eq!(p.judge().facts.get("active_seconds"),Some(&Value::Null));
}

#[test]
fn line_3_counts_an_own_macro_by_its_factors_and_its_turns_once() {
    let mut played = Played::solved();
    set(played.entry(3), "origin", object([("kind", text("macro")), ("record", text("macro/m")), ("version", int(1))]));
    set(played.entry(3), "origin_digest", hash("saved"));
    let judged = played.judge();
    let made = played.count(&judged, "handwork")[0];
    played.made.get_mut(&3).unwrap().block = None;
    let judged = played.only(3, Failed);
    let turns = v(&played.entries[2], "steps").as_array().unwrap().len() as i64;
    assert!((1..20).contains(&made), "{made}");
    assert_eq!(played.count(&judged, "handwork"), [made + turns; 2]);
}

#[test]
fn line_3_counts_an_own_macro_that_was_taken_back_by_its_factors() {
    let stars: Vec<Step> = (0..20).map(|node| Step::Star(21, node)).collect();
    let steps: Vec<Step> = stars.iter().copied().chain([Step::Star(21, 20), Step::Undo]).collect();
    let mut played = Played::new(&stars, &steps, false);
    set(played.entry(22), "origin", object([("kind", text("macro")), ("record", text("macro/m")), ("version", int(1))]));
    set(played.entry(22), "origin_digest", hash("saved"));
    let judged = played.lines([Passed; 4]);
    assert_eq!((played.count(&judged, "credits")[0], played.count(&judged, "handwork")), (20, [1, 1]));
}

#[test]
fn line_3_takes_a_script_that_was_never_saved() {
    let mut played = Played::solved();
    let origin = |source: Value| object([("document", Value::Null), ("kind", text("script")), ("source", source)]);
    set(played.entry(3), "origin", origin(hash("the tool")));
    played.lines([Passed; 4]);
    set(played.entry(3), "origin", origin(Value::Null));
    played.only(3, Unprovable);
    set(played.entry(3), "origin", origin(hash("another tool")));
    played.only(3, Failed);
}

#[test]
fn line_3_needs_the_run_that_gave_the_word() {
    let mut played = Played::solved();
    let job = played.rows.iter().rposition(|r| is(r, "begin") && r.get("work") == Some(&text("job"))).unwrap();
    played.rows.remove(job);
    played.only(3, Unprovable);
}

#[test]
fn line_3_needs_the_result_of_every_commit_on_the_screen() {
    let live = |played: &mut Played, nth: usize| {
        let handed: Vec<_> = played.rows.iter().filter(|r| is(r, "handed")).map(|r| v(r, "id").clone()).collect();
        let frames = played.rows.iter_mut().filter(|r| is(r, "frame") && r.get("order") == Some(&handed[nth]));
        frames.for_each(|frame| set(frame, "actions", int(0)));
    };
    let mut played = Played::solved();
    live(&mut played, 2);
    played.only(3, Unprovable);
    let mut played = Played::solved();
    live(&mut played, 1);
    played.only(3, Failed);
}

#[test]
fn line_3_allows_sixty_commits_in_run_1() {
    let there = [Step::Star(21, 0); 3];
    let steps = |rounds: usize| [SMALL].into_iter().chain((0..rounds).flat_map(|_| there)).chain([MIDDLE]).collect::<Vec<_>>();
    let (sixty, more) = (steps(19), steps(20));
    assert_eq!((sixty.len(), more.len()), (59, 62));
    Played::new(&[SMALL, MIDDLE], &sixty, false).lines([Passed; 4]);
    Played::new(&[SMALL, MIDDLE], &more, false).only(3, Failed);
}

#[test]
fn lines_3_and_4_need_the_orbits_exactly_solved() {
    let judged = Played::new(&[SMALL, MIDDLE], &[SMALL], false).lines([Passed, Passed, Failed, Failed]);
    assert_eq!(judged.outcome, Failed);
    let mut played = Played::solved();
    set(played.entry(4), "after", hash("another state"));
    let judged = played.lines([Passed, Passed, Contradiction, Contradiction]);
    assert_eq!((judged.outcome, v(&judged.facts, "transitions")), (Contradiction, &Value::Null));
}

#[test]
fn line_4_needs_the_locks_and_a_report() {
    let mut played = Played::solved();
    set(played.entry(4), "orbits", ints(&[6, 21]));
    played.only(4, Failed);
    set(played.entry(4), "orbits", Value::Null);
    played.only(4, Unprovable);

    let mut played = Played::solved();
    played.forget("file.document.save_as", 1);
    played.only(4, Failed);
}

#[test]
fn line_4_allows_ten_inputs_from_a_finished_orbit_to_the_next_preview() {
    let play = |solution: &[Step], steps: &[Step]| Played::new(solution, steps, false);
    let large = Step::Star(21, 0);
    let both = [MIDDLE, large];
    // The key that starts the tool is one, and a name that is typed and confirmed is one.
    play(&both, &[MIDDLE, Step::Keys(8), Step::Note, large]).lines([Passed; 4]);
    play(&both, &[MIDDLE, Step::Keys(9), Step::Note, large]).only(4, Failed);
    // The next orbit was begun before, so nobody knows that this preview is its first.
    let begun = [Step::Star(21, 1), MIDDLE, large];
    play(&begun, &[begun[0], MIDDLE, Step::Keys(10), large]).only(4, Unprovable);
    // Behind the last orbit there is no next one.
    play(&both, &[MIDDLE, large, Step::Keys(20), Step::Preview(21, 0)]).lines([Passed; 4]);
}

/// Only the first preview in the next orbit ends the count: not a trial of the tool on the orbit that is finished, not a correction there,
/// and none on a practice copy, even with the word that comes next.
#[test]
fn line_4_counts_on_over_a_preview_that_is_not_in_the_next_orbit() {
    let large = Step::Star(21, 0);
    let play = |between: &[Step], keys: usize| Played::new(&[MIDDLE, large], &[&[MIDDLE], between, &[Step::Keys(keys), large]].concat(), false);
    let nothing = |keys: usize| {
        let mut played = play(&[Step::Preview(22, 7)], keys);
        set(played.rows.iter_mut().filter(|r| is(r, "previews")).nth(1).unwrap(), "actions", int(0));
        played
    };
    // Each with the inputs that it takes itself. The key that starts the tool for the next orbit is one more.
    for (name, between, own) in [
        ("a trial", &[Step::Preview(22, 1)][..], 1), ("a correction that is taken back", &[Step::Star(22, 5), Step::Undo], 3),
        ("a saved macro", &[Step::Saved(&[(22, 7)]), Step::Preview(22, 7)], 2), ("a practice copy", &[Step::Practised(21, 0)], 1),
    ] {
        let last = |keys: usize| play(between, keys).judge().lines[3];
        assert_eq!([9 - own, 10 - own].map(last), [Passed, Failed], "{name}");
    }
    assert_eq!([8, 9].map(|keys| nothing(keys).judge().lines[3]), [Passed, Failed], "a word that moves nothing");
    // The first preview in the next orbit ends it, whether it is committed or not.
    play(&[Step::Preview(21, 0)], 20).lines([Passed; 4]);
    play(&[Step::Keys(9), Step::Preview(21, 0)], 20).lines([Passed; 4]);
    play(&[Step::Keys(10), Step::Preview(21, 0)], 20).only(4, Failed);
}

/// The record has the digest of a preview's word. Where no other row has that word, nobody knows which orbit it moves, and the count can
/// have ended there or not.
#[test]
fn line_4_tells_where_nobody_knows_the_orbit_of_a_preview() {
    let large = Step::Star(21, 0);
    let play = |steps: &[Step]| Played::new(&[MIDDLE, large], &[&[MIDDLE], steps, &[large]].concat(), false);
    let unsure = |steps: &[Step], why: &str| {
        let judged = play(steps).only(4, Unprovable);
        assert!(judged.open.iter().any(|open| open.contains("nobody knows whether preview") && open.contains(why)), "{:?}", judged.open);
        judged
    };
    let strange = Step::Preview(22, 7);
    let judged = unsure(&[Step::Keys(2), strange, Step::Keys(7)], "the journal has its word nowhere");
    let line = &v(&judged.facts, "transitions").as_array().unwrap()[1];
    assert_eq!((v(line, "inputs"), v(v(line, "doubt"), "inputs"), v(line, "elsewhere")), (&int(11), &int(3), &int(0)));
    // Up to the one that is known there are ten, so it does not matter. Or there were more than ten up to the unknown one.
    play(&[Step::Keys(2), strange, Step::Keys(6)]).lines([Passed; 4]);
    play(&[Step::Keys(10), strange]).only(4, Failed);
    // It works on both orbits, the one that is finished and the one that is open.
    let both = Step::Tried(&[(22, 7), (21, 3)]);
    unsure(&[Step::Saved(&[(22, 7), (21, 3)]), both, Step::Keys(8)], "it moves the finished orbit 22 as well as the open orbit 21");
}

/// A preview ends the count only where the orbits stand as the commit left them that finished one. The solver can have taken that commit back,
/// or made another one on the finished orbit, and then nobody knows whether they were in the next orbit already.
#[test]
fn line_4_counts_on_over_a_preview_on_a_state_without_the_finished_orbit() {
    let (large, next) = (Step::Star(21, 0), Step::Preview(21, 0));
    let play = |steps: &[Step]| Played::new(&[MIDDLE, large], &[&[MIDDLE], steps, &[large]].concat(), false);
    let unsure = |played: &Played| {
        let judged = played.only(4, Unprovable);
        let why = "on the state that it was made on, that commit did not stand or a later one had moved a finished orbit";
        assert!(judged.open.iter().any(|open| open.contains("nobody knows whether preview") && open.contains(why)), "{:?}", judged.open);
    };
    // With ten inputs in all it does not matter, and with more than ten up to that preview it does not help.
    play(&[Step::Undo, next, Step::Redo, Step::Keys(6)]).lines([Passed; 4]);
    unsure(&play(&[Step::Undo, next, Step::Redo, Step::Keys(7)]));
    play(&[Step::Undo, Step::Keys(9), next, Step::Redo]).only(4, Failed);
    play(&[Step::Undo, Step::Redo, next, Step::Keys(20)]).lines([Passed; 4]);
    play(&[Step::Star(22, 5), next, Step::Undo, Step::Keys(5)]).lines([Passed; 4]);
    unsure(&play(&[Step::Star(22, 5), next, Step::Undo, Step::Keys(6)]));
    // The row says itself on which state it was made.
    for (key, to) in [("state", hash("another state")), ("order", Value::Null), ("order", int(1))] {
        let mut played = play(&[next, Step::Keys(9)]);
        played.lines([Passed; 4]);
        set(played.rows.iter_mut().filter(|r| is(r, "previews")).nth(1).unwrap(), key, to);
        unsure(&played);
    }
    // Nobody knows it of the first preview, but the second one is known, on a commit that moved the open orbit alone.
    let stars = [MIDDLE, large, Step::Star(21, 5)];
    let mut played = Played::new(&stars, &stars, false);
    set(played.rows.iter_mut().filter(|r| is(r, "previews")).nth(1).unwrap(), "state", hash("another state"));
    assert_eq!(played.judge().lines[3], Passed);
    // A commit between them that leaves the finished orbits alone changes nothing. Orbit 26 is not in run 1's bar.
    let other = Step::Star(26, 0);
    Played::new(&[MIDDLE, other, large], &[MIDDLE, other, next, Step::Keys(20), large], false).lines([Passed; 4]);
}

/// A star on orbit 29 moves six pieces of orbit 26 as well, which is no factor there. So it is work on orbit 29.
#[test]
fn a_correction_that_moves_the_next_orbit_in_passing_does_not_end_the_count() {
    let steps = |keys: usize| [Step::Star(29, 0), Step::Preview(29, 0), Step::Keys(keys), Step::Star(26, 0)];
    let judge = |keys: usize| {
        let mut played = Played::new(&[Step::Star(29, 0), Step::Star(26, 0)], &steps(keys), false);
        played.run = "run2";
        played.judge()
    };
    let told = |judged: &Judged| judged.failed.iter().chain(&judged.open).filter(|why| why.contains("automation")).cloned().collect::<Vec<_>>();
    assert_eq!(told(&judge(8)), [""; 0]);
    let judged = judge(9);
    assert_eq!(told(&judged), ["line 4: automation: 11 inputs from commit 2, which finished an orbit, to the first preview that can be in the next one, and 10 are allowed"]);
    assert!(judged.failed.contains(&told(&judged)[0]));
    let line = v(&judged.facts, "transitions").as_array().unwrap().iter().find(|line| v(line, "preview") != &Value::Null).unwrap();
    assert_eq!((v(line, "elsewhere"), v(v(line, "preview"), "moves"), v(v(line, "preview"), "commit")), (&int(1), &ints(&[26, 30]), &int(3)));
}

/// The window makes a preview by itself when it mixes a new solve, also when it goes on with that after a restart. It is no preview of the
/// next orbit, so it does not end the count.
#[test]
fn line_4_counts_on_over_a_preview_on_another_solve() {
    let large = Step::Star(21, 0);
    for (genesis, outcome) in [("another solve", Failed), ("this solve", Passed)] {
        let mut played = Played::new(&[MIDDLE, large], &[MIDDLE, Step::Keys(9), Step::Note, large], false);
        played.only(4, Failed);
        set(&mut played.rows[0], "genesis", hash("this solve"));
        // Right after the commit that finished the first orbit.
        let done = played.rows.iter().position(|r| is(r, "action")).unwrap() + 1;
        let at = v(&played.rows[done - 1], "at").as_i64().unwrap() + 1;
        let own = |kind: &str, mut row: Value| {
            for (key, to) in [("at", Value::Int(at)), ("from", text("host")), ("kind", text(kind)), ("launch", int(1)), ("opening", int(2)), ("seq", Value::Int(at))] {
                set(&mut row, key, to);
            }
            row
        };
        // Its word is that of the next orbit, so only the solve tells the two apart.
        let next = v(played.entries.iter().rfind(|e| is(e, "word")).unwrap(), "literal").clone();
        let preview = object([("id", int(9001)), ("last", next), ("order", int(2)), ("state", v(&played.entries[1], "after").clone())]);
        let rows = [own("opening", object([("epoch", int(2)), ("genesis", hash(genesis))])), own("previews", preview)];
        played.rows.splice(done..done, rows);
        assert_eq!(played.judge().lines[3], outcome, "{genesis}");
    }
}

/// The lines of the ledger: the orbit, the action that finished it, the next orbit, the action that named it, the commit that took the
/// first preview, the inputs between, and why the change is missing.
fn ledger(judged: &Judged) -> Vec<[Value; 7]> {
    let lines = v(&judged.facts, "transitions").as_array().unwrap();
    let within = |line: &Value, key: &str, of: &str| v(line, key).get(of).cloned().unwrap_or(Value::Null);
    lines.iter().zip(1..).map(|(line, change)| {
        assert_eq!(v(line, "change"), &Value::Int(change));
        let [orbit, next, inputs, missing] = ["orbit", "next", "inputs", "missing"].map(|key| v(line, key).clone());
        [orbit, within(line, "finished_by", "number"), next, within(line, "named_by", "number"), within(line, "preview", "commit"), inputs, missing]
    }).collect()
}

#[test]
fn the_ledger_tells_each_change_of_the_orbit_from_the_record() {
    let large = Step::Star(21, 0);
    let steps = [SMALL, Step::Lock(&[6]), Step::Switch(22), Step::Keys(2), MIDDLE, Step::Lock(&[6, 22]), large];
    let judged = Played::new(&[SMALL, MIDDLE, large], &steps, false).lines([Passed; 4]);
    // The keys of the lock and of the switch, two more, and the one that starts the tool. The word itself names the last orbit.
    let told: Vec<_> = ledger(&judged).iter().map(|line| ints(&line[..6].iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>())).collect();
    assert_eq!(told, [ints(&[6, 2, 22, 4, 5, 5]), ints(&[22, 5, 21, 7, 7, 2])]);
    assert!(ledger(&judged).iter().all(|line| line[6] == Value::Null));
    let lines = v(&judged.facts, "transitions").as_array().unwrap();
    for (line, (locks, then, row)) in lines.iter().zip([(&[][..], &[6][..], "orbit.switch"), (&[6], &[6, 22], "operation.execute")]) {
        assert_eq!((v(line, "locks"), v(v(line, "preview"), "locks")), (&ints(locks), &ints(then)));
        assert_eq!((v(v(line, "named_by"), "row"), v(v(line, "finished_by"), "row")), (&text(row), &text("operation.execute")));
        // The first word brings many pieces of the two other orbits home as well.
        assert_eq!((v(line, "begun_before"), v(line, "rows_lost")), (&Value::Bool(true), &Value::Bool(false)));
    }
    let fresh = Played::new(&[MIDDLE, large], &[MIDDLE, large], false).lines([Passed; 4]);
    assert_eq!(v(&v(&fresh.facts, "transitions").as_array().unwrap()[1], "begun_before"), &Value::Bool(false));
}

#[test]
fn the_ledger_names_the_next_orbit_by_what_stood_at_its_first_preview() {
    let large = Step::Star(21, 0);
    let named = |steps: &[Step]| {
        let judged = Played::new(&[SMALL, MIDDLE, large], &[&[SMALL], steps, &[MIDDLE, large]].concat(), false).judge();
        let line = ledger(&judged).swap_remove(0);
        [line[2].clone(), line[3].clone()].map(|v| v.as_i64())
    };
    let piece = |orbit: usize| kernel().orbit_buffers(orbit).unwrap()[0];
    // The word works on orbit 22 in each of them. It counts only where nothing else stands.
    assert_eq!(named(&[]), [Some(22), Some(3)]);
    assert_eq!(named(&[Step::Switch(6)]), [Some(22), Some(4)], "that orbit is finished");
    assert_eq!(named(&[Step::Switch(22), Step::Switch(21)]), [Some(21), Some(4)], "the last switch");
    for (record, key) in [("solving/target", "piece"), ("solving/buffer/a", "position"), ("solving/buffer/b", "position")] {
        let place = Step::Place(record, key, piece(21));
        assert_eq!(named(&[place]), [Some(21), Some(3)], "{record}");
        assert_eq!(named(&[Step::Switch(22), place]), [Some(22), Some(3)], "{record} beside the work orbit");
        assert_eq!(named(&[place, Step::Place(record, "nothing", 0)]), [Some(22), Some(5)], "{record} was let go");
    }
    // The star on orbit 34 brings 21 pieces of orbit 33 home by the way, and works on 34.
    let steps = [Step::Star(1, 0), Step::Star(34, 0)];
    let mut whole = Played::new(&steps, &steps, false);
    whole.run = "run2";
    assert_eq!(ledger(&whole.judge())[32][..4], [1, 2, 34, 3].map(int));
    // The name is the solver's own, and what the preview moves is told beside it.
    let other = Played::new(&[SMALL, MIDDLE, large], &[SMALL, Step::Switch(21), MIDDLE, large], false).judge();
    let line = &v(&other.facts, "transitions").as_array().unwrap()[0];
    assert_eq!((v(line, "next"), v(v(line, "preview"), "moves")), (&int(21), &ints(&[22])));
    // A name from behind the preview names nothing, and none outlives the solve in which it was given.
    let steps = [Step::Star(6, 0), Step::Preview(22, 1), Step::Switch(21), MIDDLE, large];
    let late = Played::new(&[SMALL, MIDDLE, large], &steps, false).judge();
    assert_eq!(ledger(&late)[0][2..5], [int(22), Value::Null, Value::Null], "by its own word, which no commit took from it");
    let mut mixed = Played::new(&[SMALL, MIDDLE, large], &[Step::Switch(21), SMALL, MIDDLE, large], false);
    assert_eq!(ledger(&mixed.judge())[0][2], int(21));
    set(mixed.entry(3), "origin", object([("kind", text("scramble"))]));
    assert_eq!(ledger(&mixed.judge())[0][2], int(22));
}

#[test]
fn the_ledger_names_a_change_that_did_not_happen_as_missing() {
    let large = Step::Star(21, 0);
    let all = [SMALL, MIDDLE, large];
    let missing = |solution: &[Step], steps: &[Step]| -> Vec<String> {
        let lines = ledger(&Played::new(solution, steps, false).judge());
        lines.iter().map(|line| line[6].as_str().unwrap_or("").to_owned()).collect()
    };
    let few = "only 1 of 3 orbits were finished";
    let after = |commit: usize| format!("no preview after commit {commit} is known to be in the next orbit");
    assert_eq!(missing(&all, &[SMALL]), [&after(2), few]);
    assert_eq!(missing(&all, &[SMALL, MIDDLE]), ["", &after(3)]);
    assert_eq!(missing(&all, &[SMALL, MIDDLE, Step::Preview(22, 1), Step::Preview(21, 5)]), ["", &after(3)]);
    assert_eq!(missing(&all, &[]), ["only 0 of 3 orbits were finished"; 2], "nothing was done");
    assert_eq!(missing(&[MIDDLE, large], &[MIDDLE, large]), ["the orbit was right before the solver's first action", ""]);
    let both = Step::Stars(&[(6, 0), (22, 1)]);
    assert_eq!(missing(&all, &[both, large]), ["action 2 finished the next orbit too", ""]);
    let again = [SMALL, MIDDLE, Step::Star(22, 2), Step::Return, large];
    assert_eq!(missing(&all, &again), ["", "action 5 is no commit, so nobody counted the inputs behind it"]);
}

/// The steps that count are those of the line on which the solver stands at the end. What was done on another one was made all the same.
#[test]
fn a_solve_over_its_lines_counts_along_the_one_at_its_end() {
    let (solved, wrong) = ([SMALL, MIDDLE], Step::Star(22, 5));
    let play = |steps: &[Step]| Played::new(&solved, steps, false);
    // The scramble is action 1. An honest solve leaves a try, goes back to its own steps and to the finished end, where the puzzle is solved
    // as it was before the scramble. They need not take over the line on which they finish.
    for steps in [
        &[wrong, Step::Open(1), SMALL, MIDDLE][..],
        &[SMALL, wrong, Step::Select(2), MIDDLE],
        &[SMALL, Step::Open(2), wrong, Step::Select(2), MIDDLE],
        &[SMALL, MIDDLE, wrong, Step::Select(3)],
        &[SMALL, MIDDLE, Step::Select(1), Step::Select(3)],
        &[SMALL, MIDDLE, Step::Open(1), SMALL, Step::Select(3)],
    ] {
        let judged = play(steps).lines([Passed; 4]);
        let made = steps.iter().filter(|step| matches!(step, Step::Star(..))).count();
        assert_eq!(v(&judged.facts, "commit_count"), &int(made));
        let commits = v(&judged.facts, "commits").as_array().unwrap();
        assert_eq!(commits.iter().filter(|commit| v(commit, "undone") == &Value::Bool(true)).count(), made - 2);
    }
    // A finished line that was left finishes nothing.
    for steps in [&[SMALL, MIDDLE, Step::Select(2)][..], &[SMALL, MIDDLE, Step::Open(1)], &[SMALL, MIDDLE, Step::Select(1), wrong]] {
        let judged = play(steps).judge();
        assert_eq!((judged.outcome, judged.lines[2], judged.lines[3]), (Failed, Failed, Failed));
        let why = "line 4: orbit 22 is not right at the end";
        assert!(judged.failed.iter().any(|told| told == why), "{:?}", judged.failed);
    }
    // Turns by hand on a line that was left are as many as if they were taken back.
    let turns = |rounds: usize| {
        let round = |at: usize| [Step::Turn(5), Step::Select(at)];
        play(&[SMALL].into_iter().chain((0..rounds).flat_map(|_| round(2))).chain([MIDDLE]).collect::<Vec<_>>())
    };
    let judged = turns(1).only(3, Unprovable);
    assert_eq!((turns(1).count(&judged, "handwork"), v(&judged.facts, "commit_count")), ([1, 1], &int(3)));
    turns(4).only(3, Failed);
}

/// To go to a step that the start stands on, or beside it, takes back what the start had as an undo does.
#[test]
fn line_2_lets_no_move_to_a_line_leave_the_start() {
    for step in [Step::Select(0), Step::Open(0)] {
        let judged = Played::new(&[SMALL, MIDDLE], &[SMALL, step, Step::Select(2), MIDDLE], false).only(2, Failed);
        assert!(judged.failed.iter().any(|why| why == "line 2: action 3 took back what the start had"), "{:?}", judged.failed);
    }
}

/// A count that nobody can make is not a kept threshold.
#[test]
fn line_4_tells_where_nobody_knows_the_inputs_to_the_next_preview() {
    let large = Step::Star(21, 0);
    let both = [MIDDLE, large];
    let mut played = Played::new(&both, &[MIDDLE, Step::Keys(10), large], false);
    played.only(4, Failed);
    // The driver's row of the last input before the next preview is unknown.
    let next = played.rows.iter().filter(|r| is(r, "previews")).nth(1).and_then(|r| v(r, "at").as_i64()).unwrap();
    let last = played.choices.iter_mut().rfind(|r| is(r, "press") && v(r, "at").as_i64().unwrap() <= next).unwrap();
    set(last, "row", Value::Null);
    played.only(4, Unprovable);
    // Or it lies before the commit, and then nothing was counted.
    let last = played.choices.iter_mut().rfind(|r| is(r, "press") && v(r, "at").as_i64().unwrap() <= next).unwrap();
    set(last, "row", int(1));
    played.only(4, Unprovable);
    // The orbit is right again by the return to a checkpoint, which is no commit.
    let again = [MIDDLE, Step::Star(22, 2), Step::Return];
    let play = |rest: &[Step]| Played::new(&both, &[&again, rest].concat(), false);
    play(&[Step::Keys(10), large]).only(4, Unprovable);
    // Behind the last orbit there is nothing to count. A fourth orbit is none of run 1.
    let more = [MIDDLE, large, Step::Star(23, 0)];
    Played::new(&more, &[large, MIDDLE, Step::Star(22, 2), Step::Return, Step::Keys(20)], false).lines([Passed; 4]);
}

/// The solved puzzle is also where the scramble began. A return ends there without taking anything of the start back where the solver
/// had saved the checkpoint, and by that had solved the puzzle before.
#[test]
fn a_return_to_the_solvers_own_solved_checkpoint_takes_nothing_of_the_start() {
    let solved = [SMALL, MIDDLE];
    let play = |rest: &[Step]| Played::new(&solved, &[&solved, rest].concat(), false);
    let away = [Step::Star(22, 5), Step::Return];
    let own = play(&[Step::Mark, away[0], away[1]]);
    own.lines([Passed; 4]);
    // No checkpoint was there, or it was saved later or somewhere else.
    for (name, steps) in [
        ("none", vec![away[0], away[1]]), ("later", vec![away[0], away[1], Step::Mark]),
        ("elsewhere", vec![away[0], Step::Mark, away[1]]),
    ] {
        let judged = play(&steps).judge();
        assert!(judged.lines[1] == Failed && judged.failed.iter().any(|why| why.contains("took back what the start had")), "{name}: {:?}", judged.failed);
    }
    // The start had such a checkpoint too, and the journal does not say which of the two the return named.
    let mut both = own;
    let mut first = both.entries.iter().find(|e| v(e, "row") == &text("session.checkpoint.save")).unwrap().clone();
    ["head", "number"].into_iter().for_each(|key| set(&mut first, key, int(0)));
    both.entries.insert(0, first);
    both.only(2, Unprovable);
}

#[test]
fn another_run_is_held_against_the_whole_puzzle() {
    let mut played = Played::solved();
    for run in ["run2", "run10"] {
        played.run = run;
        let judged = played.lines([Passed, Passed, Unprovable, Failed]);
        assert_eq!(judged.failed.len(), 32);
        assert_eq!(ledger(&judged).len(), 34);
    }
    // A part of run 1 has its own name and the bar of run 1.
    played.run = "run1b";
    played.lines([Passed; 4]);
}

#[test]
fn nothing_done_fails() {
    let judged = Played::new(&[SMALL], &[], false).lines([Failed; 4]);
    assert!(judged.failed.contains(&"line 3: nothing was done on the puzzle".to_owned()), "{:?}", judged.failed);
}
