//! The layers of locks (ADR-D01.65, revision 7): the rows that keep, switch and take away a layer, every way that changes
//! the puzzle against a closed one, and what the window reads of them. What must never happen:
//!
//! - A change of the puzzle, by whatever way, that moves something a closed layer holds.
//! - A layer that lets something pass because nobody can say what it holds.
//! - A layer that is opened or closed by the program, by a script, or by a step back or forward of either history.
//! - A refused change that leaves a preview, a token or a record changed.
//! - A set or a block that a closed layer holds changes.
//! - A lock of a place that is taken for a stronger or a weaker one than was asked for.
//! - A block that is joined and not told, or told twice.
//! - A block that is carried to other places than its word takes it, twice for one press, or by anybody but the solver.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::layer::locks::probe;
use c600_command::{
    code, draft_args, Caller, CommandLayer, Direction, Error, HeadlessFrames, JobOutput, MemoryStore, Overlay,
    Provenance, Receipt, RecordValue, Secret, Shell, Status, Table, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW,
    MARK_PREFIX, ONE_KEY_ROW, PARTIAL_UNDO_ROW, POLICY_ROW, RECORD_ROW, ROLLBACK_ROW, SET_SAVE_RECORD, TWIST_ROW,
};
use c600_jumble::{codes::PIECE_WOULD_MOVE, twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet, Snapshot};

const SAVE: &str = "protection.layer.save";
const SWITCH: &str = "protection.layer.switch";
const REMOVE: &str = "protection.layer.remove";
const RESTORE: &str = "session.checkpoint.restore";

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

fn menu() -> &'static Menu {
    static MENU: OnceLock<Menu> = OnceLock::new();
    MENU.get_or_init(read_menu)
}

fn read_menu() -> Menu {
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

fn numbers(list: &[u64]) -> Value {
    Value::Array(list.iter().map(|&n| number(n)).collect())
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![object([("kind", text("word")), ("moves", moves)])])
}

fn object<'a>(fields: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// `args` with one member replaced, added or, for `None`, removed.
fn with(args: &Value, name: &str, value: Option<Value>) -> Value {
    let Value::Object(mut fields) = args.clone() else { panic!("an object") };
    match value {
        Some(value) => fields.insert(name.to_owned(), value),
        None => fields.remove(name),
    };
    Value::Object(fields)
}

fn holds(places: &[u64], pieces: &[u64], groups: &[&str], orbits: &[u64]) -> Value {
    let groups = Value::Array(groups.iter().map(|group| text(group)).collect());
    object([("places", numbers(places)), ("pieces", numbers(pieces)), ("groups", groups), ("orbits", numbers(orbits))])
}

fn nothing() -> Value {
    holds(&[], &[], &[], &[])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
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

fn refusal(receipt: &Receipt) -> &Error {
    match &receipt.status {
        Status::Refused(error) => error,
        other => panic!("not refused: {other:?}"),
    }
}

/// Menu item `index` at `cap`. At cap 0 the items 1 to 11 are retained, and 12 to 59 leave the grid.
fn item(cap: u32, index: u64) -> Binding {
    let menu = menu();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let request = menu_request(&menu.identity, &menu.order, index);
    Binding { request, cap, operation: Operation::MenuDirect, menu: Some(pin) }
}

fn letter(binding: &Binding) -> Value {
    let Value::Object(mut fields) = binding.to_json() else { panic!("an object") };
    let cap = fields.remove("cap").unwrap();
    object([("cap", cap), ("letter", Value::Object(fields))])
}

/// The revision, the length of the journal, the versions of the records, and the next steps back and forward.
type Stands = (String, usize, Vec<(String, u64)>, [Option<u64>; 4]);

impl Solve {
    fn new() -> Solve {
        Solve::over(Solve::from(kernel().solved()))
    }

    /// A solve that starts with the puzzle as `letters` leave it.
    fn mixed(letters: &[i64]) -> Solve {
        let k = kernel();
        let turned = k.derive(&k.solved(), &k.word(letters).unwrap(), &ProtectedSet::none()).unwrap();
        let c600_kernel::Derivation::Derived(turned) = turned else { panic!("refused") };
        Solve::over(Solve::from(turned.state))
    }

    fn from(start: Snapshot) -> CommandLayer {
        let store = MemoryStore::default();
        let mut layer =
            CommandLayer::new(kernel(), Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(ctx(), read_menu()).unwrap();
        layer
    }

    /// A solve in which a program saves the sets.
    fn over(layer: CommandLayer) -> Solve {
        let mut solve = Solve::alone(layer);
        solve.layer.serve_row("set.save", Overlay { module: "tools/sets".into(), entry: "save".into() }).unwrap();
        solve
    }

    /// A solve in which the solver saves the sets by a press, as in the product.
    fn alone(mut layer: CommandLayer) -> Solve {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    /// The solve as a start of the program opens it. Every action is one that a journal on a disk can hold.
    fn opened(store: MemoryStore) -> Solve {
        Solve::over(Solve::reopen(store))
    }

    fn reopen(store: MemoryStore) -> CommandLayer {
        for t in &store.log {
            assert_eq!(c600_command::Transaction::from_json(&t.to_json()).as_ref(), Some(t), "{}", t.row);
        }
        let layer = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), read_menu()).unwrap();
        assert_eq!(layer.recovery(), None);
        layer
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    /// Keeps a new layer and gives the name of its record.
    fn keep(&mut self, name: &str, holds: Value, on: bool) -> String {
        let before: Vec<String> = self.layer.records().keys().cloned().collect();
        self.done(SAVE, object([("name", text(name)), ("holds", holds), ("on", Value::Bool(on))]));
        let mut new = self.layer.records().keys().filter(|name| !before.contains(name));
        new.next().expect("a record").clone()
    }

    fn at(&self, record: &str) -> Value {
        let version = self.layer.records()[record].version;
        object([("record", text(record)), ("version", number(version))])
    }

    fn switch(&mut self, record: &str, on: bool) {
        let mut args = vec![("layer", self.at(record)), ("on", Value::Bool(on))];
        args.extend((!on).then_some(("confirm", Value::Bool(true))));
        self.done(SWITCH, object(args));
    }

    fn remove(&mut self, record: &str) {
        let args = object([("layer", self.at(record)), ("confirm", Value::Bool(true))]);
        self.done(REMOVE, args);
    }

    fn policy(&mut self, policy: &str) {
        self.done(POLICY_ROW, object([("confirm", Value::Bool(true)), ("policy", text(policy))]));
    }

    fn lock_orbits(&mut self, orbits: &[u64]) {
        let args = object([("confirm", Value::Bool(true)), ("orbits", numbers(orbits))]);
        self.done("protection.orbit.set", args);
    }

    /// The press of `set.save` and the end of its job.
    fn try_set(&mut self, name: &str, kind: &str, members: &[u64], replace: bool) -> Receipt {
        let mut args = vec![("kind", text(kind)), ("members", numbers(members)), ("name", text(name))];
        args.extend(replace.then_some(("replace", Value::Bool(true))));
        let receipt = self.press("set.save", object(args));
        let Status::Running(job) = receipt.status else { return receipt };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        let member = |&n: &u64| object([("int", text(&n.to_string()))]);
        let members = Value::Array(members.iter().map(member).collect());
        let payload = object([("kind", text(kind)), ("members", members), ("name", text(name))]);
        let record = RecordValue { payload, provenance: "block".into() };
        let records = BTreeMap::from([(SET_SAVE_RECORD.to_owned(), record)]);
        self.layer
            .finish_program_job_with(job, Ok(JobOutput { value: Value::Null, views: Vec::new(), records }))
            .unwrap()
    }

    fn set(&mut self, name: &str, kind: &str, members: &[u64]) {
        let receipt = self.try_set(name, kind, members, false);
        assert!(landed(&receipt), "{:?}", receipt.status);
    }

    /// Previews `args` and shows the preview; gives the arguments of its commit.
    fn preview(&mut self, args: Value) -> Value {
        let receipt = self.press("operation.preview", args);
        let Status::Running(id) = receipt.status else { panic!("no preview: {:?}", receipt.status) };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        object([("preview", number(id))])
    }

    fn try_turn(&mut self, letters: &[i64]) -> Receipt {
        let args = self.preview(draft_args(&word(letters)));
        self.press("operation.execute", args)
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let receipt = self.try_turn(letters);
        assert!(landed(&receipt), "{:?}", receipt.status);
        self.layer.position().order
    }

    fn try_step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.press(row, object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]))
    }

    fn step(&mut self, direction: Direction) {
        let receipt = self.try_step(direction);
        assert!(landed(&receipt), "{:?}", receipt.status);
    }

    fn desk(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.desk_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.press(row, object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]))
    }

    fn jumble_on(&mut self) {
        let revision = self.layer.revision().to_json();
        self.done(JUMBLE_ON_ROW, object([("revision", revision)]));
    }

    fn try_twist(&mut self, cap: u32, index: u64) -> Receipt {
        let args = with(&letter(&item(cap, index)), "revision", Some(self.layer.revision().to_json()));
        self.press(JUMBLE_TWIST_ROW, args)
    }

    /// Everything that a refused change may not touch.
    fn stands(&self) -> Stands {
        let layer = &self.layer;
        // A start of the program begins another epoch, and nothing else of it is new.
        let revision = c600_command::Revision { epoch: 0, ..layer.revision().clone() };
        macro_rules! target {
            ($hint:expr) => {
                $hint.map(|hint| hint.target)
            };
        }
        (
            format!("{revision:?}"),
            layer.store().log.len(),
            layer.records().iter().map(|(name, held)| (name.clone(), held.version)).collect(),
            [
                target!(layer.undo_hint(Direction::Undo)),
                target!(layer.undo_hint(Direction::Redo)),
                target!(layer.desk_hint(Direction::Undo)),
                target!(layer.desk_hint(Direction::Redo)),
            ],
        )
    }

    fn locks(&self, asked: Value) -> Value {
        self.layer.solve_locks(&asked).unwrap()
    }

    /// The layers that the window reads.
    fn layers(&self) -> Vec<Value> {
        self.locks(object([])).get("layers").and_then(Value::as_array).unwrap().to_vec()
    }

    /// The piece that stands at `place` with Jumble off.
    fn on(&self, place: u64) -> u64 {
        standing(self.layer.snapshot(), place)
    }
}

fn standing(state: &Snapshot, place: u64) -> u64 {
    let slot = kernel().slot_positions().iter().position(|&at| at as u64 == place).unwrap();
    kernel().slot_positions()[state.labels()[slot] as usize] as u64
}

/// The places that the letter `letter` moves a piece away from, ascending.
fn moved_places(letter: i32) -> Vec<u64> {
    let k = kernel();
    let (from, to) = k.letter_pairs(letter).unwrap();
    let at = |slot: i32| k.slot_positions()[slot as usize];
    let mut places: Vec<u64> =
        from.iter().zip(to).filter(|(from, to)| at(**from) != at(**to)).map(|(from, _)| at(*from) as u64).collect();
    places.sort_unstable();
    places.dedup();
    places
}

fn orbit_of(place: u64) -> u64 {
    kernel().position_orbits()[place as usize] as u64
}

/// The members of `touched` in the refusal `receipt`, which must be by a layer.
fn touched(receipt: &Receipt) -> Vec<Value> {
    let error = refusal(receipt);
    assert_eq!(error.code, PIECE_WOULD_MOVE, "{error:?}");
    let told = error.to_json().get("touched").and_then(Value::as_array).map(<[Value]>::to_vec);
    told.unwrap_or_else(|| panic!("no layer refuses: {error:?}"))
}

// ----- the rows -----

