//! K2, the ways to a place that the solver names (ADR-D01.68; draft): `setup.search`, `setup.row.use` and
//! `operation.cleanup.from_prepare` in the layer. Each test is one case that must never happen. The table is read here a
//! second time, from the file, so that a wrong list does not agree with itself. The seeds of `assets/seed_atlas.json`
//! stand in for the macro that a solver makes; no code of the product reads them.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use c600_command::layer::roles;
use c600_command::recording::MemoryRecorder;
use c600_command::{
    code, Caller, CommandLayer, Direction, Error, HeadlessFrames, MemoryStore, Provenance, Receipt, RecordValue,
    Secret, Shell, Status, Table, TransactionKind, JUMBLE_ON_ROW, RECORD_ROW,
};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{archive, Kernel};
use c600_names::{Names, Object};

const SEARCH: &str = "setup.search";
const USE: &str = "setup.row.use";
const FROM_PREPARE: &str = "operation.cleanup.from_prepare";
const TARGET: &str = "target.current.set";
const EDIT: &str = "operation.phase.edit";
const PREPARE: &str = "solving/draft/prepare";
const CORE: &str = "solving/draft/core";
const CLEANUP: &str = "solving/draft/cleanup";
const SECRET: [u8; 32] = [7; 32];

struct Model {
    kernel: Arc<Kernel>,
    context: Arc<Context>,
    menu: Value,
    trees: Value,
    atlas: Value,
}

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(repo.join(name)).unwrap();
        let assets = repo.join("assets");
        let trees = archive::gunzip(&read("assets/execution_trees.json.gz"), 1 << 28).unwrap();
        let menu = json::parse(&read("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        Model {
            kernel: Arc::new(Kernel::load(&assets).unwrap()),
            context: Arc::new(Context::load(&assets).unwrap()),
            menu: menu.get("menu").unwrap().clone(),
            trees: json::parse(&trees).unwrap(),
            atlas: json::parse(&read("assets/seed_atlas.json")).unwrap(),
        }
    })
}

