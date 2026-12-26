//! K2 SM-03 (draft; owner, 25 December 2026): the record of a solve.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use c600_command::macros::macro_record;
use c600_command::{
    code, draft_args, solving, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, HeadlessFrames,
    ImportPlan, LogFormat, MemoryStore, Provenance, Receipt, Reserved, Secret, Shell, Status, Table, JUMBLE_ON_ROW,
    LOG_IMPORT_ROW, MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, SCRAMBLE_ROW, TWIST_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet};

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const COMPLETION: &str = "session.completion";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}

fn menu() -> Menu {
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    Menu::from_record(&ctx(), json::parse(&fixture).unwrap().get("menu").unwrap()).unwrap()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

fn back(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

fn reference(solve: u64, entry: Option<u64>) -> Value {
    json::object([("entry", entry.map_or(Value::Null, number)), ("solve", number(solve))])
}

/// A clock whose day a test sets; each reading is a second later.
static CLOCK: AtomicU64 = AtomicU64::new(0);
const DAY: u64 = 86_400;

fn clock() -> SystemTime {
    // 26 December 2026, 08:00 UTC.
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_272_000 + CLOCK.fetch_add(1, Ordering::SeqCst))
}

/// A document service that knows one log, whose line is these letters from solved.
struct OneLog(Vec<i64>);

fn checked() -> CheckedFile {
    CheckedFile { file: "a.c600log".into(), sha256: SHA.into() }
}

fn none<T>() -> Result<T, Error> {
    Err(Error::new(code::ARGUMENT_FORM, "not in this test"))
}

impl Documents for OneLog {
    fn create(&mut self, _: DocumentKind) -> Result<Value, Error> {
        none()
    }
    fn open(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn save(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn save_as(&mut self, _: &str, _: &str) -> Result<Value, Error> {
        none()
    }
    fn compile(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn close(&mut self, _: &str, _: bool) -> Result<Value, Error> {
        none()
    }
    fn check(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn export(&mut self, _: LogFormat, _: &str) -> Result<Value, Error> {
        none()
    }
    fn reserve(&mut self, _: LogFormat, _: &str) -> Result<Reserved, Error> {
        none()
    }
    fn export_reserved(&mut self, _: &Reserved) -> Result<Value, Error> {
        none()
    }
    fn import_plan(&mut self, _: &CheckedFile) -> Result<ImportPlan, Error> {
        let k = kernel();
        let state = match k.derive(&k.solved(), &k.word(&self.0).unwrap(), &ProtectedSet::none()).unwrap() {
            Derivation::Derived(derived) => derived.state.digest().to_owned(),
            Derivation::Refused(refused) => panic!("{refused:?}"),
        };
        Ok(ImportPlan {
            checked: checked(),
            model: k.identity().model_id,
            start: k.solved().digest().to_owned(),
            line: word(&self.0),
            state,
            preferences: None,
        })
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        Ok("checkpoint".to_owned())
    }
    fn exit(&mut self) -> Result<Value, Error> {
        none()
    }
}

/// A provenance reader that accepts every block.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("{}".to_owned())
    }
}

struct Solve {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

/// The journal's layer, whatever it says of the journal.
fn open(store: MemoryStore) -> CommandLayer {
    CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), menu()).unwrap()
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(ctx(), menu()).unwrap();
        Solve::over(layer)
    }

    /// A solve that begins with a mixed puzzle: a star of orbit 33 and one of orbit 20.
    fn mixed() -> (Solve, u64) {
        let mut f = Solve::new();
        let begun = f.import(&[star(33), star(20)].concat());
        (f, begun)
    }

    fn over(mut layer: CommandLayer) -> Solve {
        layer.set_settle(std::time::Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        layer.set_wall_clock(clock);
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    /// The same solve opened again from its journal.
    fn reopened(&self) -> Solve {
        let layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        Solve::over(layer)
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which must land, and gives the action's order.
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn preview_of(&mut self, args: Value) -> Value {
        let receipt = self.press("operation.preview", args);
        let Status::Running(id) = receipt.status else { panic!("{:?}", receipt.status) };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        json::object([("preview", number(id))])
    }

    /// Commits the word `letters` and gives its order.
    fn turn(&mut self, letters: &[i64]) -> u64 {
        let args = self.preview_of(draft_args(&word(letters)));
        self.done("operation.execute", args)
    }

    /// Commits the draft and gives its order.
    fn draft(&mut self) -> u64 {
        let args = self.preview_of(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", args)
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    fn undo(&mut self) {
        self.step(Direction::Undo);
    }

    fn redo(&mut self) {
        self.step(Direction::Redo);
    }

    fn session(&mut self, row: &str) -> u64 {
        self.done(row, json::object([("confirm", Value::Bool(true)), ("session", text("solve"))]))
    }

    fn import(&mut self, letters: &[i64]) -> u64 {
        self.layer.set_documents(Box::new(OneLog(letters.to_vec())));
        self.done(LOG_IMPORT_ROW, json::object([("checked", checked().to_json()), ("confirm", Value::Bool(true))]))
    }

    /// Stages the scramble of three turns from `seed` and gives its letters.
    fn stage(&mut self, seed: i64) -> Vec<i64> {
        let args = [("seed", Value::Int(seed)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        self.layer.current_draft().unwrap().concat()
    }

    fn empty(&mut self, phase: &str) {
        let nothing = json::object([("text", text("word[]"))]);
        self.done("operation.phase.edit", json::object([("phase", text(phase)), ("word", nothing)]));
    }

    /// Goes back into `entry`, after its first `keep` turns, and gives the order of that action.
    fn inside(&mut self, entry: u64, keep: usize) -> u64 {
        self.done(PARTIAL_UNDO_ROW, json::object([("entry", number(entry)), ("move", number(keep as u64))]))
    }

    /// The record of the solve that began at `solve`, which stands.
    fn read(&self, solve: u64) -> Value {
        self.layer.solve_record(solve).unwrap()
    }

    /// The entries since which orbits of the solve are finished, each with those orbits.
    fn finished(&self, solve: u64) -> Vec<(u64, Vec<i64>)> {
        let read = self.read(solve);
        let steps = read.get("finished").and_then(Value::as_array).expect("known facts").iter();
        let orbit = |row: &Value| row.get("orbit").unwrap().as_i64().unwrap();
        steps
            .map(|step| {
                let orbits = step.get("orbits").and_then(Value::as_array).unwrap();
                (step.get("entry").unwrap().as_i64().unwrap() as u64, orbits.iter().map(orbit).collect())
            })
            .collect()
    }
}

/// The orbits but these.
fn but(left: &[i64]) -> Vec<i64> {
    (0..35).filter(|orbit| !left.contains(orbit)).collect()
}

/// Never: an orbit counts as finished that was broken later and not repaired, or a step is named that undo has taken out
/// of the line.
#[test]
fn an_orbit_is_finished_by_the_step_since_which_it_stands() {
    let (mut f, begun) = Solve::mixed();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33]))]);
    let first = f.turn(&back(&star(20)));
    let last = f.turn(&back(&star(33)));
    let whole = [(begun, but(&[20, 33])), (first, vec![20]), (last, vec![33])];
    assert_eq!(f.finished(begun), whole);
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(true)), Some(&number(last))));

    // Broken again, and not repaired.
    f.turn(&star(20));
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (last, vec![33])]);
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(false)), Some(&Value::Null)));
    assert_eq!(read.get("unfinished"), Some(&Value::Int(1)));
    // Repaired by another step, which is the one that is named.
    let again = f.turn(&back(&star(20)));
    let repaired = [(begun, but(&[20, 33])), (last, vec![33]), (again, vec![20])];
    assert_eq!(f.finished(begun), repaired);
    // One undo after another names the steps that stood before, and a redo the later ones again.
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (last, vec![33])]);
    f.undo();
    assert_eq!(f.finished(begun), whole);
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    (0..3).for_each(|_| f.redo());
    assert_eq!(f.finished(begun), repaired);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    // A step that a new turn replaced is gone for good.
    f.undo();
    f.undo();
    let other = f.turn(&star(33));
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);

    // A step back into an entry leaves each orbit to the step since which it stood there, and its undo gives back the rest.
    let part = f.inside(other, 0);
    assert_eq!(f.finished(begun), whole);
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);
    let mends = back(&star(33));
    let mended = f.turn(&[&mends[..], &[1]].concat());
    assert!(!f.finished(begun).iter().any(|(entry, _)| *entry == mended || *entry == part));
    f.inside(mended, mends.len());
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20]), (mended, vec![33])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));

    // Before all of the turns that began another solve is the solve before, and the other is off the line.
    let later = f.import(&star(5));
    assert_eq!(f.finished(later), [(later, but(&[5]))]);
    f.inside(later, 0);
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20]), (mended, vec![33])]);
    assert_eq!(f.layer.solve_record(later).unwrap_err().code, code::REVISION_GONE);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    f.undo();
    assert_eq!(f.finished(later), [(later, but(&[5]))]);
}