/// A new layer has the next number and a version, stands in no history, moves nothing, and the reading shows it.
#[test]
fn a_layer_is_kept_switched_and_taken_away_and_stands_in_no_history() {
    let mut f = Solve::new();
    f.turn(&[1]);
    f.done("orbit.switch", object([("orbit", Value::Int(33))]));
    f.lock_orbits(&[5]);
    let (digest, hints) = (f.layer.revision().digest.clone(), f.stands().3);
    let protection = f.layer.revision().protection;

    let cross = f.keep("Cross", holds(&[812], &[7, 7, 3], &[], &[3]), true);
    let open = f.keep("Later", nothing(), false);
    assert_eq!((cross.as_str(), open.as_str()), ("lock/1", "lock/2"));
    assert_eq!(f.layer.revision().protection, protection + 2, "a change of the locks makes an open preview old");
    let payload = &f.layer.record(&cross).unwrap().payload;
    let kept =
        object([("name", text("Cross")), ("on", Value::Bool(true)), ("holds", holds(&[812], &[3, 7], &[], &[3]))]);
    assert_eq!(payload, &kept);

    f.switch(&open, true);
    f.switch(&cross, false);
    f.switch(&cross, true);
    assert_eq!((f.at(&cross), f.at(&open)), (f.at("lock/1"), f.at("lock/2")));
    assert_eq!(f.layer.records()[&cross].version, 3);
    f.remove(&open);
    assert_eq!(f.layer.record(&open).unwrap().payload, Value::Null);
    assert_eq!(f.layers().len(), 2, "the layer Cross and the orbit that is locked by itself");
    // A number is never given twice.
    assert_eq!(f.keep("Again", nothing(), false), "lock/3");
    assert_eq!((f.layer.revision().digest.clone(), f.stands().3), (digest, hints));

    let again = Solve::opened(f.layer.store().clone());
    assert_eq!((again.layers(), again.stands().2, again.stands().3), (f.layers(), f.stands().2, f.stands().3));
}

/// Never: a record that means something else than a layer closes one. An earlier build let another row write such a name:
/// the solve opens with it, it is no layer, and the next new layer does not take its number.
#[test]
fn a_record_of_an_earlier_build_is_no_layer() {
    let mut f = Solve::new();
    let cross = object([("name", text("Cross")), ("on", Value::Bool(true)), ("holds", holds(&[], &[], &[], &[0]))]);
    let mut own = |name: &str, payload: Value| {
        f.done(RECORD_ROW, object([("payload", payload), ("provenance", text("{}\n")), ("record", text(name))]));
    };
    own("lock-4", cross);
    own("lock-x", numbers(&[1]));
    let mut store = f.layer.store().clone();
    for (at, name) in ["lock/4", "lock/x"].into_iter().enumerate() {
        store.log[at].record.as_mut().unwrap().name = name.to_owned();
        store.log[at].history = None;
    }
    let mut f = Solve::opened(store);
    assert_eq!(f.layers(), []);
    f.turn(&[1]);
    assert_eq!(f.keep("First", nothing(), false), "lock/5");
    assert_eq!(f.layers().len(), 1);
    let named = object([("layer", f.at("lock/4")), ("on", Value::Bool(false))]);
    assert_eq!(refusal(&f.press(SWITCH, named)).code, code::REVISION_GONE);
}

/// Letting go of something asks once, whatever the way: the switch, the layer taken away, a member taken out. Closing, and
/// what lets go of nothing, asks nothing.
#[test]
fn only_letting_go_asks() {
    let mut f = Solve::new();
    f.set("ring", "position", &[40, 41]);
    let full = || holds(&[812], &[7], &["set/ring"], &[3]);
    let record = f.keep("Cross", full(), true);
    let save = |f: &Solve, holds: Value, on: bool, confirm: Option<bool>| {
        let args =
            object([("layer", f.at("lock/1")), ("name", text("Cross")), ("holds", holds), ("on", Value::Bool(on))]);
        with(&args, "confirm", confirm.map(Value::Bool))
    };
    let less = [
        holds(&[], &[7], &["set/ring"], &[3]),
        holds(&[812], &[], &["set/ring"], &[3]),
        holds(&[812], &[7], &[], &[3]),
        holds(&[812], &[7], &["set/ring"], &[]),
        holds(&[813], &[7], &["set/ring"], &[3]),
    ];
    let asks = |f: &mut Solve, row: &str, args: Value| {
        let before = f.stands();
        for confirm in [None, Some(Value::Bool(false))] {
            let receipt = f.press(row, with(&args, "confirm", confirm));
            assert_eq!(refusal(&receipt).code, code::CONFIRMATION_REQUIRED, "{row}");
        }
        assert_eq!(f.stands(), before);
    };
    for fewer in &less {
        let args = save(&f, fewer.clone(), true, None);
        asks(&mut f, SAVE, args);
    }
    let args = save(&f, full(), false, None);
    asks(&mut f, SAVE, args);
    let args = object([("layer", f.at(&record)), ("on", Value::Bool(false))]);
    asks(&mut f, SWITCH, args);
    let args = object([("layer", f.at(&record))]);
    asks(&mut f, REMOVE, args);

    // More, another name and the same again let go of nothing.
    let args = save(&f, holds(&[812, 813], &[7, 8], &["set/ring"], &[3, 4]), true, None);
    f.done(SAVE, args);
    let args = save(&f, less[0].clone(), true, Some(true));
    f.done(SAVE, args);
    f.switch(&record, false);
    // An open layer holds nothing, so nothing is let go.
    let args = save(&f, nothing(), false, None);
    f.done(SAVE, args);
    f.done(SWITCH, object([("layer", f.at(&record)), ("on", Value::Bool(true))]));
    // A closed layer that holds nothing lets nothing go either.
    f.done(REMOVE, object([("layer", f.at(&record))]));
}

/// A press that is not in the form, or that names what is not there, is refused and changes nothing.
#[test]
fn a_layer_that_cannot_be_is_refused() {
    let mut f = Solve::new();
    f.set("ring", "position", &[40, 41]);
    let record = f.keep("Cross", nothing(), false);
    let old = f.at(&record);
    f.switch(&record, true);
    let new = object([("name", text("B")), ("holds", nothing()), ("on", Value::Bool(true))]);
    let holding = |holds: Value| with(&new, "holds", Some(holds));
    let of = |name: &str, value: Value| holding(with(&nothing(), name, Some(value)));
    let many: Vec<u64> = (0..4_097).collect();
    let form = [
        with(&new, "name", None),
        with(&new, "on", None),
        with(&new, "holds", None),
        with(&new, "on", Some(Value::Null)),
        with(&new, "layer", Some(Value::Null)),
        with(&new, "layer", Some(text("lock/1"))),
        with(&new, "confirm", Some(Value::Null)),
        with(&new, "more", Some(Value::Null)),
        with(&new, "name", Some(text(""))),
        with(&new, "name", Some(text(" B"))),
        with(&new, "name", Some(text("two\nlines"))),
        with(&new, "name", Some(text(&"n".repeat(81)))),
        holding(Value::Null),
        holding(with(&nothing(), "orbits", None)),
        holding(with(&nothing(), "more", Some(numbers(&[])))),
        of("places", numbers(&[177_120])),
        of("pieces", Value::Array(vec![Value::Int(-1)])),
        of("orbits", numbers(&[35])),
        of("places", numbers(&many)),
        of("pieces", numbers(&many)),
        of("groups", Value::Array(vec![Value::Int(3)])),
    ];
    let gone = [
        of("groups", Value::Array(vec![text("set/gone")])),
        of("groups", Value::Array(vec![text("filter/saved/ring")])),
        of("groups", Value::Array(vec![text("macro/ring")])),
        of("groups", Value::Array(vec![text("block/current")])),
    ];
    let before = f.stands();
    for args in &form {
        let receipt = f.press(SAVE, args.clone());
        assert_eq!(refusal(&receipt).code, code::ARGUMENT_FORM, "{args:?}: {:?}", receipt.status);
    }
    for args in &gone {
        let receipt = f.press(SAVE, args.clone());
        assert_eq!(refusal(&receipt).code, code::NAMED_OBJECT_INVALID, "{args:?}: {:?}", receipt.status);
    }
    let said = f.press(SAVE, gone[1].clone());
    assert!(refusal(&said).detail.contains("no fixed members"), "{:?}", said.status);
    // An older version of a layer, and one that nobody kept.
    let other = object([("record", text("lock/9")), ("version", number(1))]);
    for layer in [old, other] {
        let on = object([("layer", layer.clone()), ("on", Value::Bool(true))]);
        for (row, args) in [
            (SAVE, with(&new, "layer", Some(layer.clone()))),
            (SWITCH, on),
            (REMOVE, object([("layer", layer), ("confirm", Value::Bool(true))])),
        ] {
            assert_eq!(refusal(&f.press(row, args)).code, code::REVISION_GONE, "{row}");
        }
    }
    let null = object([("layer", f.at(&record)), ("on", Value::Null)]);
    assert_eq!(refusal(&f.press(SWITCH, null)).code, code::ARGUMENT_FORM);
    assert_eq!(f.stands(), before);

    for n in 2..=64 {
        f.keep(&format!("layer {n}"), nothing(), false);
    }
    let full = f.press(SAVE, new.clone());
    assert!(refusal(&full).detail.contains("64"), "{:?}", full.status);
    f.remove(&record);
    f.done(SAVE, new);
}

/// No script and no recording has a hand in the locks.
#[test]
fn no_script_opens_or_closes_a_layer() {
    let mut f = Solve::new();
    let record = f.keep("Cross", holds(&[812], &[], &[], &[]), true);
    let before = f.stands();
    let args = [
        (SAVE, object([("name", text("B")), ("holds", nothing()), ("on", Value::Bool(true))])),
        (SWITCH, object([("layer", f.at(&record)), ("on", Value::Bool(false)), ("confirm", Value::Bool(true))])),
        (REMOVE, object([("layer", f.at(&record)), ("confirm", Value::Bool(true))])),
    ];
    for (row, args) in args {
        let mut invocation = f.shell.prepare(&f.layer, row, args).unwrap();
        invocation.token = None;
        let receipt = f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
        assert!(!landed(&receipt), "{row}: {:?}", receipt.status);
    }
    assert_eq!(f.stands(), before);
}

// ----- every way that changes the puzzle -----

type Way = fn(&mut Solve) -> Receipt;

fn restore(f: &mut Solve) -> Receipt {
    let mark = object([("record", text("checkpoint/start")), ("version", number(1))]);
    f.press(RESTORE, object([("checkpoint", mark), ("confirm", Value::Bool(true))]))
}

fn mark(f: &mut Solve) {
    let args = object([("name", text("start")), ("revision", f.layer.revision().to_json())]);
    f.done("session.checkpoint.save", args);
}

fn reset(f: &mut Solve) -> Receipt {
    f.press("session.reset", object([("session", text("solve")), ("confirm", Value::Bool(true))]))
}

fn part(f: &mut Solve) -> Receipt {
    let (entry, applied) = f.layer.head_entry().expect("a commit");
    let keep = Value::Int(applied as i64 - 1);
    f.press(PARTIAL_UNDO_ROW, object([("entry", number(entry)), ("move", keep)]))
}

fn roll_back(f: &mut Solve) -> Receipt {
    let first = f.layer.store().log.iter().find(|t| t.row == "operation.execute").unwrap().order;
    let hint = f.layer.rollback_hint(first).expect("a target");
    f.press(ROLLBACK_ROW, object([("hint", hint.to_json())]))
}

/// Shows the word of one retained and one menu item at cap 0 and commits it.
fn jumble_word(f: &mut Solve) -> Receipt {
    let letters = Value::Array(vec![letter(&item(0, 1)), letter(&item(0, 12))]);
    f.preview(object([("draft", object([("letters", letters)]))]));
    let args = f.layer.word_preview().expect("a preview").commit_args();
    f.press(JUMBLE_WORD_ROW, args)
}