/// A place as a refusal writes it: the name of the model, `@O33.C7.d`.
fn at(position: i64) -> String {
    static NAMES: OnceLock<Names> = OnceLock::new();
    let names = NAMES.get_or_init(|| Names::new(model().kernel.clone(), model().context.clone()).unwrap());
    names.typed(Object::Position(position as usize)).unwrap()
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn numbers(row: &Value, key: &str) -> Vec<i64> {
    row.get(key).unwrap().as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect()
}

fn list(letters: &[i64]) -> Value {
    Value::Array(letters.iter().copied().map(Value::Int).collect())
}

fn inverse(word: &[i64]) -> Vec<i64> {
    word.iter().rev().map(|letter| -letter).collect()
}

/// The ways of the file to `position`, by their nodes, each walked from the tree's own columns.
fn filed(orbit: usize, position: i64) -> Vec<(i64, Vec<i64>)> {
    let tree = &model().trees.as_array().unwrap()[orbit];
    let (at, parent, moves) = (numbers(tree, "positions"), numbers(tree, "parent"), numbers(tree, "move"));
    let nodes = (0..at.len()).filter(|&node| at[node] == position);
    let way = |mut node: usize| {
        let mut word = Vec::new();
        while parent[node] >= 0 {
            word.insert(0, moves[node]);
            node = parent[node] as usize;
        }
        word
    };
    nodes.map(|node| (node as i64, way(node))).collect()
}

fn buffers(orbit: usize) -> [i64; 2] {
    numbers(&model().trees.as_array().unwrap()[orbit], "buffers").try_into().unwrap()
}

/// A position of the orbit's tree by its node.
fn position(orbit: usize, node: usize) -> i64 {
    numbers(&model().trees.as_array().unwrap()[orbit], "positions")[node]
}

/// The word that cycles the orbit's two buffers and the base: the seed, brought to them.
fn cycle(orbit: usize) -> Vec<i64> {
    let row = &model().atlas.as_array().unwrap()[orbit];
    let to = numbers(row, "relocation");
    [inverse(&to), numbers(row, "word"), to].concat()
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    /// The block of a word that the solver wrote, over the blocks `parts`, in FP.17's nine fields.
    fn assemble(&self, _: &str, _: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let part = |part: &String| {
            let digest = c600_digest::sha256_hex(part.as_bytes());
            json::object([("role", text("content")), ("sha256", text(&digest))])
        };
        let block = json::object([
            ("author", text("own")),
            ("block", Value::Int(1)),
            ("declassified", Value::Array(vec![])),
            ("depends", json::object([("read_state", text("no"))])),
            ("legacy", Value::Null),
            ("parts", Value::Array(parts.iter().map(part).collect())),
            ("pick", Value::Null),
            ("producer", json::object([("kind", text("manual"))])),
            ("profile", text("none")),
        ]);
        Ok(block.canonical() + "\n")
    }
}

struct Solve {
    layer: CommandLayer,
    shell: Shell,
}

fn solve() -> Solve {
    let Model { kernel, context, menu, .. } = model();
    let (table, free) = (Table::h08().with_drafts(), kernel.protected_set(&[]).unwrap());
    let store = MemoryStore::default();
    let mut layer =
        CommandLayer::new(kernel.clone(), table, Secret::fixed(SECRET), store, "solve", kernel.solved(), free);
    layer.pin_menu(context.clone(), Menu::from_record(context, menu).unwrap()).unwrap();
    layer.set_provenance(Box::new(Reader));
    layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    Solve { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

fn reopen(store: MemoryStore) -> CommandLayer {
    CommandLayer::open(model().kernel.clone(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap()
}

fn edit(phase: &str, letters: &[i64]) -> Value {
    let word: Vec<String> = letters.iter().map(i64::to_string).collect();
    json::object([
        ("phase", text(phase)),
        ("word", json::object([("text", text(&format!("word[{}]", word.join(","))))])),
    ])
}

fn way_row(named: &str, orbit: usize, position: i64, node: i64) -> Value {
    let row = [
        ("for", text(named)),
        ("orbit", Value::Int(orbit as i64)),
        ("position", Value::Int(position)),
        ("node", Value::Int(node)),
    ];
    json::object([("row", json::object(row))])
}

/// The search as the host sends it.
fn search(named: &str, position: i64) -> Value {
    json::object([("for", json::object([("named", text(named)), ("position", Value::Int(position))]))])
}

fn from_prepare() -> Value {
    json::object([("draft", c600_command::solving::draft_ref())])
}

impl Solve {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) {
        let answer = self.call(row, args);
        assert!(matches!(answer.status, Status::Completed(_) | Status::Committed(_)), "{row}: {:?}", answer.status);
    }

    /// The code and the words of a refusal, which leaves nothing behind.
    fn refused(&mut self, row: &str, args: Value) -> (&'static str, String) {
        let before = (self.layer.revision().clone(), self.layer.records().clone(), self.layer.store().log.len());
        let Status::Refused(error) = self.call(row, args).status else { panic!("{row} was not refused") };
        let now = (self.layer.revision().clone(), self.layer.records().clone(), self.layer.store().log.len());
        assert_eq!(now, before, "{row} left something");
        (error.code, error.detail)
    }

    fn name(&mut self, piece: i64, destination: i64) {
        self.done(TARGET, json::object([("piece", Value::Int(piece)), ("destination", Value::Int(destination))]));
    }

    /// Works on `orbit` with these buffers, by the solver's rows. Where `layer/roles.rs` has not built them, the records
    /// that they write stand in.
    fn hold(&mut self, orbit: usize, held: [Option<i64>; 2]) {
        // A switch to the orbit that is worked on lets the Target go too.
        if self.layer.roles().unwrap().orbit != Some(orbit as i64) {
            self.call("orbit.switch", json::object([("orbit", Value::Int(orbit as i64))]));
        }
        for (at, (role, name)) in [("A", "solving/buffer/a"), ("B", "solving/buffer/b")].into_iter().enumerate() {
            let Some(position) = held[at].filter(|_| roles::buffers(&self.layer)[at] != held[at]) else { continue };
            let args = json::object([("role", text(role)), ("position", Value::Int(position))]);
            let answer = self.call("buffer.assign", args).status;
            if answer.code() == Some(code::ROW_NOT_BUILT) {
                let payload = json::object([("position", Value::Int(position))]);
                self.layer.fault_replace_record(name, RecordValue { payload, provenance: "buffer.assign".into() });
            }
        }
        assert_eq!(roles::buffers(&self.layer), held);
    }

    /// Names both buffers of `orbit` and the position of `node`, whose own piece is the wanted one.
    fn stand(&mut self, orbit: usize, node: usize) -> i64 {
        let place = position(orbit, node);
        self.hold(orbit, buffers(orbit).map(Some));
        self.name(place, place);
        place
    }

    /// A step of the history that the draft and the names stand in.
    fn step(&mut self, direction: Direction) {
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let hint = self.layer.desk_hint(direction).unwrap();
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    /// A step over a turn or an operation.
    fn turn_step(&mut self, direction: Direction) {
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let hint = self.layer.undo_hint(direction).unwrap();
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    fn turn(&mut self, letters: &[i64]) {
        let word = json::object([("kind", text("word")), ("moves", list(letters))]);
        self.play(c600_command::draft_args(&Value::Array(vec![word])));
    }

    /// Previews and commits what `args` draft.
    fn play(&mut self, args: Value) {
        let Status::Running(id) = self.call("operation.preview", args).status else { panic!("no preview") };
        assert_eq!(self.layer.run_jobs(), 1);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    }

    /// Commits the draft, and says where the note has it from.
    fn commit(&mut self) -> Value {
        self.play(from_prepare());
        self.noted()
    }

    /// Takes the committed steps into the draft again.
    fn take_back(&mut self) {
        let draft = json::object([("record", text("solving/draft"))]);
        self.done(EDIT, json::object([("phase", text("Prepare")), ("word", draft)]));
    }

    /// The origin in the last action's note.
    fn noted(&self) -> Value {
        let store = self.layer.store();
        let note = &store.notes[&store.log.last().unwrap().order];
        note.origin.as_ref().map_or(Value::Null, |origin| origin.to_json())
    }

    /// Saves the phase's turns as the macro `name`.
    fn save(&mut self, name: &str, phase: &str) {
        let word = json::object([("record", text(phase))]);
        let save = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        self.done("macro.save", json::object(save));
    }

    fn add(&mut self, name: &str, phase: &str) {
        self.done("macro.add", json::object([("macro", version(name)), ("phase", text(phase))]));
    }

    fn parts(&self, name: &str) -> Vec<Value> {
        self.layer.record(name).unwrap().payload.get("parts").unwrap().as_array().unwrap().to_vec()
    }

    fn phases(&self) -> [Option<RecordValue>; 3] {
        [PREPARE, CORE, CLEANUP].map(|name| self.layer.record(name).cloned())
    }

    fn place(&self, named: &str) -> Result<i64, (&'static str, String)> {
        self.layer.setup_place(named).map(|place| place.position).map_err(|error| (error.code, error.detail))
    }
}

/// Never 1 and 2: a way is given before the solver named a place and both buffers, for buffers that the table does not
/// keep, or to a buffer. Each case has its own sentence, before the press and at it.
#[test]
fn no_way_without_a_named_place_and_the_two_buffers_that_the_table_keeps() {
    let [a, b] = buffers(33);
    let (target, other) = (position(33, 100), position(33, 7));
    let say = |s: &mut Solve, words: &str| {
        let expected = (code::NAMED_OBJECT_INVALID, words.to_owned());
        for named in ["target", "wanted"] {
            assert_eq!(s.place(named).unwrap_err(), expected);
            assert_eq!(s.refused(SEARCH, search(named, target)), expected);
            let error = s.layer.availability_for(SEARCH, &json::object([("for", text(named))])).unwrap_err();
            assert_eq!((error.code, error.detail), expected);
        }
        println!("{words}");
    };
    say(&mut solve(), "name a wanted piece and its Target first");
    let named = |held: [Option<i64>; 2]| {
        let mut s = solve();
        if held != [None, None] {
            s.hold(33, held);
        }
        s.name(target, target);
        s
    };
    say(&mut named([None, None]), "name the buffers A and B first");
    say(&mut named([Some(a), None]), "name buffer B first");
    say(&mut named([None, Some(b)]), "name buffer A first");
    let words = format!(
        "for O33 the table knows only ways that keep the buffers {0} and {1}, and yours are {0} and {2}",
        at(a),
        at(b),
        at(other)
    );
    say(&mut named([Some(a), Some(other)]), &words);
    let mut s = solve();
    s.hold(34, buffers(34).map(Some));
    s.name(target, target);
    assert!(s.place("target").unwrap_err().1.starts_with("for O33 the table knows only ways"));
    // Which of the two is A changes no way: both stay where they are.
    for held in [[a, b], [b, a]] {
        let mut s = named(held.map(Some));
        assert_eq!(s.place("target"), Ok(target));
        assert_eq!(s.layer.setup_place("target").unwrap().buffers, held);
        for buffer in [a, b] {
            s.name(target, buffer);
            let words = format!("{} is one of your buffers, and no way leads to a buffer", at(buffer));
            assert_eq!(s.place("target").unwrap_err(), (code::NAMED_OBJECT_INVALID, words));
            assert_eq!(s.place("wanted"), Ok(target), "the wanted piece is not there");
        }
        let centre = model().kernel.positions(&model().kernel.solved(), &(0..433).collect::<Vec<_>>()).unwrap();
        let centre = centre.iter().find(|row| row.orbit < 0).unwrap().piece as i64;
        s.name(centre, centre);
        let words = "the centre of a cell never moves, so no way leads to it";
        assert_eq!(s.place("target").unwrap_err(), (code::NAMED_OBJECT_INVALID, words.into()));
        assert_eq!(s.place("best").unwrap_err().0, code::ARGUMENT_FORM);
    }
}

/// Never 1: the ways are for an old Target after a commit, or for the place where the wanted piece stood. After the undo
/// the Target is the one that was named, and it counts again.
#[test]
fn no_way_for_a_target_that_was_named_before_the_last_turn() {
    let mut s = solve();
    let target = s.stand(33, 100);
    // A turn that moves the wanted piece.
    let way = filed(33, target)[0].1.clone();
    s.turn(&inverse(&way));
    for named in ["target", "wanted"] {
        let words = "the puzzle has turned since you named the Target, so name it again";
        assert_eq!(s.place(named).unwrap_err(), (code::REVISION_CHANGED, words.into()));
    }
    s.name(target, target);
    let base = position(33, 0);
    assert_eq!((s.place("target"), s.place("wanted")), (Ok(target), Ok(base)), "where the wanted piece is now");
    s.step(Direction::Undo);
    s.turn_step(Direction::Undo);
    assert_eq!((s.place("target"), s.place("wanted")), (Ok(target), Ok(target)));
}

/// Never 3: the list leaves out, sorts or marks a way. It is the file's, in the file's order, in every kind of orbit.
#[test]
fn the_list_is_the_whole_table_in_its_own_order() {
    let mut s = solve();
    let mut most = 0;
    for orbit in 0..35 {
        for node in [0, 1, 1000] {
            let target = s.stand(orbit, node);
            let place = s.layer.setup_place("target").unwrap();
            let ways = s.layer.setup_ways(&place).unwrap();
            let expected = filed(orbit, target);
            assert!(!expected.is_empty());
            assert_eq!(ways.iter().map(|way| (way.node, way.word.clone())).collect::<Vec<_>>(), expected);
            assert_eq!(s.layer.setup_base(&place).unwrap(), position(orbit, 0));
            most = most.max(ways.len());
        }
    }
    assert_eq!(most, 60);
    let place = |s: &mut Solve| {
        let at = s.stand(34, 1000);
        let ways = s.layer.setup_ways(&s.layer.setup_place("target").unwrap()).unwrap();
        (at, ways.iter().map(|way| way.word.len()).collect::<Vec<_>>())
    };
    let (_, lengths) = place(&mut s);
    assert!(lengths.windows(2).all(|pair| pair[0] <= pair[1]), "the tree's order is by depth: {lengths:?}");
}

/// What the list says of its letters: no turn of any way moves a buffer.
#[test]
fn no_turn_of_the_table_moves_a_buffer() {
    let kernel = &model().kernel;
    let turns: Vec<_> =
        (1..=1200).map(|letter| kernel.effect(&kernel.word(&[letter]).unwrap()).unwrap().source().to_vec()).collect();
    for (orbit, tree) in model().trees.as_array().unwrap().iter().enumerate() {
        let held = kernel.positions(&kernel.solved(), &buffers(orbit)).unwrap();
        for letter in numbers(tree, "move").into_iter().filter(|letter| *letter != 0) {
            let still = |slot: &i32| turns[letter.unsigned_abs() as usize - 1].binary_search(slot).is_err();
            assert!(held.iter().flat_map(|row| &row.home).all(still), "turn {letter} of orbit {orbit}");
        }
    }
}

/// Never 1: a search that the solver did not press for, or that no list can show. The host sends the place with the row;
/// a press that did not pass the host says so. No run may ask, and no recording becomes a program that asks.
#[test]
fn only_the_solver_s_press_through_the_host_is_a_search() {
    let mut s = solve();
    let target = s.stand(33, 100);
    let plain = json::object([("for", text("target"))]);
    assert_eq!(s.layer.availability(SEARCH), Ok(()));
    assert_eq!(s.layer.availability_for(SEARCH, &plain), Ok(()));
    let words = "press the search in the window: only it can show the list";
    assert_eq!(s.refused(SEARCH, plain.clone()), (code::ROW_NOT_BUILT, words.into()));
    let words = "you name another place now, so press the search again";
    assert_eq!(s.refused(SEARCH, search("target", target + 1)), (code::REVISION_CHANGED, words.into()));
    for run in [plain, search("target", target), way_row("target", 33, target, 100)] {
        let row = if run.get("row").is_some() { USE } else { SEARCH };
        let call = s.shell.prepare(&s.layer, row, run).unwrap();
        let answer = s.layer.invoke(&Caller::Runtime { run: "run".into() }, call);
        assert_eq!(answer.status.code(), Some(code::NOT_GRANTED), "{row}");
    }
    let before = (s.layer.revision().clone(), s.layer.records().clone(), s.layer.store().log.len());
    s.done("recording.start", json::object([("name", text("list"))]));
    s.done(SEARCH, search("target", target));
    s.done("recording.stop", json::object([("recording", text("list"))]));
    assert_eq!((s.layer.revision().clone(), s.layer.records().clone(), s.layer.store().log.len()), before);
    assert_eq!(s.layer.recording("list"), None, "a recording kept the search");
}

/// Never 5: Prepare is written and Cleanup is not, an undo brings back only one of them, or Core changes. What stood in
/// the two phases comes back.
#[test]
fn a_way_is_one_step_around_the_solver_s_core() {
    for earlier in [false, true] {
        let mut s = solve();
        let target = s.stand(33, 100);
        if earlier {
            s.done(EDIT, edit("Prepare", &[5, -8]));
            s.done(EDIT, edit("Cleanup", &[7]));
        }
        s.done(EDIT, edit("Core", &[3, -4]));
        let (before, count, revision) = (s.phases(), s.layer.store().log.len(), s.layer.revision().clone());
        let (node, way) = filed(33, target)[0].clone();
        let args = way_row("target", 33, target, node);
        assert_eq!(s.layer.availability_for(USE, &args), Ok(()));
        s.done(USE, args);
        assert_eq!(s.layer.current_draft().unwrap(), [inverse(&way), vec![3, -4], way.clone()]);
        let after = s.phases();
        assert_eq!(after[1], before[1], "Core is the solver's");
        assert_eq!(s.layer.store().log.len(), count + 1, "one action");
        assert_eq!(s.layer.revision().digest, revision.digest, "no piece moved");
        assert_eq!(s.layer.revision().workspace, revision.workspace + 1);
        let tx = s.layer.store().log.last().unwrap();
        assert_eq!((tx.kind, tx.records.len()), (TransactionKind::Workspace, 2));
        s.step(Direction::Undo);
        assert_eq!(s.phases(), before, "both phases come back");
        s.step(Direction::Redo);
        assert_eq!(s.phases(), after);
        let open = reopen(s.layer.store().clone());
        assert!(open.recovery().is_none(), "{:?}", open.recovery());
        assert_eq!([PREPARE, CORE, CLEANUP].map(|name| open.record(name).cloned()), after);
    }
}

/// Never: a second press of the same way makes an undo step that changes nothing, or costs what a redo can bring back.
#[test]
fn a_way_that_stands_in_the_draft_is_not_written_again() {
    let mut s = solve();
    let target = s.stand(34, 1000);
    s.done(EDIT, edit("Core", &[3, -4]));
    let ways = filed(34, target);
    let (first, second) = (way_row("target", 34, target, ways[0].0), way_row("target", 34, target, ways[1].0));
    let stands = (code::NAMED_OBJECT_INVALID, "this way stands in the draft already".to_owned());
    s.done(USE, first.clone());
    assert_eq!(s.refused(USE, first.clone()), stands);
    assert_eq!(s.layer.availability_for(USE, &first).unwrap_err().detail, stands.1);
    s.done(USE, second.clone());
    let after = s.phases();
    s.step(Direction::Undo);
    assert_eq!(s.refused(USE, first.clone()), stands);
    s.step(Direction::Redo);
    assert_eq!(s.phases(), after, "the redo is still there");
    // One phase that the solver changed is written again, and the whole is one step.
    s.done(EDIT, edit("Prepare", &[5]));
    let edited = s.phases();
    s.done(USE, second.clone());
    assert_eq!(s.phases(), after);
    s.step(Direction::Undo);
    assert_eq!(s.phases(), edited);
    // So it is with the way of no letters.
    let base = way_row("target", 33, s.stand(33, 0), 0);
    s.done(USE, base.clone());
    assert_eq!(s.refused(USE, base), stands);
}

/// The base itself has a way of no letters: the two phases are then empty, and one undo brings back what stood there.
#[test]
fn the_way_to_the_base_has_no_letters() {
    let mut s = solve();
    let base = s.stand(33, 0);
    s.done(EDIT, edit("Prepare", &[5]));
    s.done(EDIT, edit("Core", &[3]));
    let before = s.phases();
    s.done(USE, way_row("target", 33, base, 0));
    assert_eq!(s.layer.current_draft().unwrap(), [vec![], vec![3], vec![]]);
    assert!(reopen(s.layer.store().clone()).recovery().is_none());
    s.step(Direction::Undo);
    assert_eq!(s.phases(), before);
}

/// Never 4: a way is used that a turn, an undo or a change of the names made wrong, or that the window made up. What
/// changes no way, such as an orbit that is locked or unlocked, stops none.
#[test]
fn a_way_that_no_longer_fits_is_refused_with_its_reason() {
    let mut s = solve();
    let target = s.stand(33, 100);
    let node = filed(33, target)[0].0;
    let args = way_row("target", 33, target, node);
    assert_eq!(s.refused(USE, args.clone()), (code::NAMED_OBJECT_INVALID, "put your macro into Core first".into()));
    assert_eq!(s.layer.availability(USE).unwrap_err().detail, "put your macro into Core first");
    s.done(EDIT, edit("Core", &[3, -4]));
    for bad in [
        json::object([("row", text("{\"node\":1}"))]),
        json::object([("row", Value::Null)]),
        json::object([("row", json::object([("word", list(&[1, 2]))]))]),
        {
            let Value::Object(mut row) = args.get("row").unwrap().clone() else { unreachable!() };
            row.insert("word".into(), list(&[1, 2]));
            json::object([("row", Value::Object(row))])
        },
    ] {
        assert_eq!(s.refused(USE, bad), (code::ARGUMENT_FORM, "pick a way from the list".into()));
    }
    for wrong in [node + 1, -1, 7_000_000] {
        let words = format!("the table has no way {wrong} to {}", at(target));
        assert_eq!(s.refused(USE, way_row("target", 33, target, wrong)), (code::NAMED_OBJECT_INVALID, words));
    }
    let stale = |s: &mut Solve, code: &str, words: &str| {
        assert_eq!(s.refused(USE, args.clone()), (code, words.to_owned()));
        assert_eq!(s.layer.availability_for(USE, &args).unwrap_err().detail, words);
        println!("{words}");
    };
    let other = position(33, 7);
    s.name(target, other);
    let words = format!("this way leads to {}, and you name {} now", at(target), at(other));
    stale(&mut s, code::REVISION_CHANGED, &words);
    s.name(target, target);
    let [a, b] = buffers(33);
    s.hold(33, [Some(a), Some(other)]);
    let words = format!(
        "for O33 the table knows only ways that keep the buffers {0} and {1}, and yours are {0} and {2}",
        at(a),
        at(b),
        at(other)
    );
    stale(&mut s, code::NAMED_OBJECT_INVALID, &words);
    s.hold(33, [Some(a), Some(b)]);
    s.turn(&[619]);
    let turned = "the puzzle has turned since you named the Target, so name it again";
    stale(&mut s, code::REVISION_CHANGED, turned);
    s.name(target, target);
    s.step(Direction::Undo);
    stale(&mut s, code::REVISION_CHANGED, turned);
    s.turn_step(Direction::Undo);
    for orbits in [vec![Value::Int(33)], vec![]] {
        let args = [("orbits", Value::Array(orbits)), ("confirm", Value::Bool(true))];
        s.done("protection.orbit.set", json::object(args));
        assert_eq!(s.layer.availability_for(USE, &args_of(target, node)), Ok(()));
    }
    s.done(USE, args_of(target, node));
}

fn args_of(target: i64, node: i64) -> Value {
    way_row("target", 33, target, node)
}

/// Never 4: a way for the wanted piece leads to where it was.
#[test]
fn a_way_for_the_wanted_piece_follows_it() {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3]));
    let old = way_row("wanted", 33, target, filed(33, target)[0].0);
    s.turn(&inverse(&filed(33, target)[0].1));
    s.name(target, target);
    let base = position(33, 0);
    let words = format!("this way leads to {}, and you name {} now", at(target), at(base));
    assert_eq!(s.refused(USE, old), (code::REVISION_CHANGED, words));
    s.done(USE, way_row("wanted", 33, base, 0));
}

/// Never 6: Prepare, Core and Cleanup with a right macro move anything beyond the macro's own effect. The macro is a
/// cycle of the two buffers and the base; the whole word is the same cycle with the Target in the place of the base, with
/// as many stickers of each orbit, and it is the kernel's own certified star, letter for letter. The two phases the other
/// way round are not.
#[test]
fn the_whole_word_moves_what_the_macro_moves_and_nothing_else() {
    let kernel = &model().kernel;
    for (orbit, node) in [(33, 0), (33, 1), (33, 2397), (0, 1), (0, 2395), (34, 1), (34, 7079)] {
        let mut s = solve();
        let target = s.stand(orbit, node);
        let core = cycle(orbit);
        s.done(EDIT, edit("Core", &core));
        s.done(USE, way_row("target", orbit, target, node as i64));
        let [prepare, held, cleanup] = s.layer.current_draft().unwrap();
        assert_eq!(held, core);
        let whole = kernel.effect(&kernel.word(&[&*prepare, &*core, &*cleanup].concat()).unwrap()).unwrap();
        let alone = kernel.effect(&kernel.word(&core).unwrap()).unwrap();
        assert_eq!(whole.support, alone.support, "as many stickers and pieces of each orbit");
        let star = [("kind", text("star")), ("node", Value::Int(node as i64)), ("orbit", Value::Int(orbit as i64))];
        let star = kernel.effect(&kernel.recipe(&Value::Array(vec![json::object(star)])).unwrap()).unwrap();
        assert_eq!((&whole.net_sha256, whole.source()), (&star.net_sha256, star.source()));
        let [a, b] = buffers(orbit);
        let homes = |position: i64| kernel.positions(&kernel.solved(), &[position]).unwrap()[0].home.clone();
        let carried = |from: i64| -> Vec<i32> {
            let to = |slot: &i32| whole.destination()[whole.source().binary_search(slot).unwrap()];
            let mut slots: Vec<i32> = homes(from).iter().map(to).collect();
            slots.sort_unstable();
            slots
        };
        assert_eq!([carried(a), carried(b), carried(target)], [homes(b), homes(target), homes(a)], "a, b, Target, a");
        let own = whole.support.iter().find(|row| row.orbit == orbit as i32).unwrap();
        assert_eq!(own.pieces, 3, "three pieces of the orbit");
        // A way of one half turn is its own inverse; the long ones are not.
        if node > 1 {
            let turned = kernel.effect(&kernel.word(&[&*cleanup, &*core, &*prepare].concat()).unwrap()).unwrap();
            assert_ne!(turned.net_sha256, star.net_sha256, "the direction matters");
        }
    }
}

/// `docs/language/setup-search.md`: its givens and what it expects, in O33 from the base 35778 to 7914.
#[test]
fn the_worked_instance_of_the_principle_record() {
    let kernel = &model().kernel;
    let homes = |position: i64| kernel.positions(&kernel.solved(), &[position]).unwrap()[0].home.clone();
    let carried = |word: &[i64], from: i64| {
        let net = kernel.effect(&kernel.word(word).unwrap()).unwrap();
        let to = |slot: &i32| net.source().binary_search(slot).map_or(*slot, |at| net.destination()[at]);
        let mut slots: Vec<i32> = homes(from).iter().map(to).collect();
        slots.sort_unstable();
        slots
    };
    assert_eq!((carried(&[37], 35778), carried(&[256], 54270)), (homes(54270), homes(7914)));
    for (turn, buffer) in [(37, 2712), (37, 175618), (256, 2712), (256, 175618)] {
        assert_eq!(carried(&[turn], buffer), homes(buffer));
    }
    let mut s = solve();
    assert_eq!((s.stand(33, 100), buffers(33), position(33, 0)), (7914, [2712, 175618], 35778));
    let core = cycle(33);
    s.done(EDIT, edit("Core", &core));
    s.done(USE, way_row("target", 33, 7914, 100));
    let draft = s.layer.current_draft().unwrap();
    assert_eq!((&draft[0], &draft[2]), (&vec![-256, -37], &vec![37, 256]));
    let (macro_, whole) = ([2712, 175618, 35778], [2712, 175618, 7914]);
    for (word, cycled) in [(core, macro_), (draft.concat(), whole)] {
        for at in 0..3 {
            assert_eq!(carried(&word, cycled[at]), homes(cycled[(at + 1) % 3]));
        }
    }
}

/// Never 7: with Jumble on a way is listed or used.
#[test]
fn with_jumble_on_there_is_no_way() {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3]));
    s.done(EDIT, edit("Prepare", &[4]));
    let revision = s.layer.revision().to_json();
    s.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    let words = (code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "the ways to a place need Jumble off".to_owned());
    assert_eq!(s.place("target").unwrap_err(), words);
    assert_eq!(s.refused(SEARCH, search("target", target)), words);
    assert_eq!(s.refused(USE, way_row("target", 33, target, 100)), words);
    assert_eq!(s.refused(FROM_PREPARE, from_prepare()).0, words.0);
    for row in [SEARCH, USE, FROM_PREPARE] {
        assert_eq!(s.layer.availability(row).unwrap_err().code, words.0, "{row}");
    }
}

