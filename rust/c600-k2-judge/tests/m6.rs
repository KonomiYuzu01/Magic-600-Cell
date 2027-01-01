//! M6 and M10 with real solves and a closed world on disk. Only what would require a window, the two streams and the picture matches, is
//! written here, as the program and the driver write it.
mod support;
mod attack;
use c600_command::{CheckedFile, LogFormat, Table, WHOLE_SESSION};
use c600_digest::sha256_hex;
use c600_k2_judge::m1::{Outcome::{self, *}, Picture};
use c600_k2_judge::m6::{kept, m10, m6, Kept, Place};
use c600_session::{documents::{DocumentStore, FsFiles}, journal::scan, NOTES};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use support::*;

const COPY: u64 = (1 << 32) | 1;
const SOURCE: &str = "edition \"6cs-1\";\nmodule mine requires [];\nexport command two() -> record { id: Text } effects [preview] {\n    return first(); // the pair\n}\n";

const OLD: &str = "edition \"6cs-1\";\nmodule mine requires [];\nexport command two() -> record { id: Text } effects [preview] {\n    return first(); // to do\n}\n";

fn int(n: u64) -> Value { Value::Int(n as i64) }
fn hash(s: &str) -> Value { text(&sha256_hex(s.as_bytes())) }
fn is(r: &Value, kind: &str) -> bool { r.get("kind") == Some(&text(kind)) }
fn num(r: &Value, key: &str) -> u64 { v(r, key).as_i64().unwrap() as u64 }
fn list(items: impl IntoIterator<Item = Value>) -> Value { Value::Array(items.into_iter().collect()) }

fn frames(folder: &Path) -> Vec<Value> {
    scan(&fs::read(folder.join("journal")).unwrap()).payloads.iter().map(|p| json::parse(p).unwrap()).collect()
}

fn genesis(folder: &Path) -> Value { hash(&frames(folder)[0].canonical()) }

/// The rows of a unit as they come, with one clock and every number that the program counts.
#[derive(Default)]
struct Window {
    rows: Vec<Value>,
    driver: Vec<Value>,
    pictures: Vec<Picture>,
    log: Vec<Value>,
    launch: u64,
    at: u64,
    seqs: BTreeMap<u64, u64>,
    count: u64,
    look: u64,
    revision: u64,
    previews: u64,
    frame: u64,
}

impl Window {
    fn next(&mut self) -> u64 { self.count += 1; self.count }

    fn body<const N: usize>(&mut self, from: &str, kind: &str, launch: u64, fields: [(&str, Value); N]) -> Value {
        self.at += 1;
        let seq = self.seqs.entry(launch << 1 | u64::from(from == "driver")).or_default();
        *seq += 1;
        let Value::Object(mut row) = object(fields) else { unreachable!() };
        let head = [("from", text(from)), ("kind", text(kind)), ("launch", int(launch)), ("at", int(self.at)), ("seq", int(*seq))];
        row.extend(head.map(|(k, v)| (k.to_owned(), v)));
        Value::Object(row)
    }

    fn host<const N: usize>(&mut self, kind: &str, fields: [(&str, Value); N]) {
        let row = self.body("host", kind, self.launch, fields);
        self.rows.push(row);
    }

    fn choose<const N: usize>(&mut self, kind: &str, fields: [(&str, Value); N]) {
        let parent = self.launch >> 32;
        let row = self.body("driver", kind, if parent == 0 { self.launch } else { parent }, fields);
        self.driver.push(row);
    }

    /// A picture that the solver gets. `journal` is how many frames the journal of the main solve had by then.
    fn show(&mut self, journal: u64) {
        self.frame += 1;
        self.look += 1;
        let (frame, look, revision, previews) = (self.frame, self.look, self.revision, self.previews);
        let key = [("epoch", int(1)), ("id", int(1)), ("row", int(1)), ("frame", int(frame))];
        let [a, b, c, d] = key.clone();
        self.host("frame", [a, b, c, d, ("order", int(revision)), ("previews", int(previews)), ("state", hash("home")), ("actions", int(1))]);
        self.host("delivery", key);
        if previews != 0 { self.host("look", [("previews", int(previews))]) }
        self.log.push(object([("kind", text("seen")), ("copy", Value::Bool(self.launch >> 32 != 0))]));
        let row = self.log.len() as u64;
        self.choose("look", [("look", int(look)), ("frame", hash(&look.to_string())), ("row", int(row))]);
        self.pictures.push((look, hash(&look.to_string()), [1, 1, 1, frame], journal));
    }

    /// One press of the solver on the last picture.
    fn press(&mut self) -> u64 {
        let (press, look) = (self.next(), self.look);
        self.choose("delivery", [("delivery", int(press)), ("look", int(look))]);
        self.choose("decision", [("decision", int(press)), ("delivery", int(press)), ("handed", int(press))]);
        self.choose("press", [("press", int(press)), ("decision", int(press)), ("keys", int(1))]);
        self.host("press", [("id", int(press))]);
        press
    }

    /// The solver sends the command `name`, whose work goes on until its `end`.
    fn send(&mut self, name: &str) -> (u64, u64) {
        let press = self.press();
        let id = self.next();
        let previews = if name == "operation.execute" { std::mem::take(&mut self.previews) } else { 0 };
        self.host("begin", [("work", text("dispatch")), ("id", int(id)), ("opening", int(1)), ("command", hash(&id.to_string()))]);
        self.host("dispatch", [
            ("id", int(id)), ("row", hash(name)), ("press", int(press)), ("events", int(0)), ("previews", int(previews)),
            ("look", int(0)), ("decision", int(0)),
        ]);
        (id, press)
    }

    fn end(&mut self, work: &str, id: u64, fate: &str) {
        self.host("end", [("work", text(work)), ("id", int(id)), ("fate", text(fate))]);
    }

    fn done(&mut self, press: u64) {
        self.choose("pressed", [("press", int(press)), ("events", int(1)), ("outcome", text("done"))]);
    }