/// Requires that `way` is refused by every kind of closed layer, by its name, its first step and one of the pieces that
/// `places` hold now, that nothing changes, and that it goes through when the layers are open again.
fn refused_by_every_layer(f: &mut Solve, name: &str, places: &[u64], on: &dyn Fn(&Solve, u64) -> u64, way: Way) {
    let place = places[places.len() / 2];
    let piece = on(f, place);
    let (ring, pair) = (format!("ring {name}"), format!("pair {name}"));
    f.set(&ring, "position", &[place]);
    f.set(&pair, "identity", &[piece]);
    // With Jumble on a piece that turns in its place is moved as well, so this one is outside of the turned part.
    let cap: Vec<u64> = (1..=11).flat_map(moved_places).collect();
    let free = (0..177_120).find(|place| !cap.contains(place) && orbit_of(*place) < 35).unwrap();
    for policy in ["net", "strict"] {
        if (policy == "strict") != (f.layer.policy() == c600_kernel::ProtectionMode::Strict) {
            f.policy(policy);
        }
        for (kind, held) in [
            ("place", holds(&[place], &[], &[], &[])),
            ("piece", holds(&[], &[piece], &[], &[])),
            ("set of places", holds(&[], &[], &[&format!("set/{ring}")], &[])),
            ("set of pieces", holds(&[], &[], &[&format!("set/{pair}")], &[])),
            ("orbit", holds(&[], &[], &[], &[orbit_of(piece)])),
        ] {
            let said = format!("{name}, {policy}, {kind}");
            let first = f.keep("Elsewhere", holds(&[free], &[], &[], &[]), true);
            let record = f.keep("Cross", held, true);
            let layer = f.at(&record);
            let before = f.stands();
            let receipt = way(f);
            assert!(!landed(&receipt), "{said}: it went through");
            let rows = touched(&receipt);
            let [row] = &rows[..] else { panic!("{said}: {rows:?}") };
            assert_eq!((row.get("layer"), row.get("name")), (Some(&layer), Some(&text("Cross"))), "{said}");
            // A return over a locked orbit is refused by its two ends, before a turn of the way is made.
            let turned = policy == "strict" && (name, kind) != ("return", "orbit");
            assert_eq!(row.get("step").and_then(Value::as_i64).is_some(), turned, "{said}: {row:?}");
            if kind != "orbit" {
                assert_eq!(row.get("pieces"), Some(&numbers(&[piece])), "{said}");
            }
            assert!(refusal(&receipt).detail.contains("Cross"), "{said}: {:?}", receipt.status);
            assert_eq!(f.stands(), before, "{said}");
            f.remove(&record);
            f.remove(&first);
        }
    }
    let receipt = way(f);
    assert!(landed(&receipt), "{name}: {:?}", receipt.status);
}

/// With Jumble off: the commit of a word, a turn, a step back and forward, back to an earlier action, a part of a word, the
/// return to a mark, a macro by its key and the reset.
#[test]
fn no_way_with_jumble_off_moves_what_a_closed_layer_holds() {
    let on = |f: &Solve, place: u64| f.on(place);
    let places = moved_places(1);
    let mut f = Solve::new();
    mark(&mut f);
    refused_by_every_layer(&mut f, "commit", &places, &on, |f| f.try_turn(&[1]));
    refused_by_every_layer(&mut f, "twist", &places, &on, |f| {
        let args = letter(&item(0, 1));
        let args =
            object([("cap", args.get("cap").unwrap().clone()), ("rotation", args.get("letter").unwrap().clone())]);
        f.press(TWIST_ROW, args)
    });
    refused_by_every_layer(&mut f, "undo", &places, &on, |f| f.try_step(Direction::Undo));
    refused_by_every_layer(&mut f, "redo", &places, &on, |f| f.try_step(Direction::Redo));
    let own =
        object([("payload", Value::Array(vec![Value::Int(1)])), ("provenance", text("{}\n")), ("record", text("w"))]);
    f.done(RECORD_ROW, own);
    refused_by_every_layer(&mut f, "one key", &places, &on, |f| {
        f.press(ONE_KEY_ROW, object([("draft", object([("record", text("w"))]))]))
    });
    f.turn(&[1, 1, 1]);
    refused_by_every_layer(&mut f, "part", &places, &on, part);
    refused_by_every_layer(&mut f, "rollback", &places, &on, roll_back);
    refused_by_every_layer(&mut f, "return", &places, &on, restore);
    f.turn(&[1]);
    refused_by_every_layer(&mut f, "reset", &places, &on, reset);
}

/// With Jumble on: a turn of the menu, a word, a step back and forward, the return to a mark and the reset.
#[test]
fn no_way_with_jumble_on_moves_what_a_closed_layer_holds() {
    // Where no letter of the menu has turned a piece off the grid, a place has the piece of the poses.
    let on = |f: &Solve, place: u64| {
        let tables = c600_jumble::levels::tables(&ctx()).unwrap();
        let state = f.layer.jumbled().expect("Jumble is on").state();
        let here =
            |piece: &usize| state.pose_of(*piece).kidx().map(|k| tables.image(&ctx(), *piece, k)) == Some(place as u32);
        (0..c600_kernel::PIECES).find(here).expect("a whole piece") as u64
    };
    let places = moved_places(1);
    let mut f = Solve::new();
    f.jumble_on();
    mark(&mut f);
    refused_by_every_layer(&mut f, "twist", &places, &on, |f| f.try_twist(0, 1));
    refused_by_every_layer(&mut f, "undo", &places, &on, |f| f.try_step(Direction::Undo));
    refused_by_every_layer(&mut f, "redo", &places, &on, |f| f.try_step(Direction::Redo));
    refused_by_every_layer(&mut f, "return", &places, &on, restore);
    refused_by_every_layer(&mut f, "word", &places, &on, jumble_word);
}

/// What was shown or pressed before a layer closed is not made after it: the preview of a word, the press of a turn and of a
/// step back, with Jumble off and on.
#[test]
fn what_was_shown_before_a_layer_closed_is_not_made() {
    let place = moved_places(1)[0];
    let late = |f: &mut Solve, name: &str, row: &str, args: Value| {
        let pressed = f.shell.prepare(&f.layer, row, args).unwrap();
        let record = f.keep(name, holds(&[place], &[], &[], &[]), true);
        let before = f.stands();
        let receipt = f.layer.invoke(&Caller::Shell, pressed);
        assert!(matches!(receipt.status, Status::Refused(_)), "{name}: {:?}", receipt.status);
        assert_eq!(f.stands(), before, "{name}");
        f.remove(&record);
    };
    let undo = |f: &Solve| object([("hint", f.layer.undo_hint(Direction::Undo).expect("a target").to_json())]);
    let mut f = Solve::new();
    f.turn(&[1]);
    let args = f.preview(draft_args(&word(&[1])));
    late(&mut f, "word", "operation.execute", args);
    let args = undo(&f);
    late(&mut f, "undo", "session.undo", args);
    f.jumble_on();
    assert!(landed(&f.try_twist(0, 1)));
    let args = with(&letter(&item(0, 1)), "revision", Some(f.layer.revision().to_json()));
    late(&mut f, "menu turn", JUMBLE_TWIST_ROW, args);
    let args = undo(&f);
    late(&mut f, "undo of a menu turn", "session.undo", args);
    f.preview(object([("draft", object([("letters", Value::Array(vec![letter(&item(0, 12))]))]))]));
    let args = f.layer.word_preview().expect("a preview").commit_args();
    late(&mut f, "menu word", JUMBLE_WORD_ROW, args);
}

/// A closed layer whose set is missing, as only a journal from elsewhere can bring it, stops every change by its name and
/// the reason, also one that seems not to touch it. Opening it always works, and closing it again does not.
#[test]
fn a_layer_whose_set_is_missing_stops_every_change_until_it_is_open() {
    let places = moved_places(1);
    let free = (0..177_120).find(|place| !places.contains(place)).unwrap();
    let mut f = Solve::new();
    mark(&mut f);
    // Letter 1 is a half turn, so three of them end away from the mark.
    f.turn(&[1, 1, 1]);
    f.step(Direction::Undo);
    f.turn(&[1, 1, 1]);
    f.set("ring", "position", &[free]);
    f.keep("Cross", holds(&[], &[], &["set/ring"], &[]), true);
    let mut store = f.layer.store().clone();
    let kept = store.log.last_mut().unwrap();
    assert_eq!(kept.row, SAVE);
    let value = kept.records[0].value.as_mut().unwrap();
    value.payload = with(&value.payload, "holds", Some(holds(&[], &[], &["set/gone"], &[])));

    let mut f = Solve::opened(store);
    let unjudged = f.layers()[0].get("unjudged").and_then(Value::as_str).unwrap().to_owned();
    assert!(unjudged.contains("gone"), "{unjudged}");
    let ways: [(&str, Way); 6] = [
        ("commit", |f| f.try_turn(&[1])),
        ("a word that moves nothing in the end", |f| f.try_turn(&[1, -1])),
        ("undo", |f| f.try_step(Direction::Undo)),
        ("part", part),
        ("return", restore),
        ("reset", reset),
    ];
    for (name, way) in ways {
        let before = f.stands();
        let receipt = way(&mut f);
        let rows = touched(&receipt);
        assert_eq!(rows[0].get("unjudged"), Some(&text(&unjudged)), "{name}");
        assert_eq!((rows.len(), rows[0].get("layer")), (1, Some(&f.at("lock/1"))), "{name}");
        let error = refusal(&receipt);
        assert!(error.detail.contains("Cross") && error.detail.contains("gone"), "{name}: {error:?}");
        assert_eq!(f.stands(), before, "{name}");
    }
    f.switch("lock/1", false);
    f.turn(&[1]);
    let close = object([("layer", f.at("lock/1")), ("on", Value::Bool(true))]);
    assert_eq!(refusal(&f.press(SWITCH, close)).code, code::NAMED_OBJECT_INVALID);
}

/// With Jumble on a place that no whole piece stands on cannot be closed, and the refusal names it.
#[test]
fn a_place_without_a_whole_piece_cannot_be_closed() {
    let mut f = Solve::new();
    f.jumble_on();
    let receipt = f.try_twist(0, 12);
    assert!(landed(&receipt), "{:?}", receipt.status);
    let tables = c600_jumble::levels::tables(&ctx()).unwrap();
    let state = f.layer.jumbled().unwrap().state().clone();
    let mut whole = vec![false; c600_kernel::PIECES];
    for piece in 0..c600_kernel::PIECES {
        state.pose_of(piece).kidx().into_iter().for_each(|k| whole[tables.image(&ctx(), piece, k) as usize] = true);
    }
    let movable = |piece: &u64| orbit_of(*piece) < 35;
    let empty = (0..177_120).find(|place| movable(place) && !whole[*place as usize]).expect("a piece off the grid");
    let gone = |piece: &u64| state.pose_of(*piece as usize).kidx().is_none();
    let off = (0..177_120).find(|piece| movable(piece) && gone(piece)).unwrap();
    // The centre of the turned cell is off the grid as well, and no turn takes it from its place.
    let centre = (0..177_120).find(|piece| !movable(piece) && gone(piece)).expect("the centre of cap 0");
    let record = f.keep("Cross", holds(&[empty], &[], &[], &[]), false);
    let before = f.stands();
    let close = object([("layer", f.at(&record)), ("on", Value::Bool(true))]);
    let receipt = f.press(SWITCH, close);
    assert!(refusal(&receipt).detail.contains(&empty.to_string()), "{:?}", receipt.status);
    let new = object([("name", text("B")), ("holds", holds(&[empty], &[], &[], &[])), ("on", Value::Bool(true))]);
    assert_eq!(refusal(&f.press(SAVE, new)).code, refusal(&receipt).code);
    assert_eq!(f.stands(), before);
    let fixed = f.keep("Centre", holds(&[centre], &[centre], &[], &[]), true);
    assert_eq!(
        f.layers().iter().map(|row| row.get("unjudged").unwrap().clone()).collect::<Vec<_>>(),
        [text(&format!("no piece stands whole on the place {empty}")), Value::Null,]
    );
    assert!(landed(&f.try_twist(0, 12)), "nothing of the centre can be moved");
    assert!(landed(&f.try_step(Direction::Undo)));
    f.remove(&fixed);
    // The piece itself is one that can be held, wherever it stands.
    f.keep("Piece", holds(&[], &[off], &[], &[]), true);
    let receipt = f.try_step(Direction::Undo);
    assert_eq!(touched(&receipt)[0].get("pieces"), Some(&numbers(&[off])));
}

/// A lock on a place holds the piece that stands there when it closes, and a lock on a piece goes along with the piece.
#[test]
fn a_place_stays_and_a_piece_goes_along() {
    let mut f = Solve::new();
    let place = moved_places(1)[10];
    let piece = f.on(place);
    let there = f.keep("There", holds(&[place], &[], &[], &[]), true);
    let this = f.keep("This", holds(&[], &[piece], &[], &[]), true);
    let named = |receipt: &Receipt| -> Vec<(Value, Value)> {
        let row = |row: &Value| (row.get("name").unwrap().clone(), row.get("pieces").unwrap().clone());
        touched(receipt).iter().map(row).collect()
    };
    let both = |one: u64, two: u64| vec![(text("There"), numbers(&[one])), (text("This"), numbers(&[two]))];
    assert_eq!(named(&f.try_turn(&[1])), both(piece, piece));
    f.switch(&there, false);
    f.switch(&this, false);
    f.turn(&[1]);
    let other = f.on(place);
    assert_ne!(other, piece);
    f.switch(&there, true);
    f.switch(&this, true);
    assert_eq!(named(&f.try_turn(&[1])), both(other, piece));
    let slots = |f: &Solve, record: &str| {
        let asked = object([("layer", f.at(record)), ("slots", Value::Bool(true))]);
        f.locks(asked).get("slots").and_then(Value::as_array).unwrap().to_vec()
    };
    let at = |place: u64| -> Vec<Value> {
        let k = kernel();
        let of = k.slot_positions().iter().enumerate().filter(|(_, &at)| at as u64 == place);
        of.map(|(slot, _)| Value::Int(slot as i64)).collect()
    };
    let now = (0..177_120).find(|&place| f.on(place) == piece).unwrap();
    assert_eq!((slots(&f, &there), slots(&f, &this)), (at(place), at(now)));
}