/// A scramble stays apart: no way goes around one, and none undoes it.
#[test]
fn a_scramble_in_the_draft_takes_no_way_and_no_cleanup() {
    for phase in ["Core", "Prepare"] {
        let mut s = solve();
        let target = s.stand(33, 100);
        let args = [("seed", Value::Int(7)), ("length", Value::Int(3)), ("phase", text(phase))];
        s.done("session.scramble", json::object(args));
        let (row, args) = match phase {
            "Core" => (USE, way_row("target", 33, target, 100)),
            _ => (FROM_PREPARE, from_prepare()),
        };
        println!("{:?}", s.refused(row, args));
    }
}

fn version(name: &str) -> Value {
    json::object([("record", text(name)), ("version", Value::Int(1))])
}

/// Never 5, for the other row: Cleanup is anything but the exact inverse of Prepare, or it is more than one step. A
/// macro keeps its name, also in what undoes it, and its letters are written nowhere.
#[test]
fn cleanup_is_the_exact_inverse_of_prepare() {
    let mut s = solve();
    let words = "Prepare is empty, so there is nothing that Cleanup could undo";
    s.done(EDIT, edit("Cleanup", &[9]));
    assert_eq!(s.refused(FROM_PREPARE, from_prepare()), (code::NAMED_OBJECT_INVALID, words.into()));
    let word = json::object([("kind", text("word")), ("moves", list(&[12, -67, 3]))]);
    let recipe = json::object([("recipe", Value::Array(vec![word]))]);
    let save = [("confirm", Value::Bool(true)), ("name", text("m")), ("word", recipe)];
    s.done("macro.save", json::object(save));
    s.done(EDIT, edit("Prepare", &[2, -5]));
    s.done("macro.add", json::object([("macro", version("macro/m")), ("phase", text("Prepare"))]));
    let before = s.phases();
    s.done(FROM_PREPARE, from_prepare());
    assert_eq!(s.layer.current_draft().unwrap(), [vec![2, -5, 12, -67, 3], vec![], vec![-3, 67, -12, 5, -2]]);
    let parts = s.layer.record(CLEANUP).unwrap().payload.get("parts").unwrap().as_array().unwrap().to_vec();
    assert_eq!((parts[0].get("record"), parts[0].get("inverse")), (Some(&text("macro/m")), Some(&Value::Bool(true))));
    assert!(parts[0].get("letters").is_none());
    assert_eq!(parts[1], json::object([("letters", list(&[5, -2]))]));
    let made = s.phases();
    assert_eq!((&made[0], &made[1]), (&before[0], &before[1]));
    s.step(Direction::Undo);
    assert_eq!(s.phases(), before);
    s.step(Direction::Redo);
    assert_eq!(s.phases(), made);
    // What undoes the inverse is the macro again; a turn may follow, and the whole reads the same after a reopen.
    let mut swapped = solve();
    swapped.layer = reopen(s.layer.store().clone());
    assert!(swapped.layer.recovery().is_none(), "{:?}", swapped.layer.recovery());
    swapped.layer.set_provenance(Box::new(Reader));
    assert_eq!(swapped.layer.current_draft().unwrap(), [vec![2, -5, 12, -67, 3], vec![], vec![-3, 67, -12, 5, -2]]);
    swapped.done("macro.add", json::object([("macro", version("macro/m")), ("phase", text("Cleanup"))]));
    assert_eq!(swapped.layer.current_draft().unwrap()[2], [-3, 67, -12, 5, -2, 12, -67, 3]);
    assert!(reopen(swapped.layer.store().clone()).recovery().is_none());
    // Another draft than the one in the window is none.
    let other = json::object([("draft", json::object([("record", text("own"))]))]);
    s.done(EDIT, edit("Prepare", &[1]));
    let words = "Cleanup is made from the Prepare of the draft in the window";
    assert_eq!(s.refused(FROM_PREPARE, other), (code::ARGUMENT_FORM, words.into()));
}