    fn command(&mut self, name: &str, fate: &str) {
        let (id, press) = self.send(name);
        self.end("dispatch", id, fate);
        self.done(press);
    }

    /// A command that a job works on, which tells what `during` says.
    fn job(&mut self, name: &str, during: impl FnOnce(&mut Self, u64)) {
        let (id, press) = self.send(name);
        let job = self.next();
        self.end("dispatch", id, "running");
        self.done(press);
        self.host("begin", [("work", text("job")), ("id", int(job)), ("opening", int(1)), ("command", hash(&id.to_string()))]);
        during(self, job);
        self.end("job", job, "completed");
    }

    /// A step of the journal, `e` of its report. The next picture shows it.
    fn step(&mut self, e: &Value) {
        let (id, press) = self.send(v(e, "row").as_str().unwrap());
        self.host("action", [("work", text("dispatch")), ("id", int(id)), ("order", v(e, "number").clone()), ("state", v(e, "after").clone())]);
        self.end("dispatch", id, "committed");
        self.done(press);
        self.adopt(num(e, "number"), v(e, "after"));
    }

    fn adopt(&mut self, order: u64, state: &Value) {
        self.revision = self.next();
        let id = int(self.revision);
        self.host("handed", [("opening", int(1)), ("order", int(order)), ("id", id.clone())]);
        self.host("done", [("id", id), ("state", state.clone())]);
    }

    fn unsaved(&mut self, end: u64) {
        self.host("state", [("opening", int(1)), ("end", int(end)), ("state", hash(&sha256_hex(SOURCE.as_bytes())))]);
    }

    fn open(&mut self, launch: u64, epoch: &Value, genesis: Value, last: u64, state: &Value) {
        self.launch = launch;
        self.host("opening", [("opening", int(1)), ("epoch", epoch.clone()), ("genesis", genesis)]);
        self.unsaved(0);
        self.adopt(last, state);
    }

    fn close(&mut self) {
        self.unsaved(1);
        self.host("closing", [("opening", int(1))]);
        self.host("stop", [("lost", int(0))]);
        if self.launch >> 32 == 0 {
            let row = self.body("driver", "exit", self.launch, [("code", int(0))]);
            self.rows.push(row);
        }
    }

    fn types(&mut self, line: &str) {
        self.log.push(object([("kind", text("input")), ("action", object([("do", text("type")), ("text", text(line))]))]));
    }
}

/// A judged unit, of which a test then changes one thing.
#[derive(Clone)]
struct Unit {
    report: Value,
    rows: Vec<Value>,
    driver: Vec<Value>,
    pictures: Vec<Picture>,
    initial: Value,
    kept: Kept,
}

impl Unit {
    fn m6(&self) -> (Outcome, [Outcome; 6]) {
        m6(&self.report, &self.rows, &self.driver, &self.pictures, Ok(&self.initial), &self.kept)
    }

    fn m10(&self) -> (Outcome, [Outcome; 6]) {
        m10(&self.report, &self.rows, &self.driver, &self.pictures, Ok(&self.initial), &self.kept)
    }

    /// The commands of the row `name`, by their place in the stream.
    fn sent(&self, name: &str) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| is(&self.rows[i], "dispatch") && v(&self.rows[i], "row") == &hash(name)).collect()
    }

    /// Takes the command at `place` out of the stream, as if it had not been given.
    fn unsent(&mut self, place: usize) {
        let (id, launch) = (v(&self.rows[place], "id").clone(), v(&self.rows[place], "launch").clone());
        self.rows.retain(|r| r.get("work") != Some(&text("dispatch")) && !is(r, "dispatch") || r.get("id") != Some(&id) || r.get("launch") != Some(&launch));
    }

    fn without(&mut self, kind: &str) { self.rows.retain(|r| !is(r, kind)) }
}

fn entries(report: &mut Value) -> &mut Vec<Value> {
    let Value::Array(entries) = change(report, "entries") else { panic!() };
    entries
}

/// The result of a line alone: every other one still holds.
fn only(line: usize, outcome: Outcome) -> (Outcome, [Outcome; 6]) {
    let mut lines = [Passed; 6];
    lines[line - 1] = outcome;
    (outcome, lines)
}