/// No step back or forward, in the moves or in the desk, opens or closes a layer, and none changes a set that a closed
/// layer holds.
#[test]
fn no_step_of_a_history_touches_a_layer_or_what_it_holds() {
    let mut f = Solve::new();
    let (held, free) = (moved_places(1)[0], (0..177_120).find(|at| !moved_places(1).contains(at)).unwrap());
    f.turn(&[1]);
    f.set("ring", "position", &[free]);
    f.set("other", "position", &[free + 1]);
    let ring = f.keep("Cross", holds(&[], &[], &["set/ring"], &[]), true);
    let open = f.keep("Open", holds(&[held], &[], &[], &[]), false);
    let layers = f.layers();
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    assert!(landed(&f.desk(Direction::Undo)), "the other set is free");
    assert!(landed(&f.desk(Direction::Redo)));
    assert!(landed(&f.desk(Direction::Undo)));
    assert_eq!(f.layers(), layers);
    // The step before it made the set that the layer holds.
    let before = f.stands();
    let refused = f.desk(Direction::Undo);
    assert!(refusal(&refused).detail.contains("Cross"), "{:?}", refused.status);
    assert_eq!(f.stands(), before);
    let refused = f.try_set("ring", "position", &[free, free + 2], true);
    assert!(refusal(&refused).detail.contains("Cross"), "{:?}", refused.status);
    assert_eq!(f.stands(), before);
    f.switch(&ring, false);
    assert!(landed(&f.desk(Direction::Undo)));
    assert!(landed(&f.desk(Direction::Redo)));
    assert!(landed(&f.try_set("ring", "position", &[free, held], true)));
    f.switch(&ring, true);
    assert_eq!(f.layers()[0].get("groups").and_then(Value::as_array).unwrap()[0].get("members"), Some(&number(2)));
    assert_eq!(touched(&f.try_turn(&[1]))[0].get("name"), Some(&text("Cross")));
    assert_eq!(f.layer.record(&open).unwrap().payload.get("on"), Some(&Value::Bool(false)));
}

/// A set that is saved while its layer closes finds the layer closed when its job ends.
#[test]
fn a_set_whose_layer_closes_under_its_job_is_not_changed() {
    let mut f = Solve::new();
    f.set("ring", "position", &[40]);
    let record = f.keep("Cross", holds(&[], &[], &["set/ring"], &[]), false);
    let args = object([
        ("kind", text("position")),
        ("members", numbers(&[41])),
        ("name", text("ring")),
        ("replace", Value::Bool(true)),
    ]);
    let Status::Running(job) = f.press("set.save", args).status else { panic!("no job") };
    f.layer.take_program_job().unwrap();
    f.switch(&record, true);
    let members = Value::Array(vec![object([("int", text("41"))])]);
    let payload = object([("kind", text("position")), ("members", members), ("name", text("ring"))]);
    let records = BTreeMap::from([(SET_SAVE_RECORD.to_owned(), RecordValue { payload, provenance: "b".into() })]);
    let done = f.layer.finish_program_job_with(job, Ok(JobOutput { value: Value::Null, views: Vec::new(), records }));
    assert!(!landed(&done.unwrap()));
    assert_eq!(f.layer.records()["set/ring"].version, 1);
}

// ----- what the window reads -----

/// The list has the layers by their numbers, then the orbits that are locked by themselves; a preview tells every closed
/// lock that it touches.
#[test]
fn the_window_reads_the_layers_and_what_a_preview_touches() {
    let mut f = Solve::new();
    let places = moved_places(1);
    let (place, piece) = (places[0], places[1]);
    f.set("ring", "position", &[places[2], places[3]]);
    f.lock_orbits(&[orbit_of(place)]);
    let own = (0..35).find(|orbit| ![place, piece].map(orbit_of).contains(orbit)).unwrap();
    let cross = f.keep("Cross", holds(&[place], &[piece], &["set/ring"], &[own]), true);
    f.keep("Open", holds(&[place], &[], &[], &[]), false);
    f.policy("strict");
    let all = f.locks(object([]));
    assert_eq!((all.get("policy"), all.get("omitted")), (Some(&text("strict")), Some(&number(0))));
    let layers = f.layers();
    let names: Vec<_> = layers.iter().map(|layer| layer.get("name").unwrap().clone()).collect();
    let single = format!("O{:02}", orbit_of(place));
    assert_eq!(names, [text("Cross"), text("Open"), text(&single)]);
    let group = object([
        ("name", text("ring")),
        ("kind", text("position")),
        ("members", number(2)),
        ("missing", Value::Bool(false)),
    ]);
    let slots = |f: &Solve, asked: Vec<(&str, Value)>| f.locks(object(asked)).get("slots").unwrap().clone();
    let held = slots(&f, vec![("layer", f.at(&cross)), ("slots", Value::Bool(true))]);
    let count = number(held.as_array().unwrap().len() as u64);
    let row = object([
        ("layer", f.at(&cross)),
        ("orbit", Value::Null),
        ("name", text("Cross")),
        ("on", Value::Bool(true)),
        ("places", number(1)),
        ("pieces", number(1)),
        ("orbits", numbers(&[own])),
        ("groups", Value::Array(vec![group])),
        ("slots", count),
        ("unjudged", Value::Null),
    ]);
    assert_eq!(layers[0], row);
    assert_eq!((layers[1].get("on"), layers[2].get("on")), (Some(&Value::Bool(false)), Some(&Value::Bool(true))));
    assert_eq!((layers[2].get("layer"), layers[2].get("orbit")), (Some(&Value::Null), Some(&number(orbit_of(place)))));
    let one = f.locks(object([("layer", f.at(&cross))]));
    assert_eq!(one.get("holds"), Some(&holds(&[place], &[piece], &["set/ring"], &[own])));
    assert_eq!((one.get("slots"), one.get("layer")), (Some(&Value::Null), Some(&f.at(&cross))));

    f.preview(draft_args(&word(&[1])));
    let effect = f.layer.preview().unwrap().effect_json();
    let told = effect.get("touched").and_then(Value::as_array).unwrap();
    let names: Vec<_> = told.iter().map(|row| (row.get("name").unwrap().clone(), row.get("step").cloned())).collect();
    assert_eq!(names, [(text("Cross"), Some(number(1))), (text(&single), Some(number(1)))]);
    assert_eq!(f.layer.preview().unwrap().summary().get("verdict"), Some(&text("moves")));
    let far = f.layer.solve_locks(&object([("layer", text("lock/1"))]));
    assert_eq!(far.unwrap_err().code, code::ARGUMENT_FORM);
}

/// A mark says which layers were closed where it was made, beside the orbits that were locked by themselves. One that was
/// made while none was closed says nothing of them, as the marks of before the layers do.
#[test]
fn a_mark_keeps_the_names_of_the_closed_layers() {
    let mut f = Solve::new();
    f.lock_orbits(&[3]);
    f.keep("Open", holds(&[7], &[], &[], &[]), false);
    let then = |f: &Solve, name: &str| {
        let kept = f.layer.records()[&format!("{MARK_PREFIX}{name}")].value.as_ref().unwrap();
        kept.payload.get("then").unwrap().clone()
    };
    let save = |f: &mut Solve, name: &str| {
        let args = object([("name", text(name)), ("revision", f.layer.revision().to_json())]);
        f.done("session.checkpoint.save", args);
    };
    save(&mut f, "start");
    let start = then(&f, "start");
    assert_eq!((start.get("locked"), start.get("layers")), (Some(&numbers(&[3])), None));

    let shell = f.keep("Shell", holds(&[], &[9], &[], &[5]), true);
    save(&mut f, "closed");
    let (after, closed) = (then(&f, "closed"), object([("layer", f.at(&shell)), ("name", text("Shell"))]));
    assert_eq!(after.get("locked"), Some(&numbers(&[3])), "an orbit of a layer is not locked by itself");
    assert_eq!(after.get("layers"), Some(&Value::Array(vec![closed])));
}

/// A turn that the solver only points at asks what is held, whatever the solver locked. Without a closed lock that costs
/// nothing in either puzzle, and the answer with orbits alone is the one with a layer of the same orbits.
#[test]
fn nothing_is_worked_out_while_nothing_is_closed() {
    let mut f = Solve::new();
    f.turn(&[1, 7]);
    f.keep("Open", holds(&[7], &[], &[], &[3]), false);
    let held = |f: &Solve| {
        let before = probe::walks();
        let held = match f.layer.jumbled() {
            Some(jumbled) => f.layer.locks().held(&ctx(), jumbled.state()),
            None => f.layer.held_places(),
        };
        (held, probe::walks() - before)
    };
    assert_eq!(held(&f), (vec![], 0), "Jumble off");
    f.lock_orbits(&[3, 30]);
    let (alone, walks) = held(&f);
    assert!(walks > 0, "a closed lock is worked out");
    let of_them = (0..c600_kernel::PIECES as u32).filter(|&place| [3, 30].contains(&orbit_of(place.into())));
    assert!(alone.iter().copied().eq(of_them), "{} places", alone.len());
    f.lock_orbits(&[]);
    f.switch("lock/1", true);
    let layer = held(&f).0;
    assert!(layer.contains(&7) && layer.iter().all(|&place| place == 7 || alone.contains(&place)));
    f.switch("lock/1", false);
    f.jumble_on();
    assert_eq!(held(&f), (vec![], 0), "Jumble on");
}

/// In a release build: `cargo test --release -p c600-command --features test-hooks --test lock_rows -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn what_a_pointed_turn_asks_is_told_in_time() {
    let mut f = Solve::new();
    f.turn(&[1, 7]);
    let (ring, orbit) = (moved_places(2), orbit_of(moved_places(2)[0]));
    let changes: [(&str, &dyn Fn(&mut Solve)); 5] = [
        ("nothing is closed", &|_| {}),
        ("one orbit", &|f| f.lock_orbits(&[orbit])),
        ("every orbit", &|f| f.lock_orbits(&(0..35).collect::<Vec<_>>())),
        ("one place in a layer", &|f| {
            f.lock_orbits(&[]);
            f.keep("One", holds(&ring[..1], &[], &[], &[]), true);
        }),
        ("a thousand places and an orbit in a layer", &|f| {
            f.keep("Many", holds(&ring[..1_000.min(ring.len())], &[], &[], &[orbit]), true);
        }),
    ];
    for (what, change) in changes {
        change(&mut f);
        let mut took: Vec<Duration> = (0..9)
            .map(|_| {
                let begun = std::time::Instant::now();
                std::hint::black_box(f.layer.held_places());
                begun.elapsed()
            })
            .collect();
        took.sort_unstable();
        println!("{what}: {} places, {:?} (longest {:?})", f.layer.held_places().len(), took[4], took[8]);
    }
}