/// Never: a journal that holds what neither row writes is taken for the solver's own. A journal without these rows is
/// read as before.
#[test]
fn a_damaged_journal_of_the_two_rows_is_not_admitted() {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3, -4]));
    s.done(USE, way_row("target", 33, target, 100));
    s.done(FROM_PREPARE, from_prepare());
    let good = s.layer.store().clone();
    assert!(reopen(good.clone()).recovery().is_none());
    let at = |row: &str| good.log.iter().position(|tx| tx.row == row).unwrap();
    type Damage = fn(&mut c600_command::Transaction);
    let changes: [(&str, &str, Damage); 15] = [
        ("another caller", USE, |tx| tx.caller = Caller::Runtime { run: "run".into() }),
        ("only one phase", USE, |tx| drop(tx.records.pop())),
        ("a third record", USE, |tx| {
            let mut more = tx.records[0].clone();
            more.name = "solving/draft/zzz".into();
            tx.records.push(more);
        }),
        ("a record of the solver's", USE, |tx| tx.records[1].name = "zzz".into()),
        ("Core in the place of Prepare", USE, |tx| tx.records[1].name = CORE.into()),
        ("the same word twice", USE, |tx| {
            let value = tx.records[0].value.clone().unwrap();
            let provenance = value.provenance.replace("cleanup", "prepare");
            tx.records[1].value = Some(RecordValue { provenance, ..value });
        }),
        ("the same word twice, with the digests that fit", USE, |tx| {
            let payload = tx.records[0].value.as_ref().unwrap().payload.clone();
            let provenance = format!("{USE}/{PREPARE}/{}", c600_command::digest(&payload));
            tx.result = Some(c600_command::digest(&Value::Array(vec![payload.clone(), payload.clone()])));
            tx.records[1].value = Some(RecordValue { payload, provenance });
        }),
        ("a number that is no letter", USE, |tx| {
            let value = tx.records[0].value.as_mut().unwrap();
            value.payload =
                json::object([("parts", Value::Array(vec![json::object([("letters", list(&[i64::MIN]))])]))]);
        }),
        ("a phase without a value", USE, |tx| tx.records[1].value = None),
        ("another result", USE, |tx| tx.result = Some("0".repeat(64))),
        ("the search's row", USE, |tx| tx.row = SEARCH.into()),
        ("another workspace row", USE, |tx| tx.row = "layout.preset".into()),
        ("confirmed", USE, |tx| tx.confirm = true),
        ("Prepare in the place of Cleanup", FROM_PREPARE, |tx| tx.record.as_mut().unwrap().name = PREPARE.into()),
        ("letters that undo nothing", FROM_PREPARE, |tx| {
            let value = tx.record.as_mut().unwrap().value.as_mut().unwrap();
            value.payload = json::object([("parts", Value::Array(vec![json::object([("letters", list(&[7]))])]))]);
            let digest = c600_command::digest(&value.payload);
            value.provenance = format!("{FROM_PREPARE}/{CLEANUP}/{digest}");
        }),
    ];
    for (what, row, change) in changes {
        // The journal ends at the damaged action, so that no later one is what does not fit.
        let mut bad = good.clone();
        bad.log.truncate(at(row) + 1);
        assert!(reopen(bad.clone()).recovery().is_none());
        change(&mut bad.log[at(row)]);
        let open = CommandLayer::open(model().kernel.clone(), Table::h08().with_drafts(), Secret::fixed(SECRET), bad);
        let code = open.map_or_else(|error| Some(error.code), |open| open.recovery().map(|error| error.code));
        println!("{what}: {code:?}");
        assert!(code.is_some(), "{what} was taken");
    }
    // Without its Core the way was refused at the press, so no journal has it.
    let mut bad = good.clone();
    let core = bad.log.iter().position(|tx| tx.row == EDIT).unwrap();
    let empty = json::object([("parts", Value::Array(vec![]))]);
    let digest = c600_command::digest(&empty);
    let provenance = format!("{EDIT}/{CORE}/{digest}");
    bad.log[core].record.as_mut().unwrap().value = Some(RecordValue { payload: empty, provenance });
    assert_eq!(reopen(bad).recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION);
}