/// The arguments of `twist.apply` for item `item` of the menu, pressed at the cap 3.
fn twist(item: u64) -> Value {
    let menu = menu();
    let binding = Binding {
        request: menu_request(&menu.identity, &menu.order, item),
        cap: 3,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("rotation", Value::Object(fields))])
}

/// Never: a solve gets a date that nobody measured, as the opening of an import would be.
#[test]
fn no_date_is_made_up() {
    // Those of the notes, on two days, and none where a note is lost.
    let mut f = Solve::new();
    let begun = f.session("session.new");
    f.turn(&[1, 2, 3]);
    f.done(TWIST_ROW, twist(3));
    CLOCK.fetch_add(DAY, Ordering::SeqCst);
    let last = f.turn(&[4, 5]);
    // The pressed rotation is two of the 1,200 turns, as the history counts it.
    let known = f.read(begun);
    let day = |read: &Value, field: &str| read.get(field).unwrap().as_str().map(|utc| utc[..10].to_owned());
    assert_eq!(
        (known.get("days"), known.get("turns"), known.get("commits")),
        (Some(&number(2)), Some(&number(7)), Some(&number(3)))
    );
    assert!(day(&known, "first").unwrap() < day(&known, "last").unwrap());
    assert_eq!(f.reopened().read(begun), known);
    let without = |orders: &[u64]| {
        let mut store = f.layer.store().clone();
        orders.iter().for_each(|order| drop(store.notes.remove(order)));
        open(store).solve_record(begun).unwrap()
    };
    let read = without(&[last]);
    assert_eq!(
        (read.get("days"), read.get("last"), read.get("turns")),
        (Some(&Value::Null), Some(&Value::Null), known.get("turns"))
    );
    assert_eq!((read.get("first"), read.get("macros")), (known.get("first"), Some(&Value::Null)));
    let read = without(&[begun]);
    assert_eq!(
        (read.get("first"), read.get("days"), read.get("last")),
        (Some(&Value::Null), known.get("days"), known.get("last"))
    );

    // An import has the time of the import, and what was done before it is not known.
    let (mut f, begun) = Solve::mixed();
    f.turn(&star(20));
    let read = f.read(begun);
    for field in ["first", "days", "turns", "commits", "macros"] {
        assert_eq!(read.get(field), Some(&Value::Null), "{field}");
    }
    assert!(day(&read, "last").is_some());
    let begins = &read.get("finished").and_then(Value::as_array).unwrap()[0];
    assert_eq!((begins.get("entry"), begins.get("utc")), (Some(&number(begun)), Some(&Value::Null)));
    // The start of a journal that opens at a state has no date either.
    let solved = Solve::new().read(0);
    assert_eq!(
        (solved.get("first"), solved.get("last"), solved.get("days")),
        (Some(&Value::Null), Some(&Value::Null), Some(&number(0)))
    );
}