/// The window reads the layers in every picture, and an answer goes through all slots. So none is worked out again until
/// the puzzle, a lock, a layer or what a layer is made of changes; and after each of these changes the answer is that of a
/// program that starts there.
#[test]
fn the_layers_are_worked_out_once_until_something_changes() {
    type Changes = (&'static str, fn(&mut Solve));
    let changes: [Changes; 12] = [
        ("a turn", |f| {
            f.turn(&[1]);
        }),
        ("an undo", |f| f.step(Direction::Undo)),
        ("a redo", |f| f.step(Direction::Redo)),
        ("the policy", |f| f.policy("strict")),
        ("an orbit", |f| f.lock_orbits(&[3])),
        ("another orbit", |f| f.lock_orbits(&[4])),
        ("a set", |f| assert!(landed(&f.try_set("ring", "position", &moved_places(2)[..3], true)))),
        ("the switch", |f| f.switch("lock/1", true)),
        ("one layer more", |f| drop(f.keep("Far", holds(&moved_places(3)[..1], &[], &[], &[]), true))),
        ("one layer less", |f| f.remove("lock/2")),
        ("no orbit", |f| f.lock_orbits(&[])),
        ("Jumble on", Solve::jumble_on),
    ];
    let mut f = Solve::new();
    let place = moved_places(1)[0];
    f.set("ring", "position", &[place]);
    assert_eq!(f.keep("Cross", holds(&[], &[], &["set/ring"], &[]), false), "lock/1");
    let asks = |f: &Solve| {
        let layer = object([("layer", f.at("lock/1")), ("slots", Value::Bool(true))]);
        [object([]), layer]
    };
    let counted = |f: &Solve, asked: &Value| {
        let before = probe::walks();
        let answer = f.locks(asked.clone());
        (answer, probe::walks() - before)
    };
    // What the solver writes at the desk says nothing of the locks.
    asks(&f).iter().for_each(|asked| drop(f.locks(asked.clone())));
    f.done("operation.phase.edit", object([("phase", text("Core")), ("word", object([("recipe", word(&[3]))]))]));
    assert_eq!(counted(&f, &object([])).1, 0, "an edit of the draft");
    for (what, change) in changes {
        change(&mut f);
        let fresh = Solve::opened(f.layer.store().clone());
        for asked in asks(&f) {
            let (answer, first) = counted(&f, &asked);
            assert_eq!(answer, fresh.locks(asked.clone()), "{what}");
            let (again, second) = counted(&f, &asked);
            assert_eq!(again, answer, "{what}");
            assert!(first > 0, "{what}: the answer is worked out anew");
            assert_eq!(second, 0, "{what}: the answer stands");
        }
    }
}

/// What the map asks of an orbit: nothing, some or all of it is held.
#[test]
fn an_orbit_is_held_not_at_all_in_part_or_whole() {
    use c600_command::layer::locks::Share;
    let mut f = Solve::new();
    let place = moved_places(1)[0];
    let orbit = orbit_of(place) as usize;
    let other = (orbit + 1) % 35;
    let state = |f: &Solve| [orbit, other].map(|orbit| f.layer.of_orbit(orbit).unwrap());
    assert_eq!(state(&f), [Share::None, Share::None]);
    let record = f.keep("Cross", holds(&[place], &[], &[], &[other as u64]), true);
    assert_eq!(state(&f), [Share::Partial, Share::Whole]);
    // An orbit is free only when neither its own lock nor a layer holds it.
    f.lock_orbits(&[orbit as u64, other as u64]);
    f.remove(&record);
    assert_eq!(state(&f), [Share::Whole, Share::Whole]);
    f.lock_orbits(&[]);
    assert_eq!(state(&f), [Share::None, Share::None]);
    let all: Vec<u64> =
        (0..177_120).filter(|&place| kernel().position_orbits()[place as usize] == orbit as i32).collect();
    f.set("all", "position", &all);
    f.keep("All", holds(&[], &[], &["set/all"], &[]), true);
    assert_eq!(state(&f), [Share::Whole, Share::None]);
}

// ----- the lock of one place -----

const PROTECT: &str = "protection.position.protect";
const RELEASE: &str = "protection.position.release";

/// Never: the list of the marks names a return that the press makes as one that cannot be made, or the other way round. A
/// layer that holds whole orbits stands in the way of a return as an orbit that is locked by itself does: under Net when
/// the return changes the orbit, under Strict always.
#[test]
fn the_list_of_marks_says_of_a_return_what_the_press_does() {
    let changed = |letters: &[i64]| -> BTreeSet<u64> {
        let kernel = kernel();
        let recipe = kernel.word(letters).unwrap();
        let turned = kernel.derive(&kernel.solved(), &recipe, &ProtectedSet::none()).unwrap();
        let c600_kernel::Derivation::Derived(end) = turned else { panic!("nothing is locked") };
        let moved = end.state.labels().iter().enumerate().filter(|(slot, label)| *slot as i32 != **label);
        moved.map(|(slot, _)| orbit_of(kernel.slot_positions()[slot] as u64)).collect()
    };
    let all: BTreeSet<u64> = (0..c600_kernel::ORBITS as u64).collect();
    let words = (3..1_200).step_by(2).map(|b| [1, b, -1, -b]);
    let mut words = words.map(|word| (word, changed(&word))).filter(|(_, orbits)| !orbits.is_empty());
    let (word, moves) = words.find(|(_, orbits)| orbits.len() < all.len()).expect("a word that leaves an orbit alone");
    let (moved, still) = (*moves.first().unwrap(), *all.difference(&moves).next().unwrap());

    for (policy, orbit, by_layer) in [("net", still, true), ("net", moved, true), ("strict", still, true)]
        .into_iter()
        .chain([("net", still, false), ("net", moved, false), ("strict", still, false)])
    {
        let case = format!("{policy}, orbit {orbit}, a layer: {by_layer}");
        let mut f = Solve::new();
        mark(&mut f);
        f.turn(&word);
        f.policy(policy);
        if by_layer {
            f.keep("Ring", holds(&[], &[], &[], &[orbit]), true);
        } else {
            f.lock_orbits(&[orbit]);
        }
        let page = f.layer.checkpoints(None, 10).unwrap();
        let way = page.get("marks").and_then(Value::as_array).unwrap()[0].get("return").unwrap().clone();
        let free = policy == "net" && orbit == still;
        assert_eq!(way.get("unavailable").is_none(), free, "{case}: {way:?}");
        let pressed = restore(&mut f);
        assert_eq!(landed(&pressed), free, "{case}: {:?}", pressed.status);
        if !free {
            let said = way.get("unavailable").and_then(Value::as_str).unwrap();
            assert_eq!(said, refusal(&pressed).detail, "{case}");
        }
    }
}

fn at_place(place: u64, mode: &str) -> Value {
    object([("position", number(place)), ("mode", text(mode))])
}

/// A place joins the layer `Places`, which is made when it is missing, and leaves it at the solver's word after one
/// question. None of it is a step of a history, and a start of the program finds the same layer.
#[test]
fn a_place_joins_the_layer_places_and_leaves_it() {
    let mut f = Solve::new();
    let places = moved_places(1);
    f.set("ring", "position", &[7]);
    let steps = f.stands().3;
    f.done(PROTECT, at_place(places[3], "exact"));
    f.done(PROTECT, at_place(places[0], "exact"));
    let record = f.layer.records().keys().find(|name| name.starts_with("lock/")).unwrap().clone();
    let [layer] = &f.layers()[..] else { panic!("one layer") };
    assert_eq!((layer.get("name"), layer.get("on")), (Some(&text("Places")), Some(&Value::Bool(true))));
    let held = |f: &Solve| f.locks(object([("layer", f.at(&record))])).get("holds").unwrap().clone();
    assert_eq!(held(&f), holds(&[places[0], places[3]], &[], &[], &[]));
    let refused = f.try_turn(&[1]);
    assert_eq!(touched(&refused)[0].get("name"), Some(&text("Places")));

    let before = f.stands();
    let asks = f.press(RELEASE, at_place(places[0], "exact"));
    assert_eq!(refusal(&asks).code, code::CONFIRMATION_REQUIRED);
    assert!(refusal(&asks).detail.contains("Places"), "{:?}", asks.status);
    assert_eq!(f.stands(), before);
    let again = Solve::opened(f.layer.store().clone());
    assert_eq!((again.layers(), again.stands()), (f.layers(), f.stands()));

    let confirmed = |place, mode| with(&at_place(place, mode), "confirm", Some(Value::Bool(true)));
    f.done(RELEASE, confirmed(places[0], "position"));
    assert_eq!(held(&f), holds(&[places[3]], &[], &[], &[]));
    f.done(RELEASE, confirmed(places[3], "both"));
    f.done(PROTECT, at_place(places[3], "exact"));
    f.done(RELEASE, confirmed(places[3], "exact"));
    assert_eq!(held(&f), nothing(), "the layer stays, with nothing in it");
    assert_eq!(f.stands().3, steps, "no step of a history");
    f.turn(&[1]);
    let again = Solve::opened(f.layer.store().clone());
    assert_eq!((again.layers(), again.stands()), (f.layers(), f.stands()));
}

/// A layer holds a place with the piece on it as it is turned, so the weaker word is never taken for that. Nothing else
/// that cannot be is taken either, and no refusal changes anything.
#[test]
fn a_place_that_cannot_join_or_leave_is_refused() {
    let mut f = Solve::new();
    let refuses = |f: &mut Solve, row: &str, args: Value, code: &str, why: &str| {
        let before = f.stands();
        let receipt = f.press(row, args);
        let error = refusal(&receipt);
        assert!(error.code == code && error.detail.contains(why), "{error:?}");
        assert_eq!(f.stands(), before);
    };
    let named = code::NAMED_OBJECT_INVALID;
    let sentence = "A layer holds a place with the piece on it and with how that piece is turned";
    refuses(&mut f, PROTECT, at_place(812, "position"), named, sentence);
    refuses(&mut f, RELEASE, with(&at_place(812, "both"), "confirm", Some(Value::Bool(true))), named, "");
    f.done(PROTECT, at_place(812, "exact"));
    refuses(&mut f, PROTECT, at_place(812, "position"), named, sentence);
    refuses(&mut f, PROTECT, at_place(812, "exact"), named, "812");
    refuses(&mut f, RELEASE, with(&at_place(813, "exact"), "confirm", Some(Value::Bool(true))), named, "813");
    let form = code::ARGUMENT_FORM;
    refuses(&mut f, PROTECT, at_place(177_120, "exact"), form, "");
    refuses(&mut f, PROTECT, at_place(812, "both"), form, "");
    refuses(&mut f, PROTECT, object([("position", Value::Int(-1)), ("mode", text("exact"))]), form, "");
    refuses(&mut f, PROTECT, object([("position", number(3))]), form, "");
    refuses(&mut f, RELEASE, at_place(177_120, "both"), form, "");

    let mut f = Solve::new();
    let every: Vec<u64> = (0..4_096).collect();
    f.keep("Places", holds(&every, &[], &[], &[]), true);
    refuses(&mut f, PROTECT, at_place(5_000, "exact"), named, "4096");

    // With Jumble on a place that no piece stands whole on holds nothing that could be named.
    let mut f = Solve::new();
    f.jumble_on();
    assert!(landed(&f.try_twist(0, 12)));
    let state = f.layer.jumbled().unwrap().state().clone();
    let whole: Vec<u32> = (0..177_120).filter(|&piece| state.pose_of(piece as usize).kidx().is_some()).collect();
    let tables = c600_jumble::levels::tables(&ctx()).unwrap();
    let stood: BTreeSet<u32> = whole
        .into_iter()
        .map(|piece| tables.image(&ctx(), piece as usize, state.pose_of(piece as usize).kidx().unwrap()))
        .collect();
    let empty = (0..177_120).find(|&place| !stood.contains(&place) && orbit_of(place.into()) < 35).unwrap();
    refuses(&mut f, PROTECT, at_place(empty.into(), "exact"), named, "Places");
}

/// The press that locks a place is never done while the place stays free: where the solver's layer `Places` is open, it says
/// so and changes nothing, since only their switch closes a layer. One of that name that is closed takes the place.
#[test]
fn a_place_is_never_said_to_be_locked_by_an_open_layer() {
    let mut f = Solve::new();
    let place = moved_places(1)[0];
    f.keep("Cross", nothing(), true);
    let open = f.keep("Places", holds(&[], &[3], &[], &[]), false);
    let before = f.stands();
    let refused = f.press(PROTECT, at_place(place, "exact"));
    let error = refusal(&refused);
    assert_eq!(error.code, code::NAMED_OBJECT_INVALID);
    assert!(error.detail.contains("The layer Places is open"), "{error:?}");
    assert_eq!(f.stands(), before);

    let closed = f.keep("Places", nothing(), true);
    f.done(PROTECT, at_place(place, "exact"));
    let held = |f: &Solve, layer: &str| f.locks(object([("layer", f.at(layer))])).get("holds").unwrap().clone();
    assert_eq!(held(&f, &open), holds(&[], &[3], &[], &[]));
    assert_eq!(held(&f, &closed), holds(&[place], &[], &[], &[]));
    assert_eq!(touched(&f.try_turn(&[1])).len(), 1, "the place is held");

    // An open layer holds nothing, so nothing is asked when the place leaves it.
    f.switch(&closed, false);
    f.turn(&[1]);
    f.done(RELEASE, at_place(place, "both"));
    assert_eq!(held(&f, &closed), nothing());
}

// ----- the two blocks -----

const ADD_CURRENT: &str = "block.add_current";
const ADD_HOME: &str = "block.add_home";
const TAKE_OUT: &str = "block.remove";

/// The members of a block as its record keeps them: the place, the piece and the mode of each.
fn members(f: &Solve, block: &str) -> Vec<(u64, u64, String)> {
    let Some(value) = f.layer.record(block) else { return Vec::new() };
    let read = |member: &Value| {
        let number = |name| member.get(name).and_then(Value::as_i64).unwrap() as u64;
        (number("place"), number("piece"), member.get("mode").and_then(Value::as_str).unwrap().to_owned())
    };
    value.payload.get("members").and_then(Value::as_array).unwrap().iter().map(read).collect()
}

fn places_as(places: &[u64], mode: &str) -> Value {
    object([("positions", numbers(places)), ("mode", text(mode))])
}

impl Solve {
    fn now(&self, args: Value) -> Value {
        with(&args, "revision", Some(self.layer.revision().to_json()))
    }

    fn reopened(&self) -> Solve {
        Solve::opened(self.layer.store().clone())
    }
}

/// `block.add_home` binds the piece that belongs at each place, on a turned puzzle too, and `block.add_current` the one
/// that stands there now. A place has one member of a block, the one that was given last. Each press is one step of the
/// desk, and a start of the program finds the same blocks.
#[test]
fn a_block_binds_the_home_pieces_or_the_present_ones() {
    let mut f = Solve::new();
    f.turn(&[1, 1, 1]);
    let places = moved_places(1);
    let (a, b, c) = (places[0], places[1], places[2]);
    f.done(ADD_HOME, places_as(&[c, a, c], "exact"));
    let member = |place: u64, piece: u64, mode: &str| (place, piece, mode.to_owned());
    assert_eq!(members(&f, "block/home"), [member(a, a, "exact"), member(c, c, "exact")]);
    f.done(ADD_HOME, places_as(&[b, c], "position"));
    let home = [member(a, a, "exact"), member(b, b, "position"), member(c, c, "position")];
    assert_eq!(members(&f, "block/home"), home);
    let args = f.now(places_as(&[b, a], "exact"));
    f.done(ADD_CURRENT, args);
    let current = [member(a, f.on(a), "exact"), member(b, f.on(b), "exact")];
    assert!(current.iter().all(|(place, piece, _)| place != piece));
    assert_eq!(members(&f, "block/current"), current);

    assert!(landed(&f.desk(Direction::Undo)));
    assert_eq!(members(&f, "block/current"), []);
    assert_eq!(members(&f, "block/home"), home);
    assert!(landed(&f.desk(Direction::Undo)));
    assert_eq!(members(&f, "block/home"), [member(a, a, "exact"), member(c, c, "exact")]);
    assert!(landed(&f.desk(Direction::Redo)));
    assert!(landed(&f.desk(Direction::Redo)));
    assert_eq!((members(&f, "block/current"), members(&f, "block/home")), (current.to_vec(), home.to_vec()));
    let again = f.reopened();
    assert_eq!((again.stands(), members(&again, "block/current")), (f.stands(), current.to_vec()));

    // The two blocks have places in common, so the solver says of which one the place goes.
    let of = |block: Option<&str>, place: u64| {
        let requirement = [("position", number(place))].into_iter().chain(block.map(|block| ("block", text(block))));
        object([("requirement", object(requirement))])
    };
    let before = f.stands();
    let both = f.press(TAKE_OUT, of(None, b));
    assert!(refusal(&both).code == code::NAMED_OBJECT_INVALID, "{:?}", both.status);
    let none = f.press(TAKE_OUT, of(Some("current"), c));
    assert!(refusal(&none).detail.contains(&c.to_string()), "{:?}", none.status);
    assert_eq!(f.stands(), before);
    f.done(TAKE_OUT, of(Some("home"), b));
    f.done(TAKE_OUT, of(None, c));
    f.done(TAKE_OUT, of(None, b));
    assert_eq!((members(&f, "block/home"), members(&f, "block/current")), (home[..1].to_vec(), current[..1].to_vec()));
    let again = f.reopened();
    assert_eq!((again.stands(), members(&again, "block/home")), (f.stands(), home[..1].to_vec()));
}

/// A block of another form, of a state that is gone, or of a place without a whole piece is refused and changes nothing.
#[test]
fn a_block_that_cannot_be_is_refused() {
    let mut f = Solve::new();
    let refuses = |f: &mut Solve, row: &str, args: Value, code: &str| {
        let before = f.stands();
        let receipt = f.press(row, args);
        assert_eq!(refusal(&receipt).code, code, "{:?}", receipt.status);
        assert_eq!(f.stands(), before);
    };
    let form = code::ARGUMENT_FORM;
    refuses(&mut f, ADD_HOME, places_as(&[], "exact"), form);
    refuses(&mut f, ADD_HOME, places_as(&[177_120], "exact"), form);
    refuses(&mut f, ADD_HOME, places_as(&[3], "both"), form);
    refuses(&mut f, ADD_HOME, object([("positions", number(3)), ("mode", text("exact"))]), form);
    refuses(&mut f, ADD_HOME, places_as(&(0..4_097).collect::<Vec<_>>(), "exact"), code::NAMED_OBJECT_INVALID);
    refuses(&mut f, ADD_CURRENT, places_as(&[3], "exact"), form);
    let old = f.now(places_as(&[3], "exact"));
    f.turn(&[1]);
    refuses(&mut f, ADD_CURRENT, old, code::REVISION_CHANGED);
    for requirement in [object([]), number(3), object([("position", number(3)), ("block", text("ring"))])] {
        refuses(&mut f, TAKE_OUT, object([("requirement", requirement)]), form);
    }
    let gone = object([("requirement", object([("position", number(3))]))]);
    refuses(&mut f, TAKE_OUT, gone, code::NAMED_OBJECT_INVALID);

    f.jumble_on();
    assert!(landed(&f.try_twist(0, 12)));
    let mut on = BTreeSet::new();
    let (tables, state) = (c600_jumble::levels::tables(&ctx()).unwrap(), f.layer.jumbled().unwrap().state().clone());
    for piece in 0..177_120 {
        on.extend(state.pose_of(piece).kidx().map(|pose| u64::from(tables.image(&ctx(), piece, pose))));
    }
    let empty = (0..177_120).find(|place| !on.contains(place) && orbit_of(*place) < 35).unwrap();
    let args = f.now(places_as(&[empty], "exact"));
    refuses(&mut f, ADD_CURRENT, args, code::NAMED_OBJECT_INVALID);
    f.done(ADD_HOME, places_as(&[empty], "exact"));
}

/// A block in a closed layer is held by its places and by its pieces, and nobody changes it: not a row of its own and not a
/// step back. When the layer is open, all of it goes through.
#[test]
fn a_block_in_a_closed_layer_is_held_and_stays_as_it_is() {
    let mut f = Solve::new();
    f.turn(&[1, 1, 1]);
    let place = moved_places(1)[0];
    let args = f.now(places_as(&[place], "exact"));
    f.done(ADD_CURRENT, args);
    let record = f.keep("Cross", holds(&[], &[], &["block/current"], &[]), true);
    let group = f.layers()[0].get("groups").and_then(Value::as_array).unwrap()[0].clone();
    assert_eq!((group.get("name"), group.get("kind")), (Some(&text("current")), Some(&text("block"))));
    let refused = f.try_turn(&[-1]);
    assert_eq!(touched(&refused)[0].get("pieces"), Some(&numbers(&[f.on(place)])));
    let before = f.stands();
    let more = f.now(places_as(&[5], "exact"));
    let gone = object([("requirement", object([("position", number(place))]))]);
    for (row, args) in [(ADD_CURRENT, more.clone()), (TAKE_OUT, gone.clone())] {
        let receipt = f.press(row, args);
        assert!(refusal(&receipt).detail.contains("Cross"), "{:?}", receipt.status);
    }
    assert!(refusal(&f.desk(Direction::Undo)).detail.contains("Cross"));
    assert_eq!(f.stands(), before);
    f.done(ADD_HOME, places_as(&[5], "exact"));
    f.switch(&record, false);
    let more = f.now(places_as(&[5], "exact"));
    f.done(ADD_CURRENT, more);
    f.done(TAKE_OUT, gone);
}

/// No script has a hand in the lock of a place or in a block.
#[test]
fn no_script_locks_a_place_or_changes_a_block() {
    let mut f = Solve::new();
    f.done(PROTECT, at_place(812, "exact"));
    f.done(ADD_HOME, places_as(&[812], "exact"));
    let before = f.stands();
    let args = [
        (PROTECT, at_place(813, "exact")),
        (RELEASE, with(&at_place(812, "exact"), "confirm", Some(Value::Bool(true)))),
        (ADD_HOME, places_as(&[813], "exact")),
        (ADD_CURRENT, f.now(places_as(&[813], "exact"))),
        (TAKE_OUT, object([("requirement", object([("position", number(812))]))])),
    ];
    for (row, args) in args {
        let mut invocation = f.shell.prepare(&f.layer, row, args).unwrap();
        invocation.token = None;
        let receipt = f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
        assert!(!landed(&receipt), "{row}: {:?}", receipt.status);
    }
    assert_eq!(f.stands(), before);
}

/// The blocks that the turns of the present solve joined, each with its action.
fn joined(f: &Solve) -> Vec<(&'static str, u64)> {
    let moments = f.layer.completion().moments;
    moments.iter().filter_map(|moment| Some((moment.kind.block()?, moment.entry))).collect()
}

/// The places whose piece `letter` moves or turns.
fn places_of(letter: i32) -> BTreeSet<u64> {
    let k = kernel();
    let (from, to) = k.letter_pairs(letter).unwrap();
    let other = from.iter().zip(to).filter(|(from, to)| from != to);
    other.map(|(from, _)| k.slot_positions()[*from as usize] as u64).collect()
}

/// The first letter that has nothing to do with any of `places`.
fn letter_beside(places: &BTreeSet<u64>) -> i64 {
    (3..1_200).step_by(2).find(|&letter| places_of(letter).is_disjoint(places)).expect("the caps are small").into()
}

/// A block is joined by the turn after which every member stands right and before which one did not, and that is said once:
/// not again after the block was taken apart, by no step back or forward, and not for a block that stood right already. A
/// block with another member is another block. A start of the program finds the same.
#[test]
fn a_block_that_a_turn_joins_is_said_once() {
    let far = letter_beside(&places_of(3));
    let places = moved_places(3);
    let still = (0..177_120).find(|at| ![3, far as i32].iter().any(|&of| places_of(of).contains(at))).unwrap();
    let mut f = Solve::mixed(&[far, 3]);
    f.done(ADD_HOME, places_as(&[places[0], still, places[1]], "exact"));
    assert_eq!(joined(&f), []);
    let first = f.turn(&[-3]);
    assert_eq!(joined(&f), [("home", first)]);
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    f.turn(&[3]);
    f.turn(&[-3]);
    assert_eq!(joined(&f), [("home", first)], "said once");
    // One that stands right when its place is added was joined by no turn.
    f.done(ADD_HOME, places_as(&[places[2]], "exact"));
    f.turn(&[far]);
    assert_eq!(joined(&f), [("home", first)]);
    f.turn(&[3]);
    let second = f.turn(&[-3]);
    assert_eq!(joined(&f), [("home", first), ("home", second)]);
    let again = f.reopened();
    assert_eq!(again.layer.completion().moments, f.layer.completion().moments);
    // An empty block is no block that stands.
    for place in [places[0], places[1], places[2], still] {
        f.done(TAKE_OUT, object([("requirement", object([("position", number(place))]))]));
    }
    f.turn(&[-far]);
    assert_eq!(joined(&f).len(), 2);
    // A solve that began finished has blocks too, and a practice copy tells of none.
    for practice in [false, true] {
        let mut f = Solve::new();
        if practice {
            let args = [("session", text("solve")), ("fixture", text("start")), ("confirm", Value::Bool(true))];
            f.done("session.practice", object(args));
        }
        f.turn(&[3]);
        f.done(ADD_HOME, places_as(&places[..2], "exact"));
        let turned = f.turn(&[-3]);
        assert_eq!(joined(&f), if practice { vec![] } else { vec![("home", turned)] });
    }
}

/// `mode` says when a member stands right: `position` when its piece is there, `exact` when it is also turned as it
/// belongs: a home piece as at home, and a present one as it was turned when it was added.
#[test]
fn a_member_stands_right_by_its_mode() {
    let moved = moved_places(3);
    let twisted = *places_of(3).iter().find(|&at| !moved.contains(at) && orbit_of(*at) < 35).unwrap();
    let start = [letter_beside(&places_of(3)), 3];
    for (mode, joins) in [("position", false), ("exact", true)] {
        let mut f = Solve::mixed(&start);
        assert_eq!(f.on(twisted), twisted);
        f.done(ADD_HOME, places_as(&[twisted], mode));
        let turned = f.turn(&[-3]);
        assert_eq!(joined(&f), if joins { vec![("home", turned)] } else { vec![] }, "{mode}");
        assert_eq!(f.reopened().layer.completion().moments, f.layer.completion().moments);

        let mut f = Solve::mixed(&start);
        let args = f.now(places_as(&[twisted], mode));
        f.done(ADD_CURRENT, args);
        f.turn(&[-3]);
        assert_eq!(joined(&f), []);
        let turned = f.turn(&[3]);
        assert_eq!(joined(&f), if joins { vec![("current", turned)] } else { vec![] }, "{mode}");
        assert_eq!(f.reopened().layer.completion().moments, f.layer.completion().moments);
    }
    // With Jumble on a member stands right by its pose. Menu item 1 is a half turn, so twice leaves everything.
    let mut f = Solve::new();
    f.jumble_on();
    let moved = moved_places(1)[0];
    let args = f.now(places_as(&[moved, twisted], "exact"));
    f.done(ADD_CURRENT, args);
    for (index, joins) in [(1, false), (1, true), (12, true)] {
        let receipt = f.try_twist(0, index);
        assert!(landed(&receipt), "{:?}", receipt.status);
        assert_eq!(joined(&f).len(), usize::from(joins), "item {index}");
    }
    assert_eq!(f.reopened().layer.completion().moments, f.layer.completion().moments);
    // One that was listed before the crossing is the same member after it.
    for mode in ["position", "exact"] {
        let mut f = Solve::new();
        f.turn(&[3]);
        let args = f.now(places_as(&[moved_places(3)[0], twisted], mode));
        f.done(ADD_CURRENT, args);
        f.jumble_on();
        for joins in [false, true] {
            let receipt = f.try_twist(1, 1);
            assert!(landed(&receipt), "{:?}", receipt.status);
            assert_eq!(joined(&f).len(), usize::from(joins), "{mode}");
        }
    }
}

// ----- a set that the solver saves -----

/// `set.save` that no program serves is made at once by the solver's press: the same record and the same digest as a
/// program's, one step of the desk, a taken name only with `replace`, and nothing that a closed layer holds.
#[test]
fn the_solver_saves_a_set_by_a_press() {
    let (mut own, mut served) = (Solve::alone(Solve::from(kernel().solved())), Solve::new());
    let args = |members: Value, kind: &str, more: &[(&str, Value)]| {
        let fields = [("kind", text(kind)), ("members", members), ("name", text("ring"))];
        object(fields.into_iter().chain(more.iter().cloned()))
    };
    let named = |kind: &str, ids: &[u64]| {
        Value::Array(ids.iter().map(|&id| object([("kind", text(kind)), ("id", number(id))])).collect())
    };
    let receipt = own.press("set.save", args(named("position", &[2712, 40, 2712]), "position", &[]));
    served.set("ring", "position", &[2712, 40]);
    let made = served.layer.store().log.last().unwrap().result.clone();
    match &receipt.status {
        Status::Completed(done) => assert_eq!(done.result.as_ref().map(|result| result.digest.clone()), made),
        other => panic!("{other:?}"),
    }
    let payload = |f: &Solve| f.layer.record("set/ring").unwrap().payload.clone();
    assert_eq!(payload(&own), payload(&served));

    let before = own.stands();
    let taken = own.press("set.save", args(numbers(&[1]), "position", &[("replace", Value::Bool(false))]));
    assert_eq!(refusal(&taken).code, code::SAVED_SET_EXISTS);
    let forms = [
        args(named("piece", &[1]), "position", &[("replace", Value::Bool(true))]),
        args(named("position", &[1]), "identity", &[("replace", Value::Bool(true))]),
        args(named("cell", &[1]), "position", &[("replace", Value::Bool(true))]),
        args(named("position", &[177_120]), "position", &[("replace", Value::Bool(true))]),
        args(numbers(&[177_120]), "position", &[("replace", Value::Bool(true))]),
        with(&args(numbers(&[1]), "position", &[]), "name", Some(text(" ring"))),
    ];
    for args in forms {
        let receipt = own.press("set.save", args);
        assert!(matches!(receipt.status, Status::Refused(_)), "{:?}", receipt.status);
    }
    assert_eq!(own.stands(), before);

    let record = own.keep("Cross", holds(&[], &[], &["set/ring"], &[]), true);
    let before = own.stands();
    let replaced = || args(named("piece", &[7]), "identity", &[("replace", Value::Bool(true))]);
    assert!(refusal(&own.press("set.save", replaced())).detail.contains("Cross"));
    assert_eq!(own.stands(), before);
    own.switch(&record, false);
    own.done("set.save", replaced());
    assert_eq!(payload(&own).get("kind"), Some(&text("identity")));
    let again = Solve::alone(Solve::reopen(own.layer.store().clone()));
    assert_eq!((again.stands(), payload(&again)), (own.stands(), payload(&own)));
    assert!(landed(&own.desk(Direction::Undo)));
    assert_eq!(payload(&own), payload(&served));
    assert!(landed(&own.desk(Direction::Undo)));
    assert!(own.layer.record("set/ring").is_none());
}

/// A program that saves a set still needs the row that serves it, and one that serves it takes numbers alone.
#[test]
fn a_script_saves_no_set_by_the_solver_s_press() {
    let mut own = Solve::alone(Solve::from(kernel().solved()));
    let args = object([("kind", text("position")), ("members", numbers(&[1])), ("name", text("ring"))]);
    let mut invocation = own.shell.prepare(&own.layer, "set.save", args.clone()).unwrap();
    invocation.token = None;
    let before = own.stands();
    let receipt = own.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
    assert!(!landed(&receipt), "{:?}", receipt.status);
    assert_eq!(own.stands(), before);
    let mut served = Solve::new();
    let named = Value::Array(vec![object([("kind", text("position")), ("id", number(1))])]);
    let receipt = served.press("set.save", with(&args, "members", Some(named)));
    assert_eq!(refusal(&receipt).code, code::ARGUMENT_FORM);
}

// ----- a block that is carried along by a word (W12.25) -----

const CARRY: &str = "block.reference.set";

/// Places about the letter `letter`: two that it moves and one that it does not touch.
fn two_and_one(letter: i32) -> Vec<u64> {
    let (moved, all) = (moved_places(letter), places_of(letter));
    let still = (0..177_120).find(|at| !all.contains(at) && orbit_of(*at) < 35).unwrap();
    vec![moved[0], moved[1], still]
}

impl Solve {
    fn carry(&self, block: &str, letters: &[i64]) -> Value {
        object([("block", self.at(block)), ("reference", object([("recipe", word(letters))]))])
    }

    /// The first page of a block.
    fn block(&self, name: &str) -> Value {
        self.block_page(name, 500, Value::Null, Value::Null)
    }

    fn block_page(&self, name: &str, limit: u64, after: Value, at: Value) -> Value {
        let asked = [("block", text(name)), ("limit", number(limit)), ("after", after), ("at", at)];
        self.layer.solve_block(&object(asked)).unwrap()
    }

    fn right(&self, name: &str) -> bool {
        self.block(name).get("right") == Some(&Value::Bool(true))
    }
}

/// A block that is carried by a word stands right after the turns of the word exactly where it stood right before them: that
/// is what the word means for it. No sticker moves by the press, no moment is told by it, and the turn that joins it is.
#[test]
fn a_carried_block_stands_right_after_the_turns_of_its_word() {
    let places = two_and_one(3);
    let letters = [3, 8, -5];
    for (add, block) in [(ADD_HOME, "home"), (ADD_CURRENT, "current")] {
        for mode in ["exact", "position"] {
            let mut f = Solve::new();
            if block == "current" {
                f.turn(&[3, 3]);
            }
            let args = places_as(&places, mode);
            f.done(add, if block == "current" { f.now(args) } else { args });
            assert!(f.right(block), "{block} {mode}");
            let record = format!("block/{block}");
            let (digest, before) = (f.layer.revision().digest.clone(), members(&f, &record));
            let args = f.carry(&record, &letters);
            f.done(CARRY, args);
            assert_eq!(f.layer.revision().digest, digest, "a press on a block turned the puzzle");
            let after = members(&f, &record);
            let pieces = |of: &[(u64, u64, String)]| {
                of.iter().map(|(_, piece, mode)| (*piece, mode.clone())).collect::<BTreeSet<_>>()
            };
            assert_eq!(pieces(&after), pieces(&before), "the same pieces in the same modes");
            assert_ne!(after, before);
            assert!(!f.right(block) && joined(&f).is_empty(), "{block} {mode} before the turns");
            let turned = f.turn(&letters);
            assert!(f.right(block), "{block} {mode}: {:?}", members(&f, &record));
            assert_eq!(joined(&f), [(block, turned)]);
            // One that asks for the turn of its pieces is not right where they only stand there.
            assert_eq!(f.reopened().block(block), f.block(block));
            f.step(Direction::Undo);
            assert!(!f.right(block));
        }
    }
}

/// A word that is undone by another brings a block back to where it was, and the home block to its homes.
#[test]
fn a_block_goes_there_and_back() {
    let mut f = Solve::new();
    f.done(ADD_HOME, places_as(&two_and_one(3), "exact"));
    let at_home = f.layer.record("block/home").unwrap().clone();
    let there = f.carry("block/home", &[3, 8]);
    f.done(CARRY, there);
    let there = f.layer.record("block/home").unwrap().clone();
    assert_ne!(there, at_home);
    let last = |f: &Solve| f.block("home").get("reference").cloned().unwrap();
    assert_eq!(last(&f).get("letters"), Some(&Value::Array(vec![Value::Int(3), Value::Int(8)])));
    let back = f.carry("block/home", &[-8, -3]);
    f.done(CARRY, back);
    assert_eq!(f.layer.record("block/home").unwrap().payload, at_home.payload);
    // The word is the last one alone, and one step back brings the block and its word of before.
    assert_eq!(last(&f).get("letters"), Some(&Value::Array(vec![Value::Int(-8), Value::Int(-3)])));
    assert!(landed(&f.desk(Direction::Undo)));
    assert_eq!((f.layer.record("block/home").unwrap(), last(&f).get("turns")), (&there, Some(&number(2))));
    assert!(landed(&f.desk(Direction::Undo)));
    assert_eq!((f.layer.record("block/home").unwrap(), last(&f)), (&at_home, Value::Null));
    assert!(landed(&f.desk(Direction::Redo)));
    assert_eq!(f.reopened().block("home"), f.block("home"));
    // Another member makes another block, and the word is none of it.
    f.done(ADD_HOME, places_as(&[5], "exact"));
    assert_eq!(last(&f), Value::Null);
}

/// A home that is listed after the block was carried takes no member away and lists no piece twice: that is refused in words.
#[test]
fn a_home_listed_after_a_carry_loses_no_member() {
    let mut f = Solve::new();
    f.done(ADD_HOME, places_as(&[moved_places(3)[0]], "exact"));
    let args = f.carry("block/home", &[3]);
    f.done(CARRY, args);
    let listed = members(&f, "block/home");
    let [(place, piece, _)] = listed[..] else { panic!("one member") };
    assert_ne!(place, piece);
    let before = f.stands();
    for places in [vec![place], vec![piece], vec![5, piece]] {
        let receipt = f.press(ADD_HOME, places_as(&places, "exact"));
        assert!(refusal(&receipt).detail.contains("where a word carried it"), "{:?}", receipt.status);
        assert_eq!((f.stands(), members(&f, "block/home")), (before.clone(), listed.clone()));
    }
    // Another home goes in beside it, and once the carried one is out its home does too.
    f.done(ADD_HOME, places_as(&[5], "exact"));
    let out = object([("position", number(place)), ("block", text("home"))]);
    f.done(TAKE_OUT, object([("requirement", out)]));
    f.done(ADD_HOME, places_as(&[piece], "exact"));
    assert_eq!(members(&f, "block/home").len(), 2);
    f.reopened();
}

/// The same where the word turns a piece in its place: its home listed again would forget that turn.
#[test]
fn a_home_listed_after_a_turn_in_its_place_keeps_that_turn() {
    let (k, on) = (kernel(), kernel().slot_positions().to_vec());
    let in_place = |letter: i64| {
        let (from, to) = k.letter_pairs(letter as i32)?;
        let turned = from.iter().zip(to).find(|(from, to)| from != to && on[**from as usize] == on[**to as usize])?;
        Some((letter, on[*turned.0 as usize] as u64))
    };
    let (letter, place) = (1..=120).find_map(in_place).unwrap();
    let mut f = Solve::new();
    f.done(ADD_HOME, places_as(&[place], "exact"));
    let args = f.carry("block/home", &[letter]);
    f.done(CARRY, args);
    f.turn(&[letter]);
    let before = (f.stands(), f.layer.record("block/home").unwrap().payload.canonical());
    assert!(f.right("home"));
    for mode in ["exact", "position"] {
        let receipt = f.press(ADD_HOME, places_as(&[place], mode));
        assert!(refusal(&receipt).detail.contains("as a word turned it"), "{:?}", receipt.status);
        assert_eq!((f.stands(), f.layer.record("block/home").unwrap().payload.canonical()), before);
    }
    assert!(f.reopened().right("home"));
}

/// Never: a journal opens in which a home was listed over a member that a word had carried, which no press does.
#[test]
fn a_home_over_a_carried_member_stops_the_opening() {
    let mut f = Solve::new();
    let first = moved_places(3)[0];
    f.done(ADD_HOME, places_as(&[first], "exact"));
    let args = f.carry("block/home", &[3]);
    f.done(CARRY, args);
    f.done(ADD_HOME, places_as(&[5], "exact"));
    let opens = |home: u64| {
        let mut store = f.layer.store().clone();
        let last = store.log.last_mut().unwrap();
        let value = last.records[0].value.as_mut().unwrap();
        let Value::Object(mut block) = value.payload.clone() else { panic!("a block") };
        let Some(Value::Array(members)) = block.get_mut("members") else { panic!("members") };
        for member in members.iter_mut() {
            let Value::Object(fields) = member else { panic!("a member") };
            if fields["place"] == number(5) {
                fields.insert("place".into(), number(home));
                fields.insert("piece".into(), number(home));
            }
        }
        members.sort_by_key(|member| member.get("place").and_then(Value::as_i64));
        let payload = Value::Object(block);
        last.result = Some(c600_digest::sha256_hex(payload.canonical().as_bytes()));
        *value = RecordValue { payload, provenance: value.provenance.clone() };
        let menu = (ctx(), read_menu());
        let layer = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, menu.0, menu.1).unwrap();
        layer.recovery().is_none()
    };
    let orbit = kernel().position_orbits().to_vec();
    let other = (6..orbit.len() as u64).find(|&at| at != first && orbit[at as usize] == orbit[5]).unwrap();
    assert!(opens(5), "as it was pressed");
    assert!(opens(other), "another home that a press could list");
    assert!(!opens(first), "the piece that was carried is listed twice");
}