/// Never: a solve of an older build opens read-only because its way went around a Core that was committed already, as those
/// builds had it, or a journal of this build is taken with a way that its press refuses: around a Core that was committed,
/// or the way that stands there already. An action of an older build does not say where it stands in the history.
#[test]
fn a_replay_admits_the_ways_that_the_press_of_its_build_wrote_and_no_other() {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3, -4]));
    s.commit();
    s.stand(33, 100);
    let committed = s.refused(USE, way_row("target", 33, target, 100));
    assert_eq!(committed.1, "put your macro into Core first");
    // The same press with a Core that stands gives the action, and the journal is then without the step that put it there.
    s.done(EDIT, edit("Core", &[3, -4]));
    s.done(USE, way_row("target", 33, target, 100));
    let good = s.layer.store().clone();
    assert_eq!(reopen(good.clone()).recovery(), None);
    let without = |older: bool| {
        let mut store = good.clone();
        let mut way = store.log.pop().unwrap();
        let edit = store.log.pop().unwrap();
        assert_eq!((&*way.row, &*edit.row), (USE, EDIT));
        (way.order, way.event) = (edit.order, edit.event);
        (way.revision.workspace, way.job) = (edit.revision.workspace, way.job);
        if older {
            way.history = None;
        }
        store.log.push(way);
        reopen(store)
    };
    let old = without(true);
    assert_eq!(old.recovery(), None, "an older build wrote it");
    assert!(!old.draft_phases()[0].parts.is_empty());
    assert_eq!(without(false).recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION, "this build refuses it");
    // The way that stands there already.
    let twice = |older: bool| {
        let mut store = good.clone();
        let mut way = store.log.last().unwrap().clone();
        way.order += 1;
        way.event = format!("e{}", way.order);
        way.command += "-again";
        way.revision.workspace += 1;
        way.job = way.job.map(|job| job + 1);
        if older {
            way.history = None;
        }
        store.log.push(way);
        reopen(store)
    };
    assert_eq!(twice(true).recovery(), None, "an older build");
    assert_eq!(twice(false).recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION);
}

/// The kept word of another maker stays named in what undoes it, so its label does not get lost, and a changed one is not
/// played.
#[test]
fn a_kept_word_stays_named_in_cleanup() {
    let mut s = solve();
    let kept = |letters: &[i64]| {
        json::object([("record", text("word")), ("provenance", text("kept")), ("payload", list(letters))])
    };
    s.done(RECORD_ROW, kept(&[619, 2]));
    let word = json::object([("record", text("word"))]);
    s.done(EDIT, json::object([("phase", text("Prepare")), ("word", word)]));
    s.done(FROM_PREPARE, from_prepare());
    assert_eq!(s.layer.current_draft().unwrap(), [vec![619, 2], vec![], vec![-2, -619]]);
    let phase = s.layer.draft_phases()[2].clone();
    assert_eq!(phase.parts[0].get("record"), Some(&text("word")));
    s.done(RECORD_ROW, kept(&[1]));
    assert_eq!(s.layer.current_draft().unwrap_err().code, code::REVISION_CHANGED);
}