/// What the record says of a whole solve: its puzzle and start, its counts, and the macros of the committed words, those of
/// the draft's phases among them.
#[test]
fn a_record_says_what_the_solver_did() {
    let mut f = Solve::new();
    let mixed = f.stage(7);
    let begun = f.draft();
    let save = |name: &str, letters: &[i64]| {
        json::object([
            ("confirm", Value::Bool(true)),
            ("name", text(name)),
            ("word", json::object([("recipe", word(letters))])),
        ])
    };
    let pin = |name: &str| json::object([("record", text(&macro_record(name))), ("version", Value::Int(1))]);
    f.done(MACRO_SAVE_ROW, save("a", &[1, 2]));
    f.done(MACRO_SAVE_ROW, save("b", &[9]));
    let add = |f: &mut Solve, phase: &str, name: &str| {
        f.done("macro.add", json::object([("macro", pin(name)), ("phase", text(phase))]));
    };
    f.empty("Core");
    // Prepare with b, a in the Core, and b again.
    add(&mut f, "Prepare", "b");
    add(&mut f, "Core", "a");
    add(&mut f, "Cleanup", "b");
    f.draft();
    f.draft();
    // The first turn of the draft alone: only the macro that it is of counts.
    let shown = f.preview_of(json::object([("draft", solving::draft_ref())]));
    let part = json::object([("first", Value::Int(1)), ("preview", shown.get("preview").unwrap().clone())]);
    let part = f.preview_of(json::object([("draft", json::object([("part", part)]))]));
    f.done("operation.execute", part);
    f.empty("Prepare");
    f.empty("Cleanup");
    f.draft();
    let seven = f.turn(&[7]);
    let read = f.read(begun);
    assert_eq!(read.get("macros").unwrap().canonical(), r#"[{"name":"a","times":3},{"name":"b","times":3}]"#);
    assert_eq!((read.get("turns"), read.get("commits")), (Some(&number(4 + 4 + 1 + 2 + 1)), Some(&number(5))));
    assert_eq!((read.get("start"), read.get("practice")), (Some(&text("mixed")), Some(&Value::Bool(false))));
    assert_eq!(read.get("puzzle"), Some(&text("jumble-off")));
    assert_eq!(f.reopened().read(begun), read);
    // Back before the last commit's only turn: it is no commit that stands.
    f.inside(seven, 0);
    let read = f.read(begun);
    assert_eq!((read.get("turns"), read.get("commits")), (Some(&number(4 + 4 + 1 + 2)), Some(&number(4))));

    // The whole puzzle, and the step that did it.
    while f.layer.head_entry().unwrap().0 != begun {
        f.undo();
    }
    let last = f.turn(&back(&mixed));
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(true)), Some(&number(last))));
    assert_eq!(read.get("unfinished"), Some(&number(0)));
    let receipt = f.press(COMPLETION, json::object([("completion", reference(begun, Some(last)))]));
    assert_eq!(receipt.status, Status::Accepted);

    let mut f = Solve::new();
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    let read = f.read(0);
    assert_eq!((read.get("puzzle"), read.get("complete")), (Some(&text("jumble-on")), Some(&Value::Bool(true))));
    assert_eq!((read.get("entry"), read.get("start")), (Some(&number(0)), Some(&text("home"))));
}