/// A press that carries nothing, a block that was shown earlier, a closed layer, a run, a word that is none and a puzzle with
/// Jumble on: each is refused and changes nothing.
#[test]
fn a_block_that_cannot_be_carried_is_refused() {
    let mut f = Solve::new();
    let refuses = |f: &mut Solve, args: Value, code: &str, words: &str| {
        let before = (f.stands(), f.layer.records().clone());
        let shown = f.layer.availability_for(CARRY, &args).expect_err("the window offers it");
        let receipt = f.press(CARRY, args);
        let error = refusal(&receipt);
        assert_eq!((error.code, shown.code), (code, code), "{error:?}");
        assert!(error.detail.contains(words), "{error:?}");
        assert_eq!((f.stands(), f.layer.records().clone()), before);
    };
    let (form, named, gone) = (code::ARGUMENT_FORM, code::NAMED_OBJECT_INVALID, code::REVISION_GONE);
    let by = |block: Value, reference: Value| object([("block", block), ("reference", reference)]);
    let at = |record: &str, version: u64| object([("record", text(record)), ("version", number(version))]);
    let turns = || object([("recipe", word(&[3]))]);
    assert_eq!(f.layer.availability(CARRY).unwrap_err().detail, "No block has a member yet.");
    refuses(&mut f, by(at("block/home", 1), turns()), named, "The block home has no member yet.");
    let places = two_and_one(3);
    f.done(ADD_HOME, places_as(&places, "exact"));
    for block in [text("home"), at("block/ring", 1), at("lock/1", 1), object([("record", text("block/home"))])] {
        refuses(&mut f, by(block, turns()), form, "");
    }
    refuses(&mut f, by(at("block/home", 9), turns()), gone, "The block home has changed since.");
    refuses(&mut f, by(at("block/current", 1), turns()), named, "The block current has no member yet.");
    for reference in [object([]), number(3), object([("text", text("")), ("recipe", word(&[3]))])] {
        refuses(&mut f, by(at("block/home", 1), reference), form, "");
    }
    for reference in [
        object([("recipe", word(&[1_201]))]),
        object([("record", text("solving/draft/core"))]),
        object([("record", text("nothing"))]),
    ] {
        let before = f.stands();
        assert!(matches!(f.press(CARRY, by(at("block/home", 1), reference)).status, Status::Refused(_)));
        assert_eq!(f.stands(), before);
    }
    let all: BTreeSet<u64> = places.iter().copied().collect();
    let beside = object([("recipe", word(&[letter_beside(&all)]))]);
    refuses(&mut f, by(at("block/home", 1), beside), named, "leaves every member of the block home where it is");

    // The press on what was shown carries it once.
    f.done(CARRY, by(at("block/home", 1), turns()));
    refuses(&mut f, by(at("block/home", 1), turns()), gone, "The block home has changed since.");

    let record = f.keep("Cross", holds(&[], &[], &["block/home"], &[]), true);
    refuses(&mut f, by(at("block/home", 2), turns()), named, "Cross");
    f.switch(&record, false);
    let args = by(at("block/home", 2), turns());
    let mut invocation = f.shell.prepare(&f.layer, CARRY, args.clone()).unwrap();
    invocation.token = None;
    let before = f.stands();
    assert!(!landed(&f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation)));
    assert_eq!(f.stands(), before);
    let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
    assert_eq!(Table::h08().serve_row(CARRY, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT);

    f.jumble_on();
    refuses(&mut f, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "");
    let page = f.block("home");
    let first = page.get("members").and_then(Value::as_array).unwrap()[0].clone();
    assert_eq!(first.get("at"), Some(&Value::Null), "where a piece stands is not known");
}