/// What a way says of itself in a phase and in a note: the place that the solver named, the node, and by their digests the
/// table and the kernel that searched it (BND.53, BND.54).
fn mark(named: &str, orbit: usize, position: i64, node: i64) -> Value {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let table = std::fs::read(assets.join("execution_trees.json.gz")).unwrap();
    json::object([
        ("entry", text(c600_kernel::build().rsplit(':').next().unwrap())),
        ("for", text(named)),
        ("node", Value::Int(node)),
        ("orbit", Value::Int(orbit as i64)),
        ("position", Value::Int(position)),
        ("table", text(&c600_digest::sha256_hex(&table))),
    ])
}

fn marked(letters: &[i64], way: &Value) -> Value {
    json::object([("letters", list(letters)), ("way", way.clone())])
}

fn plain(letters: &[i64]) -> Value {
    json::object([("letters", list(letters))])
}

/// The origin of a word with the ways `ways`, whose other turns, if it has some, are from `from`.
fn around(ways: &[Value], from: Option<Value>) -> Value {
    let (kind, ways) = (("kind", text("way")), ("ways", Value::Array(ways.to_vec())));
    match from {
        Some(from) => json::object([("from", from), kind, ways]),
        None => json::object([kind, ways]),
    }
}

fn kind(kind: &str) -> Value {
    json::object([("kind", text(kind))])
}

fn macro_origin(name: &str) -> Value {
    json::object([("kind", text("macro")), ("record", text(name)), ("version", Value::Int(1))])
}

/// Core with a macro of three turns, and the way to node 100 of orbit 33 around it.
fn around_a_macro() -> (Solve, Value) {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[12, -67, 3]));
    s.save("m", CORE);
    s.done(EDIT, edit("Core", &[]));
    s.add("macro/m", "Core");
    s.done(USE, way_row("target", 33, target, 100));
    (s, mark("target", 33, target, 100))
}

/// Never: a way of the table stands in the draft as if the solver had typed it. Both phases say it, with what BND.54 asks
/// for, and so does the Cleanup that is made from Prepare. The way to the base has no letters, and nothing to say.
#[test]
fn a_way_in_the_draft_says_that_it_is_the_table_s() {
    let (mut s, way) = around_a_macro();
    assert_eq!(
        (s.parts(PREPARE), s.parts(CLEANUP)),
        (vec![marked(&[-256, -37], &way)], vec![marked(&[37, 256], &way)])
    );
    s.done(EDIT, edit("Cleanup", &[]));
    s.done(FROM_PREPARE, from_prepare());
    assert_eq!(s.parts(CLEANUP), [marked(&[37, 256], &way)]);
    assert!(reopen(s.layer.store().clone()).recovery().is_none());
    // The place where the wanted piece is.
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3]));
    s.done(USE, way_row("wanted", 33, target, 100));
    assert_eq!(s.parts(PREPARE), [marked(&[-256, -37], &mark("wanted", 33, target, 100))]);
    assert!(reopen(s.layer.store().clone()).recovery().is_none());
    let base = s.stand(33, 0);
    s.done(USE, way_row("target", 33, base, 0));
    assert_eq!((s.parts(PREPARE), s.parts(CLEANUP)), (vec![], vec![]));
}

/// Never: the history says of an operation with a way of the table that the solver typed it. It names the way and what the
/// rest is from, also after an undo, a redo and a reopen, for a part of the word and for a copy of it.
#[test]
fn an_operation_around_a_way_is_not_noted_as_typed() {
    let (mut s, way) = around_a_macro();
    let origin = around(&[way.clone()], Some(macro_origin("macro/m")));
    assert_eq!(s.commit(), origin);
    let entry = s.layer.store().log.last().unwrap().order as i64;
    // The journal's block would be the macro's, which says that the solver alone made the word.
    assert_eq!(s.layer.store().log.last().unwrap().block, None);
    s.turn_step(Direction::Undo);
    assert_eq!(s.noted(), origin);
    s.turn_step(Direction::Redo);
    assert_eq!(s.noted(), origin);
    s.done("session.undo.partial", json::object([("entry", Value::Int(entry)), ("move", Value::Int(4))]));
    let part = [("first", Value::Int(4)), ("from", origin.clone()), ("kind", text("part")), ("of", Value::Int(7))];
    assert_eq!(s.noted(), json::object(part));
    s.take_back();
    let open = reopen(s.layer.store().clone());
    assert!(open.recovery().is_none());
    s.layer = open;
    s.layer.set_provenance(Box::new(Reader));
    // The steps that were taken back stand in the draft, and it says the same.
    assert_eq!(s.commit(), origin);
    // Only the solver's own turns around, and nothing around.
    s.take_back();
    s.done(EDIT, edit("Core", &[3, -4]));
    assert_eq!(s.commit(), around(&[way.clone()], Some(kind("typed"))));
    s.take_back();
    s.done(EDIT, edit("Core", &[]));
    assert_eq!(s.commit(), around(&[way.clone()], None));
    // A run's word in Core stays the script's, and a word that was handed out by nobody known is not called typed.
    let handed = |s: &mut Solve, letters: &[i64], block: &str| {
        let word = c600_command::macros::literal_digest(c600_command::macros::Alphabet::Full, letters);
        s.layer.run_handed_out(vec![word], block, Some("a.6cs".into()));
        s.take_back();
        s.done(EDIT, edit("Core", letters));
    };
    handed(&mut s, &[9, 11], "{\"producer\":{\"kind\":\"program\"}}\n");
    let script = [("document", text("a.6cs")), ("kind", text("script")), ("source", Value::Null)];
    assert_eq!(s.commit(), around(&[way.clone()], Some(json::object(script))));
    handed(&mut s, &[13, 15], &Reader.assemble("draft", None, &[]).unwrap());
    assert_eq!(s.commit(), around(&[way.clone()], Some(Value::Null)));
    s.take_back();
    s.done(EDIT, edit("Prepare", &[]));
    s.done(EDIT, edit("Cleanup", &[]));
    s.done(EDIT, edit("Core", &[3, -4]));
    assert_eq!(s.commit(), kind("typed"), "a draft without the way is the solver's");
}

/// A practice copy with the draft of `s`, written as the host writes it (`lifecycle::redraft`), at a state where the way's
/// row is taken or, without `named`, where the solver would have to name the place anew; opened with the list of the words.
fn copied(s: &Solve, named: bool) -> Solve {
    let (carried, mut copy) = (s.layer.carried_draft(), solve());
    let [prepare, core, cleanup] = &carried.words;
    if named {
        copy.stand(33, 100);
    }
    for (phase, word) in [("Core", core), ("Prepare", prepare), ("Cleanup", cleanup)] {
        if let Some(way) = carried.way.clone().filter(|_| phase == "Prepare") {
            let taken = matches!(copy.call(USE, way).status, Status::Completed(_));
            assert_eq!(taken, named);
        }
        if copy.layer.draft_phases().iter().find(|held| held.phase == phase).unwrap().word.as_ref() != Ok(word) {
            copy.done(EDIT, edit(phase, word));
        }
    }
    let store = MemoryStore { handed: carried.handed, ..copy.layer.store().clone() };
    copy.layer = reopen(store);
    assert!(copy.layer.recovery().is_none());
    copy.layer.set_provenance(Box::new(Reader));
    assert_eq!(copy.layer.current_draft().unwrap(), carried.words);
    copy
}