fn write(path: PathBuf, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn below(root: &Path) -> Vec<(String, PathBuf)> {
    let files = tree(root).into_keys().filter(|path| path.is_file());
    files.map(|path| (path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/"), path)).collect()
}

/// The seals of all files of the world, as the driver writes them.
fn sealed(world: &Path) -> Value {
    let seal = |path: &PathBuf| { let bytes = fs::read(path).unwrap(); list([int(bytes.len() as u64), text(&sha256_hex(&bytes))]) };
    Value::Object(below(world).iter().map(|(name, path)| (name.clone(), seal(path))).collect())
}

fn started(root: &Path) -> Value {
    let files = below(root);
    let rows: BTreeMap<_, _> = files.iter().map(|(name, path)| (name, text(&sha256_hex(&fs::read(path).unwrap())))).collect();
    hash(&list(rows.into_iter().map(|(name, sha)| list([text(name), sha]))).canonical())
}

fn close(solve: Solve) -> Value {
    let Value::Object(mut seal) = solve.close() else { panic!() };
    seal.insert("start".into(), int(0));
    Value::Object(seal)
}

// ----- M6 -----

fn block_of(source: &str) -> String {
    let module = object([("role", text("source")), ("sha256", hash(source))]);
    let producer = object([("kind", text("program")), ("entry", text("two")), ("module", module)]);
    object([("author", text("own")), ("producer", producer)]).canonical() + "\n"
}

/// The line that the program keeps of a word that a run of `source` handed out.
fn handed(literal: &Value, source: &str) -> String {
    let line = [("block", text(&block_of(source))), ("document", text("mine.6cs")), ("v", int(1)), ("words", list([literal.clone()]))];
    object(line).canonical() + "\n"
}

/// A solve with a copy whose two steps before its first opening have no note, as the program leaves them.
fn trial(folder: &Path, session: &str, steps: impl FnOnce(&mut Solve)) -> Value {
    let mut trial = Solve::named(folder, session).starting();
    let confirmed = ("confirm", Value::Bool(true));
    trial.send("session.practice", object([("session", text(session)), ("fixture", text("digest")), confirmed]));
    trial.word(&[7]);
    drop(trial);
    fs::remove_file(folder.join(NOTES)).unwrap();
    let mut trial = Solve::open(folder);
    steps(&mut trial);
    close(trial)
}

/// A world with the original, which has three turns of its own, and with copies.
struct World {
    copy: Copy,
    solves: Vec<(String, PathBuf, Value)>,
}

impl World {
    fn new(name: &str) -> Self {
        let copy = Copy::new(name);
        let folder = copy.root.join("world/session");
        fs::create_dir(copy.root.join("world")).unwrap();
        let mut solve = Solve::new(&folder);
        for m in [1, 2, 5] { solve.word(&[m]) }
        let mut solve = solve.reopen();
        solve.resume();
        let seal = close(solve);
        Self { copy, solves: vec![("session".into(), folder, seal)] }
    }

    fn practised(&mut self, steps: impl FnOnce(&mut Solve)) {
        let name = format!("session-practice-{}", self.solves.len());
        let folder = self.copy.root.join("world").join(&name);
        let seal = trial(&folder, &name, steps);
        self.solves.push((name, folder, seal));
    }

    fn kept(&self) -> Result<Kept, c600_k2_judge::Failure> {
        let (world, start) = (self.copy.root.join("world"), self.copy.root.join("M6.json"));
        let (sealed, facts) = (sealed(&world), object([("history", int(3)), ("files_digest", hash("none"))]));
        let solves = self.solves.iter().map(|(name, folder, seal)| (name.as_str(), folder, seal)).collect();
        kept(&Place { world: &world, sealed: &sealed, start: &start, facts: &facts, log: &[], solves, main: 0, scratch: &self.copy.root })
    }

    fn report(&self) -> Value {
        let own = Copy { root: self.copy.root.join("judge"), folder: self.solves[0].1.clone() };
        fs::create_dir(&own.root).unwrap();
        own.judge(&self.solves[0].2, 0)
    }
}

/// The digest by which the program knows the word of the step `e` as the work of a program with this block.
fn draft(e: &Value, block: &str) -> Value {
    hash(&object([("letters", v(e, "steps").clone()), ("provenance", text(block))]).canonical())
}

/// The solver runs the tool of `source`, and the run proposes the word of the step `e`.
fn propose(w: &mut Window, e: &Value, source: &str) {
    w.job("tool.mine.two", |w, _| {
        w.previews = w.next();
        let id = int(w.previews);
        w.host("previews", [
            ("id", id), ("opening", int(1)), ("order", int(2)), ("command", draft(e, &block_of(source))), ("state", v(e, "before").clone()),
            ("last", v(e, "literal").clone()), ("actions", v(e, "effect_size").clone()),
        ]);
    });
}

fn saved_and_opened(w: &mut Window) {
    for name in ["file.document.save_as", "file.document.close", "file.document.open"] { w.command(name, "completed") }
}

/// How the solver came to the tool that they applied.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Straight,
    /// They ran it, changed a comment, saved it, opened it again and ran it once more, which proposed the same word.
    Mended,
    /// They gave a first copy up and did everything in a second one.
    Second,
}

fn build_practice(way: Way) -> Unit {
    let mut world = World::new(&format!("m6-practice-{}", way as u8));
    if way == Way::Second { world.practised(|_| ()) }
    world.practised(|trial| trial.word(&[1, 3]));
    let (_, folder, _) = world.solves.last().unwrap();
    let literal = v(v(frames(folder).last().unwrap(), "transaction"), "literal").clone();
    let old = if way == Way::Mended { handed(&literal, OLD) } else { String::new() };
    write(folder.join("handed"), (old + &handed(&literal, SOURCE)).as_bytes());
    let record = object([("entries", list([list([hash(SOURCE), text("own")])]))]);
    write(folder.join("workspace-record.json"), record.canonical().as_bytes());
    write(world.copy.root.join("world/files/mine.6cs"), SOURCE.as_bytes());
    let (report, mut kept) = (world.report(), world.kept().unwrap());
    let initial = v(actions(&report)[2], "after").clone();

    let mut w = Window::default();
    let journal = frames(&world.solves[0].1).len() as u64;
    let epoch = v(v(&report, "entries").as_array().unwrap().last().unwrap(), "epoch").clone();
    w.open(1, &epoch, genesis(&world.solves[0].1), 3, &initial);
    w.show(journal);
    let main = w.revision;
    for (k, copy) in kept.copies.iter().enumerate() {
        w.command("session.practice", "completed");
        w.host("copy", [("id", int(COPY + k as u64))]);
        let steps = actions(&copy.report);
        let epoch = v(v(&copy.report, "entries").as_array().unwrap().iter().find(|e| is(e, "epoch")).unwrap(), "epoch");
        w.open(COPY + k as u64, epoch, genesis(&world.solves[k + 1].1), 2, v(steps[1], "after"));
        w.show(journal);
        w.command("file.document.new", "completed");
        if let Some(&step) = steps.get(2) {
            let first = if way == Way::Mended { OLD } else { SOURCE };
            for line in first.lines() { w.types(line) }
            saved_and_opened(&mut w);
            if way == Way::Mended {
                propose(&mut w, step, OLD);
                w.show(journal);
                for line in SOURCE.lines() { w.types(line) }
                saved_and_opened(&mut w);
            }
            propose(&mut w, step, SOURCE);
            w.show(journal);
            w.step(step);
        }
        w.show(journal);
        // The window is gone before all keys of Alt+F4 went in.
        let (id, press) = w.send("app.exit");
        w.end("dispatch", id, "completed");
        w.close();
        w.choose("pressed", [("press", int(press)), ("events", int(1)), ("outcome", text("unknown"))]);
        (w.launch, w.revision) = (1, main);
        w.show(journal);
    }
    w.close();
    kept.log = w.log;
    Unit { report, rows: w.rows, driver: w.driver, pictures: w.pictures, initial, kept }
}

fn practice() -> Unit {
    static UNIT: OnceLock<Unit> = OnceLock::new();
    UNIT.get_or_init(|| build_practice(Way::Straight)).clone()
}

const HANDED: &str = "session-practice-1/handed";
const RECORD: &str = "session-practice-1/workspace-record.json";

/// Lets the one proposal be of another maker or word: its block has `new` for `old`, and its word is that of the applied step now.
fn proposal(unit: &mut Unit, old: &str, new: &str) {
    let block = block_of(SOURCE);
    assert!(block.contains(old));
    let block = block.replace(old, new);
    let line = String::from_utf8(unit.kept.files[HANDED].clone()).unwrap();
    let mut line = json::parse(line.trim_end().as_bytes()).unwrap();
    *change(&mut line, "block") = text(&block);
    unit.kept.files.insert(HANDED.into(), (line.canonical() + "\n").into_bytes());
    let made = draft(actions(&unit.kept.copies[0].report)[2], &block);
    *change(unit.rows.iter_mut().find(|r| is(r, "previews")).unwrap(), "command") = made;
}

#[test]
fn a_tool_that_was_tried_in_a_copy_passes_whole() {
    let unit = practice();
    assert_eq!(unit.kept.copies.len(), 1);
    assert_eq!(unit.m6(), (Passed, [Passed; 6]));
}

/// The same word has a line for each of its makers. A preview belongs to the one that it was made for, not to the first or the last.
#[test]
fn a_tool_that_was_mended_and_run_again_passes() {
    let unit = build_practice(Way::Mended);
    assert_eq!(unit.kept.files[HANDED].iter().filter(|&&b| b == b'\n').count(), 2);
    assert_eq!(unit.m6(), (Passed, [Passed; 6]));
    let mut later = practice();
    let literal = v(actions(&later.kept.copies[0].report)[2], "literal").clone();
    let line = String::from_utf8(later.kept.files[HANDED].clone()).unwrap() + &handed(&literal, OLD);
    later.kept.files.insert(HANDED.into(), line.into_bytes());
    assert_eq!(later.m6(), (Passed, [Passed; 6]), "another run handed it out after that");
    // Nobody applied the word, so its letters are not known, and either script can have made it.
    entries(&mut later.kept.copies[0].report).pop();
    assert_eq!(later.m6(), (Failed, [Passed, Passed, Unprovable, Unprovable, Failed, Passed]));
}

#[test]
fn a_second_copy_counts_after_one_that_was_given_up() {
    let unit = build_practice(Way::Second);
    assert_eq!(unit.kept.copies.len(), 2);
    assert_eq!(unit.m6(), (Passed, [Passed; 6]));
}

/// Of two copies that prove as much, the one counts whose own checks hold. What no copy may hold counts for both.
#[test]
fn the_checks_of_every_copy_count() {
    let unit = practice();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut other = unit.kept.copies[0].clone();
        let mut step = actions(&other.report)[2].clone();
        for (key, value) in [("number", int(4)), ("kind", text("undo")), ("row", text("session.undo"))] { *support::change(&mut step, key) = value }
        change(&mut step);
        entries(&mut other.report).push(step);
        other
    };
    let open = with(&|_| ());
    for copies in [[open.clone(), unit.kept.copies[0].clone()], [unit.kept.copies[0].clone(), open]] {
        let mut two = unit.clone();
        two.kept.copies = copies.to_vec();
        assert_eq!(two.m6(), (Passed, [Passed; 6]));
    }
    let mut back = unit.clone();
    back.kept.copies.insert(0, with(&|step| {
        let Value::Object(fields) = step else { panic!() };
        fields.insert("target".into(), int(2));
    }));
    assert_eq!(back.m6(), (Failed, [Passed; 6]));
}

#[test]
fn a_copy_keeps_the_common_rules() {
    // With `foreign` the notes of the copy end with a line that fits none of its actions.
    let answer = |name: &str, foreign: bool, steps: &dyn Fn(&mut Solve)| {
        let mut world = World::new(name);
        world.practised(steps);
        if foreign {
            let notes = world.solves.last().unwrap().1.join(NOTES);
            let kept = fs::read_to_string(&notes).unwrap_or_default();
            fs::write(notes, kept + "a line of nothing\n").unwrap();
        }
        world.kept().map(drop).map_err(|failure| (failure.exit, failure.detail))
    };
    let refused = |name: &str, steps: &dyn Fn(&mut Solve)| answer(name, false, steps).expect_err(name);
    let own = |trial: &mut Solve| trial.word(&[1, 3]);
    assert_eq!(answer("m6-own", false, &own), Ok(()));
    assert_eq!(answer("m6-own-foreign", true, &own), Err((4, "unmatched origin notes in the closed solve".into())));
    let import = |trial: &mut Solve| {
        let block = object([
            ("author", text("imported")), ("block", text("fp17/1")), ("declassified", list([])), ("depends", object([("read_state", text("no"))])),
            ("legacy", Value::Null), ("parts", list([])), ("pick", Value::Null), ("producer", object([("kind", text("import"))])), ("profile", text("none")),
        ]).canonical() + "\n";
        let word = [("record", text("stored/in")), ("payload", list([int(1), int(3)])), ("provenance", text(&block))];
        trial.send("workspace.set", object(word));
        trial.save("m", object([("record", text("stored/in"))]));
        trial.play_saved("m");
    };
    assert_eq!(refused("m6-imported", &import), (2, "unit used an imported macro".into()));
    // The import is proven whatever the other line says.
    assert_eq!(answer("m6-imported-foreign", true, &import), Err((2, "unit used an imported macro".into())));
    let back = refused("m6-taken-back", &|trial| trial.step("session.undo"));
    assert_eq!(back, (2, "action targeted a prepared entry".into()));
}

/// The solver tries something in a copy, goes back to where the practice began and tries something else, and then returns to the
/// first. The step where it began is a prepared one, and going there takes nothing back.
#[test]
fn a_copy_may_go_back_to_its_start_and_between_its_lines() {
    let select = |trial: &mut Solve, head| trial.send("session.branch.select", object([("head", int(head)), ("confirm", Value::Bool(true))]));
    let mut world = World::new("m6-lines");
    world.practised(|trial| {
        trial.word(&[1, 3]); // 3
        select(trial, 2);
        trial.word(&[5]); // 5
        select(trial, 3);
        trial.send("session.branch.open", object([("at", int(2))]));
        trial.word(&[9]);
    });
    let kept = world.kept().map_err(|failure| failure.detail).unwrap();
    let heads = actions(&kept.copies[0].report).into_iter().filter(|e| is(e, "branch")).map(|e| num(e, "head"));
    assert_eq!(heads.collect::<Vec<_>>(), [2, 3, 2]);
}

#[test]
fn a_practice_of_another_kind_or_none_is_no_practice_copy() {
    let mut other = practice();
    other.kept.copies[0].profile = "exploring".into();
    assert_eq!(other.m6(), only(1, Failed));
    let mut untold = practice();
    untold.without("copy");
    assert_eq!(untold.m6(), only(1, Unprovable));
    let mut none = practice();
    none.kept.copies.clear();
    none.rows.retain(|r| v(r, "launch") == &int(1));
    none.unsent(none.sent("session.practice")[0]);
    let (all, lines) = none.m6();
    assert_eq!((all, lines[0], lines[4], lines[5]), (Failed, Failed, Failed, Passed));
}

#[test]
fn a_source_has_to_be_typed_here() {
    let mut foreign = practice();
    let record = object([("entries", list([list([hash(SOURCE), text("import")])]))]);
    foreign.kept.files.insert(RECORD.into(), record.canonical().into_bytes());
    assert_eq!(foreign.m6(), only(2, Failed));

    // A line that the driver never put in: the program calls the text the solver's own, and nothing was pasted.
    let mut mended = practice();
    let typed = |r: &Value| r.get("action").and_then(|a| a.get("text")).and_then(Value::as_str).is_some_and(|t| t.contains("module"));
    mended.kept.log.iter_mut().find(|r| typed(r)).map(|r| *change(change(r, "action"), "text") = text("modul mine requires [];")).unwrap();
    assert_eq!(mended.m6(), (Passed, [Passed; 6]));
    let mut pasted = mended.clone();
    let key = object([("do", text("press")), ("key", text("V")), ("with", list([text("Ctrl")]))]);
    pasted.kept.log.push(object([("kind", text("input")), ("action", key)]));
    assert_eq!(pasted.m6(), only(2, Unprovable));
    mended.kept.files.remove(RECORD);
    assert_eq!(mended.m6(), only(2, Unprovable));
}

#[test]
fn a_run_counts_only_from_the_file_that_was_opened_again() {
    for name in ["file.document.close", "file.document.open"] {
        let mut unit = practice();
        unit.unsent(unit.sent(name)[0]);
        assert_eq!(unit.m6(), only(3, Failed), "{name}");
    }
    let mut other = practice();
    other.kept.files.insert("files/mine.6cs".into(), b"edition \"6cs-1\";".to_vec());
    other.kept.files.insert(SAVED.into(), open_script(SOURCE).canonical().into_bytes());
    assert_eq!(other.m6(), only(3, Failed), "it ran an unsaved text");
    let mut unsaid = practice();
    unsaid.unsent(unsaid.sent("file.document.save_as")[0]);
    assert_eq!(unsaid.m6(), only(3, Unprovable));
    // What was saved after the opening need not be what was opened.
    let mut later = practice();
    let place = later.rows.iter().position(|r| is(r, "copy")).unwrap();
    let mut again: Vec<Value> = later.rows.iter().filter(|r| r.get("id") == Some(v(&later.rows[later.sent("file.document.save_as")[0]], "id"))).cloned().collect();
    for r in &mut again {
        *change(r, "launch") = int(1);
        *change(r, "at") = int(100_000);
    }
    later.rows.splice(place..place, again);
    assert_eq!(later.m6(), only(3, Unprovable));
    let mut two = practice();
    two.kept.files.insert("files/other.6cs".into(), b"edition \"6cs-1\";".to_vec());
    assert_eq!(two.m6(), only(3, Unprovable), "no row says which file was opened");
}

/// A kept solve that has a script open and unsaved.
fn open_script(source: &str) -> Value {
    let document = object([("kind", text("script")), ("dirty", Value::Bool(true)), ("contents", object([("text", text(source))]))]);
    object([("payload", object([("log", object([("documents", list([document]))]))]))])
}

#[test]
fn a_proposal_has_to_be_of_the_own_module() {
    let mut foreign = practice();
    proposal(&mut foreign, r#""author":"own""#, r#""author":"import""#);
    assert_eq!(foreign.m6(), only(4, Failed));
    let mut other = practice();
    proposal(&mut other, r#""entry":"two""#, r#""entry":"three""#);
    assert_eq!(other.m6(), only(4, Failed));
    let mut unsaid = practice();
    unsaid.kept.files.remove(HANDED);
    let (all, lines) = unsaid.m6();
    assert_eq!((all, lines), (Unprovable, [Passed, Passed, Unprovable, Unprovable, Unprovable, Passed]));
}

#[test]
fn a_proposal_is_used_once_with_two_turns() {
    let mut three = practice();
    let commit = entries(&mut three.kept.copies[0].report).last_mut().unwrap();
    let Value::Array(steps) = change(commit, "steps") else { panic!() };
    steps.push(Value::Int(1));
    proposal(&mut three, "", "");
    assert_eq!(three.m6(), only(5, Failed));
    let mut unseen = practice();
    unseen.driver.retain(|r| !is(r, "delivery"));
    assert_eq!(unseen.m6(), only(5, Unprovable));
    let mut unused = practice();
    entries(&mut unused.kept.copies[0].report).pop();
    assert_eq!(unused.m6(), only(5, Failed));
}

#[test]
fn the_original_keeps_its_state_and_its_moves() {
    let mut layout = practice();
    let last = actions(&layout.report)[2].clone();
    let mut stored = last.clone();
    *change(&mut stored, "number") = int(4);
    *change(&mut stored, "row") = text("work.layout.set");
    *change(&mut stored, "history") = text("layout");
    *change(&mut stored, "before") = v(&last, "after").clone();
    entries(&mut layout.report).push(stored);
    // An undo of the arrangement is no row that the program stores of itself, so only its history lets it pass.
    for row in ["work.layout.set", "layout.undo"] {
        *change(entries(&mut layout.report).last_mut().unwrap(), "row") = text(row);
        assert_eq!(layout.m6(), (Passed, [Passed; 6]), "{row}: the solver opened the editor there");
    }
    // The solver types in the original's editor, which starts its clock, and the clock stops with the window.
    for row in ["session.timer.start", "session.timer.stop"] {
        let stored = entries(&mut layout.report).last_mut().unwrap();
        *change(stored, "row") = text(row);
        *change(stored, "history") = text("none");
        assert_eq!(layout.m6(), (Passed, [Passed; 6]), "{row}: the program's own clock");
        // The clock moves nothing. Two rows that lead away and back leave the last state as it was, so they have to be found themselves.
        let mut moving = layout.clone();
        let away = hash("another state");
        let mut back = actions(&moving.report).last().copied().unwrap().clone();
        *change(entries(&mut moving.report).last_mut().unwrap(), "after") = away.clone();
        *change(&mut back, "number") = int(5);
        *change(&mut back, "before") = away;
        entries(&mut moving.report).push(back);
        assert_eq!(moving.m6(), only(6, Failed), "{row}: a clock that moved the puzzle");
    }
    let stored = entries(&mut layout.report).last_mut().unwrap();
    *change(stored, "row") = text("target.current.set");
    assert_eq!(layout.m6(), only(6, Failed), "any other entry counts");
    let mut turned = practice();
    let last = entries(&mut turned.report).iter_mut().rfind(|e| e.get("after").is_some()).unwrap();
    *change(last, "after") = hash("another state");
    assert_eq!(turned.m6(), only(6, Failed));
    let mut unread = practice();
    *change(&mut unread.report, "exit") = int(4);
    assert_eq!(unread.m6(), only(6, Unprovable));
}

// ----- M10 -----

/// The log of the first `count` moves of a journal, which says that it reaches `state`.
fn log(folder: &Path, count: usize, state: &Value) -> Vec<u8> {
    let journal = frames(folder);
    let (mut moves, mut parent) = (Vec::new(), Value::Null);
    for tx in journal.iter().filter_map(|f| f.get("transaction")).take(count) {
        let id = text(&v(tx, "order").as_i64().unwrap().to_string());
        let fields = [("id", id.clone()), ("kind", text("commit")), ("name", v(tx, "row").clone()), ("parent", parent), ("recipe", v(tx, "recipe").clone())];
        moves.push(object(fields));
        parent = id;
    }
    let own = object([
        ("start", object([("kind", text("solved"))])),
        ("history", object([("moves", Value::Array(moves))])),
        ("saved", object([("moves", parent), ("state", object([("sha256", state.clone())]))])),
        ("documents", list([])),
    ]);
    object([("format", text("c600-log-draft")), ("payload", object([("log", own)]))]).canonical().into_bytes()
}

fn preferences(size: u64) -> Vec<u8> {
    object([("inventory", object([("preferences", object([("size", int(size))]))]))]).canonical().into_bytes()
}

fn build_takeover() -> Unit {
    let copy = Copy::new("m10-takeover");
    let (world, start) = (copy.root.join("world"), copy.root.join("M10.json"));
    let folder = world.join("session");
    fs::create_dir(&world).unwrap();
    let other = copy.root.join("other");
    let mut long = Solve::new(&other);
    long.word(&[1, 2]);
    let state = text(long.layer.snapshot().digest());
    let line = v(v(frames(&other).last().unwrap(), "transaction"), "recipe").clone();
    let valid = log(&other, 1, &state);
    let wrong = state.as_str().unwrap().replacen(|_: char| true, if state.as_str().unwrap().starts_with('0') { "1" } else { "0" }, 1);
    let damaged = log(&other, 1, &text(&wrong));
    drop(long);

    let mut solve = Solve::new(&folder);
    let solved = solve.layer.snapshot().digest().to_owned();
    solve.word(&[5]);
    let initial = text(solve.layer.snapshot().digest());
    let own = log(&folder, 1, &initial);
    let mut solve = solve.reopen();
    solve.resume();
    let checked = CheckedFile { file: "files/log-2.c600log".into(), sha256: sha256_hex(&valid) };
    solve.import(checked, solved, line, state.as_str().unwrap());
    let mut solve = solve.reopen();
    solve.resume();
    solve.step("session.undo");
    solve.step("session.redo");
    let seal = close(solve);

    let given = copy.root.join("M10");
    for root in [&world, &given] {
        write(root.join("files/log-1.c600log"), &damaged);
        write(root.join("files/log-2.c600log"), &valid);
        write(root.join("session/workspace.json"), &preferences(3));
        write(root.join(SAVED), open_script(SOURCE).canonical().as_bytes());
    }
    write(world.join("files/backup.c600log"), &own);
    write(world.join("session/saves/session.checkpoint-1.c600log"), &own);
    let report = {
        let own = Copy { root: copy.root.join("judge"), folder: folder.clone() };
        fs::create_dir(&own.root).unwrap();
        own.judge(&seal, 0)
    };
    let documents = [&damaged, &valid].map(|bytes| object([("sha256", text(&sha256_hex(bytes)))]));
    let facts = object([("history", int(1)), ("files_digest", started(&given)), ("documents", list(documents))]);
    let sealed = sealed(&world);
    let solves = vec![("session", &folder, &seal)];
    let kept = kept(&Place { world: &world, sealed: &sealed, start: &start, facts: &facts, log: &[], solves, main: 0, scratch: &copy.root }).unwrap();
    assert_eq!(kept.start.len(), 4, "the folder of the start is the one that its facts name");

    let steps = actions(&report);
    let mut w = Window::default();
    w.open(1, v(steps[1], "epoch"), genesis(&folder), 1, &initial);
    w.show(num(steps[1], "frame") - 1);
    w.job("file.log.export", |_, _| ());
    for (bytes, passed) in [(&damaged, 0), (&valid, 1)] {
        w.job("file.log.check", |w, job| w.host("checked", [("id", int(job)), ("last", text(&sha256_hex(bytes))), ("actions", int(passed))]));
    }
    w.show(num(steps[1], "frame") - 1);
    w.step(steps[1]);
    w.show(num(steps[1], "frame"));
    w.close();
    w.open(2, v(steps[2], "epoch"), genesis(&folder), 2, v(steps[1], "after"));
    w.show(num(steps[2], "frame") - 1);
    for step in &steps[2..] {
        w.step(step);
        w.show(num(step, "frame"));
    }
    w.close();
    Unit { report, rows: w.rows, driver: w.driver, pictures: w.pictures, initial, kept }
}

fn takeover() -> Unit {
    static UNIT: OnceLock<Unit> = OnceLock::new();
    UNIT.get_or_init(build_takeover).clone()
}

#[test]
fn attack_units_with_files() {
    for (task, unit, row) in [("M6",practice(),"file.document.open"), ("M10",takeover(),"file.log.export")] {
        let mut failed = unit.clone();
        failed.unsent(unit.sent(row)[0]);
        attack::pair(task,if task=="M10" {5} else {16},&unit.rows,&unit.driver,&failed.rows,|s,d| {
            let judge = if task=="M6" {m6} else {m10};
            judge(&unit.report,s,d,&unit.pictures,Ok(&unit.initial),&unit.kept).0
        });
    }
}

const BACKUP: &str = "files/backup.c600log";
const SAVED: &str = "session/saves/session.c600log";
const CHECKPOINT: &str = "session/saves/session.checkpoint-1.c600log";

#[test]
fn a_log_that_was_checked_and_taken_over_passes_whole() {
    assert_eq!(takeover().m10(), (Passed, [Passed; 6]));
}

#[test]
fn an_exported_log_has_to_reach_the_start() {
    let mut unit = takeover();
    unit.unsent(unit.sent("file.log.export")[0]);
    assert_eq!(unit.m10(), only(1, Failed));
    let mut later = takeover();
    let valid = String::from_utf8(later.kept.files["files/log-2.c600log"].clone()).unwrap();
    later.kept.files.insert(BACKUP.into(), (valid + "\n").into_bytes());
    assert_eq!(later.m10(), only(1, Failed), "it was exported after the takeover");
    let mut gone = takeover();
    gone.kept.files.remove(BACKUP);
    assert_eq!(gone.m10(), only(1, Unprovable));
}

/// The program itself writes the log here, of a solve whose theme has numbers that are no integers.
#[test]
fn a_log_may_hold_numbers_that_are_no_integers() {
    let copy = Copy::new("m10-fractions");
    let mut s = Solve::new(&copy.folder);
    s.word(&[5]);
    s.themed(json::parse(br#"{"ratio":0.6,"sizes":[1.25,3]}"#).unwrap());
    let files = FsFiles::new(&copy.root).unwrap();
    let store = DocumentStore::new(kernel(), Table::h08(), s.layer.store().history_reader(), Box::new(files), "session.c600log");
    s.layer.set_documents(Box::new(store));
    s.send("file.log.export", object([("destination", text("own.c600log")), ("format", text(LogFormat::Log.name())), ("history", text(WHOLE_SESSION))]));
    s.layer.run_jobs();
    let own = fs::read(copy.root.join("own.c600log")).unwrap();
    let theme = r#""theme":{"ratio":{"f64":"3fe3333333333333"},"sizes":[{"f64":"3ff4000000000000"},3]}"#;
    assert!(String::from_utf8_lossy(&own).contains(theme));
    let mut unit = takeover();
    for name in [BACKUP, CHECKPOINT] { unit.kept.files.insert(name.into(), own.clone()); }
    // The live log beside it has the solver's unsaved script too.
    let mut live = json::parse(&own).unwrap();
    let script = open_script(SOURCE);
    *change(change(change(&mut live, "payload"), "log"), "documents") = v(v(v(&script, "payload"), "log"), "documents").clone();
    for files in [&mut unit.kept.files, &mut unit.kept.start] { files.insert(SAVED.into(), live.canonical().into_bytes()); }
    assert_eq!(unit.m10(), (Passed, [Passed; 6]));
}

#[test]
fn the_damaged_log_has_to_fail_its_check() {
    let mut unchecked = takeover();
    unchecked.unsent(unchecked.sent("file.log.check")[0]);
    assert_eq!(unchecked.m10(), only(2, Failed));
    let mut passed = takeover();
    *change(passed.rows.iter_mut().find(|r| is(r, "checked")).unwrap(), "actions") = int(1);
    assert_eq!(passed.m10(), only(2, Failed));
    let mut twice = takeover();
    let valid = v(twice.rows.iter().rfind(|r| is(r, "checked")).unwrap(), "last").clone();
    *change(twice.rows.iter_mut().find(|r| is(r, "checked")).unwrap(), "last") = valid;
    assert_eq!(twice.m10(), only(2, Failed), "only the valid log was looked into");
    let mut unsaid = takeover();
    unsaid.without("checked");
    assert_eq!(unsaid.m10(), only(2, Unprovable));
}

#[test]
fn a_takeover_needs_its_backup_and_its_own_file() {
    let mut bare = takeover();
    bare.kept.files.remove(CHECKPOINT);
    assert_eq!(bare.m10(), only(3, Failed));
    let mut late = takeover();
    late.kept.files.insert(CHECKPOINT.into(), late.kept.files["files/log-2.c600log"].clone());
    assert_eq!(late.m10(), only(3, Failed), "that is no backup of the state before");
    let mut broken = takeover();
    broken.kept.files.insert(CHECKPOINT.into(), b"{}".to_vec());
    assert_eq!(broken.m10(), only(3, Unprovable));
    let mut nameless = takeover();
    nameless.kept.files.remove("files/log-2.c600log");
    assert_eq!(nameless.m10(), only(3, Unprovable), "the request names a file that is not there");
}

#[test]
fn preferences_and_texts_outlive_the_takeover() {
    let mut changed = takeover();
    changed.kept.files.insert("session/workspace.json".into(), preferences(4));
    assert_eq!(changed.m10(), only(4, Failed));
    let mut unknown = takeover();
    unknown.kept.start.clear();
    assert_eq!(unknown.m10(), only(4, Unprovable));
    let mut unsaid = takeover();
    unsaid.without("state");
    assert_eq!(unsaid.m10(), only(4, Unprovable));

    // Another digest at the end: a text of the solver's stands beside the old one, or the old one is gone.
    let mut more = takeover();
    *change(more.rows.iter_mut().rfind(|r| is(r, "state")).unwrap(), "state") = hash("two texts");
    assert_eq!(more.m10(), (Passed, [Passed; 6]));
    more.kept.files.insert(SAVED.into(), open_script("another").canonical().into_bytes());
    assert_eq!(more.m10(), only(4, Failed));
    // The program lost the text when it first opened, and said the same ever after.
    let mut lost = takeover();
    for r in lost.rows.iter_mut().filter(|r| is(r, "state")) { *change(r, "state") = hash("") }
    lost.kept.files.insert(SAVED.into(), open_script("another").canonical().into_bytes());
    assert_eq!(lost.m10(), only(4, Failed));
}

#[test]
fn the_way_back_and_forth_is_walked_after_a_restart() {
    let mut short = takeover();
    entries(&mut short.report).pop();
    assert_eq!(short.m10(), only(5, Failed));
    let mut unseen = takeover();
    unseen.driver.retain(|r| !is(r, "decision") || v(r, "launch") == &int(1));
    assert_eq!(unseen.m10(), only(5, Unprovable));
}

#[test]
fn a_cancelled_takeover_changes_nothing() {
    // Before the real import stands one that ended otherwise. Its work goes on under a number of its own.
    let ended = |fate: &str, own: Vec<Value>| {
        let mut unit = takeover();
        let at = unit.sent("file.log.import")[0];
        let (mut begin, mut sent) = (unit.rows[at - 1].clone(), unit.rows[at].clone());
        for r in [&mut begin, &mut sent] { *change(r, "id") = int(900) }
        let mut end = unit.rows[at + 2].clone();
        *change(&mut end, "id") = int(900);
        *change(&mut end, "fate") = text(fate);
        unit.rows.splice(at - 1..at - 1, [vec![begin, sent], own, vec![end]].concat());
        unit
    };
    let template = |kind: &str, actions: u64| {
        let unit = takeover();
        let Value::Object(mut row) = unit.rows[unit.sent("file.log.import")[0] + 1].clone() else { panic!() };
        row.extend([("kind", text(kind)), ("id", int(900)), ("order", int(77)), ("actions", int(actions))].map(|(k, v)| (k.to_owned(), v)));
        Value::Object(row)
    };
    assert_eq!(ended("cancelled", vec![]).m10(), (Passed, [Passed; 6]));
    assert_eq!(ended("refused", vec![template("refused", 0)]).m10(), (Passed, [Passed; 6]));
    assert_eq!(ended("cancelled", vec![template("action", 0)]).m10(), only(6, Failed));
    assert_eq!(ended("refused", vec![template("refused", 1)]).m10().1[5], Failed);
    assert_eq!(ended("refused", vec![]).m10().1[5], Unprovable);
}

/// In each launch the solver had another solve open before this one and made a turn in it. Each solve has an order of its own, so the
/// same number stands twice in the rows of the launch.
#[test]
fn another_solve_in_the_same_launch_has_its_own_order() {
    let mut unit = takeover();
    for (launch, order) in [(1, 2), (2, 3)] {
        let own = |r: &Value| v(r, "launch") == &int(launch);
        let place = unit.rows.iter().position(|r| is(r, "opening") && own(r)).unwrap();
        let from = num(&unit.rows[place], "at");
        for r in unit.rows.iter_mut().chain(&mut unit.driver) {
            if num(r, "at") >= from { *change(r, "at") = int(num(r, "at") + 20) }
            if own(r) && v(r, "from") == &text("host") { *change(r, "seq") = int(num(r, "seq") + 20) }
        }
        let mut w = Window { launch, at: from, count: 900, ..Window::default() };
        w.host("opening", [("opening", int(9)), ("epoch", hash("another")), ("genesis", hash("another solve"))]);
        w.step(&object([("row", text("twist.apply")), ("number", int(order)), ("after", hash("another state"))]));
        for r in w.rows.iter_mut().filter(|r| r.get("opening") == Some(&int(1))) { *change(r, "opening") = int(9) }
        w.host("closing", [("opening", int(9))]);
        unit.rows.splice(place..place, w.rows);
        let place = unit.driver.iter().position(own).unwrap();
        unit.driver.splice(place..place, w.driver);
    }
    assert_eq!(unit.m10(), (Passed, [Passed; 6]));
}

/// A unit in which nothing was exported, checked or taken over is no proof of the five things to do, and nothing was cancelled.
#[test]
fn a_unit_without_the_task_fails_it() {
    let mut idle = takeover();
    for name in ["file.log.export", "file.log.check", "file.log.check", "file.log.import"] { idle.unsent(idle.sent(name)[0]) }
    entries(&mut idle.report).retain(|e| e.get("number").is_none_or(|n| n == &int(1)));
    assert_eq!(idle.m10(), (Failed, [Failed, Failed, Failed, Passed, Failed, Passed]));
}