/// A journal with a carried block that its word does not make is refused.
#[test]
fn a_journal_with_a_foreign_carried_block_is_refused() {
    let mut f = Solve::new();
    let places = two_and_one(3);
    f.done(ADD_HOME, places_as(&places, "exact"));
    let args = f.carry("block/home", &[3]);
    f.done(CARRY, args);
    f.reopened();
    let at = f.layer.store().log.len() - 1;
    let value = |tx: &mut c600_command::Transaction, name: &str, to: &dyn Fn(&mut RecordValue)| {
        let write = tx.records.iter_mut().find(|write| write.name.starts_with(name)).unwrap();
        to(write.value.as_mut().unwrap());
    };
    type Change<'a> = Box<dyn Fn(&mut c600_command::Transaction) + 'a>;
    let other = object([("letters", Value::Array(vec![Value::Int(8)]))]);
    let cases: Vec<(&str, Change)> = vec![
        (
            "another word",
            Box::new(|tx| {
                value(tx, "block-reference/", &|v| v.payload = with(&v.payload, "word", Some(other.clone())))
            }),
        ),
        (
            "another block",
            Box::new(|tx| value(tx, "block/", &|v| v.payload = object([("members", Value::Array(vec![]))]))),
        ),
        ("no word", Box::new(|tx| tx.records.retain(|write| write.name.starts_with("block/")))),
        ("no block", Box::new(|tx| tx.records.retain(|write| write.name.starts_with("block-reference/")))),
        ("another maker", Box::new(|tx| value(tx, "block-reference/", &|v| v.provenance = "a run".into()))),
        ("a run carried it", Box::new(|tx| tx.caller = Caller::Runtime { run: "job-1".into() })),
        ("another row", Box::new(|tx| tx.row = ADD_HOME.into())),
        ("another result", Box::new(|tx| tx.result = Some("9".into()))),
    ];
    for (what, change) in cases {
        let mut store = f.layer.store().clone();
        change(&mut store.log[at]);
        let opened = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), read_menu()).unwrap();
        let why = opened.recovery().unwrap_or_else(|| panic!("{what} is believed"));
        assert_eq!(why.code, code::UNADMITTED_JOURNAL_ACTION, "{what}: {why:?}");
    }
}