/// Never: a practice copy calls typed what a program or the table gave. It has no macro and no kept word, so it holds the
/// letters of the draft, and the list beside them says whose they are ([`CommandLayer::carried_draft`]).
#[test]
fn the_draft_of_a_practice_copy_is_no_more_typed_than_its_solve_s() {
    let (mut s, way) = around_a_macro();
    assert_eq!(copied(&s, true).commit(), around(&[way.clone()], Some(kind("typed"))), "the solver's own macro");
    assert_eq!(copied(&s, false).commit(), Value::Null, "a way without its mark is nobody's known word");
    s.save("there", PREPARE);
    let clear = |s: &mut Solve| ["Prepare", "Cleanup", "Core"].map(|phase| s.done(EDIT, edit(phase, &[]))).len();
    clear(&mut s);
    assert_eq!(s.layer.carried_draft(), Default::default());
    s.add("macro/there", "Core");
    assert_eq!(copied(&s, false).commit(), Value::Null, "a macro of a way");
    // A run's word: entered again, and as a macro that keeps its block, beside a turn of the solver's.
    let own = Reader.assemble("draft", None, &[]).unwrap();
    let block = own.replace("\"kind\":\"manual\"", "\"kind\":\"program\"");
    let word = c600_command::macros::literal_digest(c600_command::macros::Alphabet::Full, &[9, 11]);
    s.layer.run_handed_out(vec![word], &block, Some("a.6cs".into()));
    let script =
        |document: Value| json::object([("document", document), ("kind", text("script")), ("source", Value::Null)]);
    s.done(EDIT, edit("Core", &[9, 11]));
    assert_eq!(copied(&s, false).commit(), script(text("a.6cs")));
    s.save("p", CORE);
    s.done(EDIT, edit("Core", &[]));
    s.add("macro/p", "Core");
    s.done(EDIT, edit("Prepare", &[5]));
    let mut copy = copied(&s, false);
    assert_eq!(copy.commit(), script(Value::Null));
    assert_eq!(copy.layer.store().log.last().unwrap().block.as_ref(), Some(&block), "the journal names the program");
    // The solver's own words stay theirs.
    clear(&mut s);
    s.done(EDIT, edit("Core", &[3, -4]));
    s.done(EDIT, edit("Cleanup", &[5, 7]));
    let copy = &mut copied(&s, false);
    assert!(copy.layer.store().handed.is_empty());
    assert_eq!(copy.commit(), kind("typed"));
}

/// Never: a macro makes the table's way the solver's own word. The macro of the phase names the way, and a draft with it
/// says so; the macro of such a macro too.
#[test]
fn a_macro_of_a_way_still_names_the_table() {
    let (mut s, way) = around_a_macro();
    s.save("there", PREPARE);
    let ways =
        |s: &Solve, name: &str| s.layer.record(name).unwrap().payload.get("source").unwrap().get("ways").cloned();
    assert_eq!(ways(&s, "macro/there"), Some(Value::Array(vec![way.clone()])));
    assert_eq!(ways(&s, "macro/m"), None, "the solver's own macro is as before");
    for phase in ["Prepare", "Cleanup", "Core"] {
        s.done(EDIT, edit(phase, &[]));
    }
    s.add("macro/there", "Core");
    assert_eq!(s.commit(), around(&[way.clone()], Some(macro_origin("macro/there"))));
    assert_eq!(s.layer.store().log.last().unwrap().block, None);
    s.take_back();
    s.done("operation.phase.edit", edit("Prepare", &[5, 7]));
    assert_eq!(s.commit(), around(&[way.clone()], Some(kind("typed"))));
    s.take_back();
    s.add("macro/m", "Core");
    s.save("again", CORE);
    assert_eq!(ways(&s, "macro/again"), Some(Value::Array(vec![way.clone()])));
    let store = s.layer.store().clone();
    assert!(reopen(store.clone()).recovery().is_none());
    // A macro that keeps the way to itself, or names another one, is none that the row writes.
    let other = Value::Array(vec![mark("wanted", 33, position(33, 100), 100)]);
    for ways in [None, Some(Value::Array(vec![])), Some(Value::Null), Some(other)] {
        let mut bad = store.clone();
        let record = bad.log.last_mut().unwrap().record.as_mut().unwrap().value.as_mut().unwrap();
        let Value::Object(fields) = &mut record.payload else { panic!() };
        let Some(Value::Object(source)) = fields.get_mut("source") else { panic!() };
        source.remove("ways");
        source.extend(ways.clone().map(|ways| ("ways".to_owned(), ways)));
        let open = reopen(bad);
        assert_eq!(open.recovery().expect("not admitted").code, code::UNADMITTED_JOURNAL_ACTION, "{ways:?}");
    }
}

/// The solver edits a phase by hand: letters that are still the way stay the table's, and what they change is their own.
/// Never the other way round: letters that the solver types are never the table's, also not the letters of a way that does
/// not stand there.
#[test]
fn an_edit_by_hand_keeps_the_way_and_takes_nothing_for_it() {
    let (mut s, way) = around_a_macro();
    let there = marked(&[-256, -37], &way);
    let cases: [(&[i64], Vec<Value>); 8] = [
        (&[-256, -37], vec![there.clone()]),
        (&[-256, -37, 5], vec![there.clone(), plain(&[5])]),
        (&[-256, -37, 5, 9], vec![there.clone(), plain(&[5, 9])]),
        (&[7, 8, -256, -37, 9], vec![plain(&[7, 8]), there.clone(), plain(&[9])]),
        (&[-256, -37, -256, -37], vec![there.clone(), plain(&[-256, -37])]),
        (&[-256, 5, -37], vec![plain(&[-256, 5, -37])]),
        (&[-256, -37], vec![plain(&[-256, -37])]),
        (&[], vec![]),
    ];
    for (letters, parts) in cases {
        s.done(EDIT, edit("Prepare", letters));
        assert_eq!(s.parts(PREPARE), parts, "{letters:?}");
        assert_eq!(s.layer.current_draft().unwrap()[0], letters);
        assert!(reopen(s.layer.store().clone()).recovery().is_none(), "{letters:?}");
    }
    // The letters of the way, typed where none stands.
    let mut own = solve();
    own.done(EDIT, edit("Prepare", &[-256, -37]));
    own.done(EDIT, edit("Cleanup", &[37, 256]));
    assert_eq!(own.commit(), kind("typed"));
    // A turn that is added stands beside the way. A way of one turn is the solver's turn when it stands among others.
    own.done(EDIT, edit("Core", &[3]));
    let target = own.stand(33, 1);
    let (node, word) = filed(33, target)[0].clone();
    assert_eq!(word.len(), 1);
    own.done(USE, way_row("target", 33, target, node));
    let one = marked(&word, &mark("target", 33, target, node));
    for (letters, parts) in [
        (vec![word[0], 5], vec![one.clone(), plain(&[5])]),
        (vec![7, word[0]], vec![plain(&[7]), one.clone()]),
        (vec![7, word[0], 5], vec![plain(&[7, word[0], 5])]),
    ] {
        own.done(EDIT, edit("Cleanup", &letters));
        assert_eq!(own.parts(CLEANUP), parts);
        assert!(reopen(own.layer.store().clone()).recovery().is_none());
    }
}