/// The pages of a block have every member once, in the order of their places whatever still has to be done with them, and
/// say where each piece stands. A page goes on from any place, which is how the next member after the Target is found.
#[test]
fn the_pages_of_a_block_are_in_its_own_order() {
    let mut f = Solve::new();
    assert_eq!(
        f.block("home").canonical(),
        r#"{"block":null,"count":0,"members":[],"next":null,"reference":null,"right":false}"#
    );
    f.turn(&[3]);
    let moved = moved_places(3);
    let listed = [moved[4], 3, moved[0], moved[2], 177_000];
    f.done(ADD_HOME, places_as(&listed, "position"));
    let mut expected = listed.to_vec();
    expected.sort_unstable();
    let places = |page: &Value| -> Vec<u64> {
        let of = page.get("members").and_then(Value::as_array).unwrap();
        of.iter().map(|member| member.get("place").and_then(Value::as_i64).unwrap() as u64).collect()
    };
    let whole = f.block("home");
    assert_eq!(
        (places(&whole), whole.get("count"), whole.get("next")),
        (expected.clone(), Some(&number(5)), Some(&Value::Null))
    );
    for member in whole.get("members").and_then(Value::as_array).unwrap() {
        let of = |name: &str| member.get(name).and_then(Value::as_i64).unwrap() as u64;
        assert_eq!(f.on(of("at")), of("piece"));
        assert_eq!(member.get("right"), Some(&Value::Bool(of("at") == of("place"))));
    }
    let at = f.layer.revision().to_json();
    let first = f.block_page("home", 2, Value::Null, Value::Null);
    assert_eq!((places(&first), first.get("next")), (expected[..2].to_vec(), Some(&number(expected[1]))));
    let rest = f.block_page("home", 2, number(expected[1]), f.layer.reading());
    assert_eq!((places(&rest), rest.get("next")), (expected[2..4].to_vec(), Some(&number(expected[3]))));
    // A place that is no member has its next one too, and after the last there is none.
    assert_eq!(places(&f.block_page("home", 1, number(expected[0] + 1), f.layer.reading())), expected[1..2]);
    assert_eq!(places(&f.block_page("home", 1, number(177_119), f.layer.reading())), []);
    let old = f.layer.reading();
    f.turn(&[-3]);
    for asked in [
        object([("block", text("home")), ("limit", number(2)), ("after", number(3)), ("at", old)]),
        object([("block", text("ring")), ("limit", number(2)), ("after", Value::Null), ("at", Value::Null)]),
        object([("block", text("home")), ("limit", number(0)), ("after", Value::Null), ("at", Value::Null)]),
        object([("block", text("home")), ("limit", number(501)), ("after", Value::Null), ("at", Value::Null)]),
        object([("block", text("home")), ("limit", number(2)), ("after", number(3)), ("at", Value::Null)]),
        object([("block", text("home")), ("limit", number(2)), ("after", at)]),
    ] {
        assert!(f.layer.solve_block(&asked).is_err(), "{}", asked.canonical());
    }
}