/// Never: a way loses its mark because the solver moved a step of the row, or a turn of the solver's gets one (ADR round, P1).
#[test]
fn the_whole_row_keeps_the_way_and_takes_nothing_for_it() {
    let (mut s, way) = around_a_macro();
    let (there, back) = (marked(&[-256, -37], &way), marked(&[37, 256], &way));
    let undone = |parts: &[Value]| -> Vec<Value> {
        let turned =
            |part: &Value| if *part == there { back.clone() } else { plain(&inverse(&numbers(part, "letters"))) };
        parts.iter().rev().map(turned).collect()
    };
    let cycle = s.parts(CORE)[0].clone();
    for (first, middle, want) in [
        // The way by its place, and by its letters, which the window names one by one once it stood as single turns.
        (r#"[{"letters": [5]}, 0]"#, "[1]", vec![plain(&[5]), there.clone()]),
        (r#"[{"letters": [-256]}, {"letters": [-37]}, 0]"#, "[2]", vec![there.clone(), plain(&[5])]),
        (r#"[{"letters": [-256]}, {"letters": [-37]}, 0]"#, "[2]", vec![plain(&[-256]), plain(&[-37]), there.clone()]),
        // Taken apart it is no way any more.
        (
            r#"[{"letters": [-256]}, {"letters": [5]}, {"letters": [-37]}]"#,
            "[3]",
            vec![plain(&[-256]), plain(&[5]), plain(&[-37])],
        ),
        (r#"[{"letters": [-256]}, {"letters": [-37]}]"#, "[3]", vec![plain(&[-256]), plain(&[-37])]),
    ] {
        let word =
            format!(r#"{{"row": {{"there": {first}, "act": {middle}}}, "of": {}}}"#, s.layer.revision().workspace);
        s.done(EDIT, json::object([("phase", text("Core")), ("word", json::parse(word.as_bytes()).unwrap())]));
        assert_eq!((s.parts(PREPARE), s.parts(CLEANUP)), (want.clone(), undone(&want)), "{first}");
        assert_eq!(s.parts(CORE), [cycle.clone()]);
        let restored = reopen(s.layer.store().clone());
        assert!(restored.recovery().is_none(), "{first}: {:?}", restored.recovery());
        assert_eq!(restored.records(), s.layer.records());
    }
}

/// A journal from before the mark opens as it did: its phases are bare letters.
#[test]
fn a_journal_from_before_the_mark_reads_as_before() {
    let mut s = solve();
    let target = s.stand(33, 100);
    s.done(EDIT, edit("Core", &[3, -4]));
    s.done(USE, way_row("target", 33, target, 100));
    let mut old = s.layer.store().clone();
    let tx = old.log.last_mut().unwrap();
    for (write, letters) in tx.records.iter_mut().zip([[37, 256], [-256, -37]]) {
        let payload = json::object([("parts", Value::Array(vec![plain(&letters)]))]);
        let provenance = format!("{USE}/{}/{}", write.name, c600_command::digest(&payload));
        write.value = Some(RecordValue { payload, provenance });
    }
    let payloads = tx.records.iter().map(|write| write.value.as_ref().unwrap().payload.clone()).collect();
    tx.result = Some(c600_command::digest(&Value::Array(payloads)));
    let open = reopen(old);
    assert!(open.recovery().is_none(), "{:?}", open.recovery());
    assert_eq!(open.draft_phases()[0].parts, [plain(&[-256, -37])]);
}

/// Never: a journal holds a mark that no press made, on the solver's own letters or for another way, place or table.
#[test]
fn a_forged_mark_is_not_admitted() {
    let (mut s, way) = around_a_macro();
    // Beside a Cleanup of the solver's own, Prepare is written alone.
    s.done(EDIT, edit("Cleanup", &[37, 256, 9]));
    s.done(EDIT, edit("Prepare", &[-256, -37, 5]));
    let good = s.layer.store().clone();
    let put = |value: &mut RecordValue, row: &str, name: &str, parts: Vec<Value>| {
        value.payload = json::object([("parts", Value::Array(parts))]);
        value.provenance = format!("{row}/{name}/{}", c600_command::digest(&value.payload));
    };
    let changed = |key: &str, value: Value| {
        let Value::Object(mut fields) = way.clone() else { panic!() };
        fields.insert(key.to_owned(), value);
        Value::Object(fields)
    };
    let used = good.log.iter().position(|tx| tx.row == USE).unwrap();
    let forge = |cleanup: Value, prepare: Value| {
        let mut bad = good.clone();
        bad.log.truncate(used + 1);
        let tx = &mut bad.log[used];
        put(tx.records[0].value.as_mut().unwrap(), USE, CLEANUP, vec![cleanup]);
        put(tx.records[1].value.as_mut().unwrap(), USE, PREPARE, vec![prepare]);
        let payloads = tx.records.iter().map(|write| write.value.as_ref().unwrap().payload.clone()).collect();
        tx.result = Some(c600_command::digest(&Value::Array(payloads)));
        CommandLayer::open(model().kernel.clone(), Table::h08().with_drafts(), Secret::fixed(SECRET), bad)
            .map_or(true, |open| open.recovery().is_some())
    };
    let both = |mark: &Value| forge(marked(&[37, 256], mark), marked(&[-256, -37], mark));
    assert!(!both(&way), "the forging itself changes nothing");
    assert!(!both(&changed("entry", text(&"e".repeat(64)))), "another build of the kernel wrote it");
    for (what, mark) in [
        ("another node", changed("node", Value::Int(7))),
        ("another position", changed("position", Value::Int(position(33, 7)))),
        ("another orbit", changed("orbit", Value::Int(32))),
        ("another table", changed("table", text(&"0".repeat(64)))),
        ("another name", changed("for", text("best"))),
        ("no digest", changed("entry", text("kernel"))),
        ("one field more", changed("best", Value::Bool(true))),
        ("no fields", Value::Bool(true)),
    ] {
        assert!(both(&mark), "{what} was taken");
    }
    assert!(forge(marked(&[37, 256], &way), plain(&[-256, -37])), "only Cleanup says it");
    assert!(forge(marked(&[3, 5], &way), marked(&[-5, -3], &way)), "other letters");
    // On letters that the solver typed, and gone from letters that are the way.
    for (row, parts) in [
        (EDIT, vec![marked(&[-256, -37], &way), marked(&[5], &way)]),
        (EDIT, vec![plain(&[-256, -37, 5])]),
        ("operation.phase.append_twist", vec![marked(&[-256, -37], &way), marked(&[5], &way)]),
        ("macro.add", vec![marked(&[-256, -37], &way), marked(&[-256, -37], &way)]),
    ] {
        let mut bad = good.clone();
        let tx = bad.log.last_mut().unwrap();
        tx.row = row.to_owned();
        put(tx.record.as_mut().unwrap().value.as_mut().unwrap(), row, PREPARE, parts);
        assert_eq!(reopen(bad).recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION, "{row}");
    }
    // The same where Cleanup follows, and the two stand in one action.
    let (mut s, _) = around_a_macro();
    s.done(EDIT, edit("Prepare", &[-256, -37, 5]));
    for (own, back, admitted) in [
        (plain(&[5]), plain(&[-5]), true),
        (marked(&[5], &way), marked(&[-5], &way), false),
        (
            marked(&[-256, -37], &mark("target", 33, position(33, 7), 7)),
            marked(&[37, 256], &mark("target", 33, position(33, 7), 7)),
            false,
        ),
    ] {
        let mut bad = s.layer.store().clone();
        let tx = bad.log.last_mut().unwrap();
        assert_eq!(tx.records.len(), 2);
        put(tx.records[0].value.as_mut().unwrap(), EDIT, CLEANUP, vec![back, marked(&[37, 256], &way)]);
        put(tx.records[1].value.as_mut().unwrap(), EDIT, PREPARE, vec![marked(&[-256, -37], &way), own]);
        let payloads = tx.records.iter().map(|write| write.value.as_ref().unwrap().payload.clone()).collect();
        tx.result = Some(c600_command::digest(&Value::Array(payloads)));
        assert_eq!(reopen(bad).recovery().is_none(), admitted);
    }
}

/// Never: the ways of the table in a macro are lost by a look at it, a replaced phase or a save from the history. The
/// note of each still names them, and a saved entry that has a way says so in its source, which a replay checks.
#[test]
fn the_ways_stay_named_by_every_way_to_a_macro() {
    let (mut s, way) = around_a_macro();
    s.commit();
    let entry = s.layer.store().log.last().unwrap().order as i64;
    let bounds = [("first", Value::Int(entry)), ("last", Value::Int(entry))];
    let word = json::object([("history", json::object(bounds))]);
    s.done("macro.save", json::object([("confirm", Value::Bool(true)), ("name", text("whole")), ("word", word)]));
    let source = |s: &Solve| s.layer.record("macro/whole").unwrap().payload.get("source").unwrap().clone();
    assert_eq!(source(&s).get("ways"), Some(&Value::Array(vec![way.clone()])));
    let origin = around(&[way.clone()], Some(macro_origin("macro/whole")));
    s.play(json::object([("draft", json::object([("macro", version("macro/whole"))]))]));
    assert_eq!(s.noted(), origin, "a look");
    for phase in ["Prepare", "Cleanup"] {
        s.done(EDIT, edit(phase, &[]));
    }
    s.done("macro.replace", json::object([("macro", version("macro/whole")), ("phase", text("Core"))]));
    assert_eq!(s.commit(), origin, "a replaced phase");

    // A step back inside the way leaves less than the way, so the rest does not name it.
    let store = s.layer.store().clone();
    assert!(reopen(store.clone()).recovery().is_none());
    let at = store.log.iter().rposition(|tx| tx.row == "macro.save").unwrap();
    let other = Value::Array(vec![mark("target", 33, position(33, 7), 7)]);
    for ways in [Value::Array(vec![]), Value::Null, other] {
        let mut bad = store.clone();
        let record = bad.log[at].record.as_mut().unwrap().value.as_mut().unwrap();
        let Value::Object(fields) = &mut record.payload else { panic!() };
        let Some(Value::Object(source)) = fields.get_mut("source") else { panic!() };
        source.insert("ways".into(), ways.clone());
        let open = reopen(bad);
        assert_eq!(open.recovery().expect("not admitted").code, code::UNADMITTED_JOURNAL_ACTION, "{ways:?}");
    }
}
