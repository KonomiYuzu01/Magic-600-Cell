//! K2 SM-04 (draft; owner, 25 December 2026): what the layer knows of a finished puzzle, and the two moments of a solve.
//! Each test is one case that must never happen; the kernel's and the jumbling engine's full scans are the reference for
//! the facts, and a reopened journal for the moments.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use c600_command::{
    code, draft_args, solving, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, Fate, Genesis,
    HeadlessFrames, History, ImportPlan, LogFormat, MemoryStore, Moment, MomentKind, Provenance, Receipt, Reopen,
    Reserved, Secret, Shell, Status, Store, Table, Transaction, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW,
    LOG_IMPORT_ROW, PARTIAL_UNDO_ROW, ROLLBACK_ROW, SCRAMBLE_ROW,
};
use c600_jumble::completion::{self as jumbling, CompletionFacts, LeftPiece};
use c600_jumble::{q5, rotation, twist::Menu, Context};
use c600_kernel::completion::{self as retained, moments::SolveStart};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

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
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    let fixture = FIXTURE.get_or_init(|| {
        json::parse(&std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap()
    });
    Menu::from_record(&ctx(), fixture.get("menu").unwrap()).unwrap()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

fn back(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

fn reached(letters: &[i64]) -> Snapshot {
    let k = kernel();
    match k.derive(&k.solved(), &k.word(letters).unwrap(), &ProtectedSet::none()).unwrap() {
        Derivation::Derived(derived) => derived.state,
        Derivation::Refused(refused) => panic!("{refused:?}"),
    }
}

/// The letters that take three pieces of `orbit` from their places and leave every other orbit alone.
fn star(orbit: i64, node: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(node)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

/// The 234 letters that exchange three pieces of orbit 33 and restore every colour (`c600-kernel`'s completion).
fn colours_word() -> Vec<i64> {
    let star = |node: i64, sign: i64| {
        let fields =
            [("kind", text("star")), ("node", Value::Int(node)), ("orbit", Value::Int(33)), ("sign", Value::Int(sign))];
        json::object(fields)
    };
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![star(132, -1), star(0, 1), star(31, -1), star(132, 1)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

/// Menu item `item` pressed at `cap`.
fn binding(cap: u32, item: u64) -> Binding {
    let menu = menu();
    Binding {
        request: menu_request(&menu.identity, &menu.order, item),
        cap,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
    }
}

/// The primitive letters of the retained item `item` at `cap`.
fn letters_of(cap: u32, item: u64) -> Vec<i64> {
    let resolution = rotation::resolve(&ctx(), Some(&menu()), &binding(cap, item)).unwrap();
    rotation::retained_word(&ctx(), &resolution).unwrap().into_iter().collect()
}

/// The in-memory store, which can answer that it does not know what became of the next write.
#[derive(Clone, Debug, Default)]
struct Uncertain {
    inner: MemoryStore,
    /// Whether the next write lands without the store saying so.
    lands: Option<bool>,
}

impl Store for Uncertain {
    fn transact(&mut self, transaction: &Transaction) -> Fate {
        match self.lands.take() {
            None => self.inner.transact(transaction),
            Some(lands) => {
                if lands {
                    self.inner.transact(transaction);
                }
                Fate::Unknown
            }
        }
    }

    fn durable(&self, event: &str) -> Option<bool> {
        self.inner.durable(event)
    }

    fn begin(&mut self, genesis: &Genesis) -> Fate {
        self.inner.begin(genesis)
    }

    fn begin_epoch(&mut self, epoch: u64) -> Fate {
        self.inner.begin_epoch(epoch)
    }
}

impl Reopen for Uncertain {
    fn history(&mut self) -> Result<History, Error> {
        self.inner.history()
    }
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
        Ok(ImportPlan {
            checked: checked(),
            model: kernel().identity().model_id,
            start: kernel().solved().digest().to_owned(),
            line: word(&self.0),
            state: reached(&self.0).digest().to_owned(),
            preferences: None,
            left_out: Default::default(),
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
}

type Layer = CommandLayer<Uncertain>;

struct Solve {
    layer: Layer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

/// The facts and the pieces left of the layer's head, scanned whole.
fn scanned<S: Store>(layer: &CommandLayer<S>) -> (CompletionFacts, Vec<LeftPiece>) {
    match layer.jumbled() {
        Some(derived) => {
            let (ctx, state) = (ctx(), derived.state());
            (jumbling::facts(&ctx, state).unwrap(), jumbling::left_pieces(&ctx, state).unwrap())
        }
        None => {
            let (k, state) = (kernel(), layer.snapshot());
            let facts = retained::facts(&k, state).unwrap();
            // The same labels in the jumbling engine's words, field by field.
            let rows = facts.orbits.iter().map(|row| jumbling::OrbitCompletion {
                orbit: row.orbit,
                pieces: row.pieces,
                home: row.home,
                position_wrong: row.position_wrong,
                turned_in_place: row.turned_in_place,
                off_lattice: 0,
                colour_home: row.colour_home,
            });
            let totals = jumbling::CompletionTotals {
                pieces: facts.totals.pieces,
                home: facts.totals.home,
                position_wrong: facts.totals.position_wrong,
                turned_in_place: facts.totals.turned_in_place,
                off_lattice: 0,
                colour_home: facts.totals.colour_home,
            };
            let left = retained::left_pieces(&k, state).unwrap().into_iter().map(|left| LeftPiece {
                piece: left.piece,
                orbit: left.orbit,
                stands: Some(left.stands),
                belongs: left.belongs,
                issue: match left.issue {
                    retained::PieceIssue::Moved => jumbling::PieceIssue::Moved,
                    retained::PieceIssue::TurnedInPlace => jumbling::PieceIssue::TurnedInPlace,
                },
            });
            let facts = CompletionFacts {
                orbits: rows.collect(),
                totals,
                complete: facts.complete,
                colours_restored: facts.colours_restored,
                left: facts.left,
                off_lattice: 0,
            };
            (facts, left.collect())
        }
    }
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = Uncertain::default();
        Solve::over(CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none()))
    }

    fn over(mut layer: Layer) -> Solve {
        if layer.jumbled().is_none() {
            layer.pin_menu(ctx(), menu()).unwrap();
        }
        layer.set_provenance(Box::new(Reader));
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    /// The same solve opened again from its journal.
    fn reopened(&self) -> Solve {
        let store = self.layer.store().clone();
        let layer = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), menu()).unwrap();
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

    fn preview(&mut self, letters: &[i64]) -> Value {
        self.preview_of(draft_args(&word(letters)))
    }

    fn preview_of(&mut self, args: Value) -> Value {
        let receipt = self.press("operation.preview", args);
        let Status::Running(id) = receipt.status else { panic!("{:?}", receipt.status) };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        json::object([("preview", Value::Int(id as i64))])
    }

    /// Commits the word `letters` and gives its order.
    fn turn(&mut self, letters: &[i64]) -> u64 {
        let args = self.preview(letters);
        self.done("operation.execute", args)
    }

    fn step(&mut self, direction: Direction) -> u64 {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]))
    }

    fn undo(&mut self) -> u64 {
        self.step(Direction::Undo)
    }

    fn redo(&mut self) -> u64 {
        self.step(Direction::Redo)
    }

    fn session(&mut self, row: &str) -> u64 {
        let mut fields = vec![("session", text("solve")), ("confirm", Value::Bool(true))];
        if row == "session.practice" {
            fields.push(("fixture", text("start")));
        }
        self.done(row, Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()))
    }

    /// Imports a log whose line is `letters` from solved.
    fn import(&mut self, letters: &[i64]) -> u64 {
        self.layer.set_documents(Box::new(OneLog(letters.to_vec())));
        self.done(LOG_IMPORT_ROW, json::object([("checked", checked().to_json()), ("confirm", Value::Bool(true))]))
    }

    /// Stages the scramble of `length` turns from `seed` and gives its letters.
    fn stage(&mut self, seed: i64, length: i64) -> Vec<i64> {
        let args = json::object([("seed", Value::Int(seed)), ("length", Value::Int(length)), ("phase", text("Core"))]);
        self.done(SCRAMBLE_ROW, args);
        self.layer.current_draft().unwrap().concat()
    }

    /// Commits the draft, where the scramble stands, and gives its order.
    fn scramble(&mut self) -> u64 {
        let args = self.preview_of(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", args)
    }

    fn jumble(&mut self, on: bool) -> u64 {
        let revision = self.layer.revision().to_json();
        self.done(if on { JUMBLE_ON_ROW } else { JUMBLE_OFF_ROW }, json::object([("revision", revision)]))
    }

    fn twist_args(&self, cap: u32, item: u64) -> Value {
        let Value::Object(mut fields) = binding(cap, item).to_json() else { panic!("an object") };
        let cap = fields.remove("cap").unwrap();
        json::object([("cap", cap), ("letter", Value::Object(fields)), ("revision", self.layer.revision().to_json())])
    }

    fn twist(&mut self, cap: u32, item: u64) -> u64 {
        let args = self.twist_args(cap, item);
        self.done(JUMBLE_TWIST_ROW, args)
    }

    /// The moments of the finished puzzle in the present solve: which, and the entry that earned each.
    fn moments(&self) -> Vec<(MomentKind, u64)> {
        self.told().into_iter().filter(|(kind, _)| matches!(kind, ColoursRestored | Complete)).collect()
    }

    /// Every moment of the present solve: which, and the entry that earned each.
    fn told(&self) -> Vec<(MomentKind, u64)> {
        self.layer.completion().moments.iter().map(|moment| (moment.kind, moment.entry)).collect()
    }

    /// The moving orbits whose every piece is home.
    fn finished(&self) -> Vec<i32> {
        let facts = self.layer.completion().facts.expect("the facts are known");
        facts.orbits.iter().filter(|row| row.orbit >= 0 && row.home == row.pieces).map(|row| row.orbit).collect()
    }

    /// Requires the kept facts to be the full scan's, at the head they name.
    fn agrees(&self, tag: &str) {
        let (facts, left) = scanned(&self.layer);
        let reading = self.layer.completion();
        assert_eq!(&reading.revision, self.layer.revision(), "{tag}");
        assert_eq!(reading.facts.as_ref(), Some(&facts), "{tag}");
        assert_eq!(self.layer.completion_left(None, usize::MAX - 1), Some((left, false)), "{tag}");
    }

    /// Requires a reopen to give the same solve, moments and facts.
    fn reopens(&self, tag: &str) {
        let (mine, other) = (self.layer.completion(), self.reopened());
        let theirs = other.layer.completion();
        assert_eq!(
            (&theirs.facts, theirs.solve, theirs.start, theirs.practice, &theirs.moments),
            (&mine.facts, mine.solve, mine.start, mine.practice, &mine.moments),
            "{tag}"
        );
        assert_eq!(other.layer.position().moments, self.layer.position().moments, "{tag}");
    }
}

use MomentKind::{ColoursRestored, Complete, OrbitFinished, PiecePlaced};

/// 1. Only a turn that the solver committed earns a moment. A new solve, a reset, an import, a practice copy, an undo, a
/// redo, a partial undo, a rollback and a reopen earn none, each time they come to stand at a finished puzzle.
#[test]
fn nothing_but_a_committed_turn_earns_a_moment() {
    let mut f = Solve::new();
    f.session("session.new");
    assert_eq!(f.layer.completion().start, SolveStart::AtHome);
    // Mixed by the solver's own turns from home, and back.
    let first = f.turn(&[1, 2]);
    f.turn(&[-2, -1]);
    f.undo();
    f.redo();
    assert_eq!(f.moments(), []);
    f.session("session.reset");
    f.import(&[5, -5]);
    assert_eq!((f.moments(), f.layer.completion().facts.unwrap().complete), (vec![], true));

    // From here on the solve started mixed, and still these earn nothing.
    let import = f.import(&[1, 2, 3]);
    assert_eq!((f.layer.completion().solve, f.layer.completion().start), (import, SolveStart::Mixed));
    let entry = f.turn(&[-3, -2, -1, 4]);
    let args = json::object([("entry", Value::Int(entry as i64)), ("move", Value::Int(3))]);
    f.done(PARTIAL_UNDO_ROW, args);
    assert_eq!((f.moments(), f.layer.completion().facts.unwrap().complete), (vec![], true), "a partial undo");
    f.undo();
    let hint = f.layer.rollback_hint(first).unwrap();
    f.done(ROLLBACK_ROW, json::object([("hint", hint.to_json())]));
    assert_eq!(f.moments(), [], "a rollback");
    let kept = f.reopened().layer.position().moments;
    assert!(kept.iter().all(|moment| moment.kind == PiecePlaced && moment.entry == entry), "{kept:?}");
    let hint = f.layer.rollback_hint(entry).unwrap();
    f.done(ROLLBACK_ROW, json::object([("hint", hint.to_json())]));
    f.session("session.reset");
    assert_eq!(f.moments(), [], "a reset");
    f.undo();

    // The turn that finishes it does.
    let turn = f.turn(&[-4]);
    assert_eq!(f.moments(), [(Complete, turn)]);
    f.agrees("finished");
    f.reopens("finished");
}

/// 1. A practice copy earns nothing, whatever is done in it.
#[test]
fn a_practice_copy_earns_nothing() {
    let play = |row: &str| {
        let mut f = Solve::new();
        f.session(row);
        f.import(&[1, 2]);
        f.turn(&[-2, -1]);
        let word = f.stage(7, 3);
        f.scramble();
        f.turn(&back(&word));
        f.reopens(row);
        (f.layer.completion().practice, f.layer.position().moments.len())
    };
    assert_eq!(play("session.practice"), (true, 0));
    assert!(play("session.new").1 > 0, "the same in a solve");
}

/// Never: a role of one solve is shown for another (`layer/roles.rs`). An import begins a solve without one and its undo
/// gives them back; a practice copy opens a journal of its own, so it cannot begin where a role stands already.
#[test]
fn an_import_and_a_practice_copy_begin_without_roles() {
    let name = |f: &mut Solve| {
        f.done("orbit.switch", json::object([("orbit", Value::Int(33))]));
        f.done("buffer.assign", json::object([("role", text("A")), ("position", Value::Int(115))]));
        f.layer.roles().unwrap()
    };
    let none = |f: &Solve| {
        let roles = f.layer.roles().unwrap();
        assert_eq!((roles.orbit, roles.target, roles.buffers, roles.certified), (None, None, [None, None], None));
    };
    let mut f = Solve::new();
    f.session("session.new");
    let named = name(&mut f);
    f.import(&[1, 2]);
    none(&f);
    none(&f.reopened());
    f.undo();
    assert_eq!((f.layer.roles().unwrap(), f.reopened().layer.roles().unwrap()), (named.clone(), named));

    let args = [("session", text("solve")), ("fixture", text("start")), ("confirm", Value::Bool(true))];
    let refused = f.press("session.practice", json::object(args));
    assert!(matches!(&refused.status, Status::Refused(error) if error.code == code::NOT_GRANTED), "{refused:?}");
    let mut copy = Solve::new();
    copy.session("session.practice");
    none(&copy);
    let named = name(&mut copy);
    assert_eq!(copy.reopened().layer.roles().unwrap(), named);
}

/// 1. A turn that restores colours and labels at once earns only the full moment; one that restores the colours alone
/// earns the small one, with the number of pieces left, and the full one stays to be earned.
#[test]
fn the_colours_alone_earn_the_small_moment() {
    let three = colours_word();
    let mut f = Solve::new();
    let mixed: Vec<i64> = three.iter().copied().chain([5]).collect();
    let import = f.import(&mixed);
    let small = f.turn(&[-5]);
    let moment = Moment { kind: ColoursRestored, entry: small, solve: import, left: 3 };
    assert_eq!(f.layer.completion().moments.last(), Some(&moment));
    // The colours do not finish an orbit whose pieces are exchanged.
    assert!(!f.finished().contains(&33) && !f.told().contains(&(OrbitFinished { orbit: 33 }, small)));
    f.agrees("three left");
    let left = f.layer.completion_left(None, 2).unwrap();
    assert_eq!((left.0.iter().map(|left| left.piece).collect::<Vec<_>>(), left.1), (vec![35611, 35686], true));
    let rest = f.layer.completion_left(Some(35686), 2).unwrap();
    assert_eq!((rest.0.iter().map(|left| left.piece).collect::<Vec<_>>(), rest.1), (vec![35778], false));
    let full = f.turn(&back(&three));
    assert_eq!(f.moments(), [(ColoursRestored, small), (Complete, full)]);
    assert!(f.told().contains(&(OrbitFinished { orbit: 33 }, full)));
    f.reopens("both");

    let import = f.import(&[1]);
    let turn = f.turn(&[-1]);
    let moment = Moment { kind: Complete, entry: turn, solve: import, left: 0 };
    assert_eq!(f.layer.completion().moments.last(), Some(&moment));
}

/// K2 hook 4. A turn that brings pieces home by their labels says so, and one that brings an orbit's last piece home says
/// that this orbit is finished. An orbit with a piece away is not, and of the turns that placed pieces the newest is
/// kept, so that a long solve carries no list of them.
#[test]
fn a_turn_tells_the_pieces_and_the_orbits_that_it_brings_home() {
    let (last, next, first) = (star(33, 1), star(33, 2), star(27, 1));
    let mut f = Solve::new();
    let import = f.import(&[last.clone(), next.clone(), first.clone()].concat());
    assert_eq!((f.told(), f.finished().len()), (vec![], 33), "a mixed log brings nothing home");
    let one = f.turn(&back(&first));
    assert_eq!(f.told(), [(PiecePlaced, one), (OrbitFinished { orbit: 27 }, one)]);
    let left = f.layer.completion().facts.unwrap().left;
    assert!(
        f.layer.completion().moments.iter().all(|moment| (moment.solve, moment.left) == (import, left)) && left > 3
    );
    let two = f.turn(&back(&next));
    assert!(!f.finished().contains(&33));
    assert_eq!(f.told(), [(OrbitFinished { orbit: 27 }, one), (PiecePlaced, two)]);
    let three = f.turn(&back(&last));
    let every = [
        (OrbitFinished { orbit: 27 }, one),
        (PiecePlaced, three),
        (OrbitFinished { orbit: 33 }, three),
        (Complete, three),
    ];
    assert_eq!(f.told(), every);
    f.reopens("every orbit");
    assert_eq!(f.layer.position().moments.len(), every.len());
}

/// K2 hook 4. Never: a piece or an orbit is told of twice in a solve, whatever took it away and brought it back, and what
/// was home when the solve began is never told of.
#[test]
fn a_piece_and_an_orbit_are_told_of_once() {
    let (other, mine) = (star(33, 1), star(27, 1));
    let mixed = [other, mine.clone()].concat();
    let mut f = Solve::new();
    // Home at the end of the log, and away once the solver steps back inside it.
    let import = f.import(&[mixed.clone(), back(&mine)].concat());
    let part = [("entry", Value::Int(import as i64)), ("move", Value::Int(mixed.len() as i64))];
    f.done(PARTIAL_UNDO_ROW, json::object(part));
    assert!(!f.finished().contains(&27));
    f.turn(&back(&mine));
    assert_eq!((f.told(), f.finished().contains(&27)), (vec![], true), "home when the solve began");

    f.import(&mixed);
    f.turn(&[5]);
    f.turn(&[-5]);
    assert_eq!(f.told(), [], "home since the solve began");
    let turn = f.turn(&back(&mine));
    let told = [(PiecePlaced, turn), (OrbitFinished { orbit: 27 }, turn)];
    assert_eq!(f.told(), told);
    f.undo();
    f.redo();
    assert_eq!(f.told(), told, "an undo and its redo");
    f.undo();
    f.turn(&back(&mine));
    assert_eq!(f.told(), told, "the same turn again");
    f.turn(&mine);
    f.turn(&back(&mine));
    assert_eq!(f.told(), told, "away and back");
    f.reopens("told once");
}

/// K2 hook 4. Never: an import, a reset, a practice copy or a step back that brings pieces home tells of them. What such a
/// step brought home is not told of by the next turn either, and a turn that brings it home itself still is.
#[test]
fn only_a_turn_tells_that_something_came_home() {
    let (other, mine) = (star(33, 1), star(27, 1));
    let mixed = [other.clone(), mine.clone()].concat();
    let mut f = Solve::new();
    f.import(&mixed);
    f.import(&other);
    assert!(f.finished().contains(&27));
    assert_eq!(f.told(), [], "an import");
    f.undo();
    f.session("session.reset");
    assert_eq!((f.told(), f.finished().len()), (vec![], 35), "a reset");
    f.undo();

    let back_home = back(&mine);
    let entry = f.turn(&[back_home.clone(), vec![5]].concat());
    let part = json::object([("entry", Value::Int(entry as i64)), ("move", Value::Int(back_home.len() as i64))]);
    f.done(PARTIAL_UNDO_ROW, part);
    assert!(f.finished().contains(&27));
    assert!(!f.told().iter().any(|(kind, _)| *kind == OrbitFinished { orbit: 27 }), "a partial undo");
    let before = f.told();
    f.turn(&[7]);
    f.turn(&[-7]);
    assert_eq!(f.told(), before, "it was home before these turns");
    f.reopens("a partial undo");

    let mut f = Solve::new();
    f.import(&mixed);
    let entry = f.turn(&[back_home.clone(), vec![5]].concat());
    let part = json::object([("entry", Value::Int(entry as i64)), ("move", Value::Int(back_home.len() as i64))]);
    f.done(PARTIAL_UNDO_ROW, part);
    f.undo();
    f.undo();
    let turn = f.turn(&back_home);
    assert!(f.told().contains(&(OrbitFinished { orbit: 27 }, turn)), "the solver's own turn");

    let mut f = Solve::new();
    f.session("session.practice");
    f.import(&mixed);
    f.turn(&back_home);
    assert_eq!((f.told(), f.finished().contains(&27)), (vec![], true), "a practice copy");
    assert_eq!(f.layer.position().moments, []);

    // A puzzle that the solver mixed by hand from home.
    let mut f = Solve::new();
    f.session("session.new");
    f.turn(&mine);
    f.turn(&back_home);
    assert_eq!(f.told(), []);
}

/// 2. A moment comes once: not again after a restart, after an uncertain write, or when the turn is undone and made again.
#[test]
fn a_moment_is_earned_once() {
    for lands in [true, false] {
        let mut f = Solve::new();
        f.import(&[1, 2]);
        let args = f.preview(&[-2, -1]);
        f.layer.store_mut().lands = Some(lands);
        let before = f.layer.position();
        let receipt = f.press("operation.execute", args);
        assert_eq!(receipt.status, Status::UnknownOutcome);
        assert_eq!(f.layer.position().moments, before.moments, "nothing is earned while the write is uncertain");
        f.layer.restart(secret());
        f.shell.restart(secret());
        assert_eq!(f.layer.recovery(), None);
        let earned: Vec<_> = if lands { vec![(Complete, before.order + 1)] } else { vec![] };
        assert_eq!(f.moments(), earned, "landed: {lands}");
        if !lands {
            f.turn(&[-2, -1]);
        }
        let earned = f.moments();
        assert_eq!(earned.len(), 1);
        // What came home with it, too.
        let told = f.told();
        assert!(told.len() > 2 && told.iter().all(|(_, entry)| *entry == earned[0].1), "{told:?}");
        f.undo();
        f.turn(&[-2, -1]);
        assert_eq!(f.told(), told, "the same turn again");
        f.undo();
        f.redo();
        f.layer.restart(secret());
        f.shell.restart(secret());
        assert_eq!(f.told(), told, "after a restart");
        f.reopens("once");
        let mut again = f.reopened();
        again.undo();
        again.turn(&[-2, -1]);
        assert_eq!(again.told(), told, "after a reopen");
    }
}

/// 3. A moment is not lost: to a reset that was undone, to Jumble on and off, or to an import that was undone, which gives
/// the solve before it back with what it had earned. A command right after the turn does not hide it.
#[test]
fn a_moment_is_not_lost() {
    let play = |crossing: bool| {
        let mut f = Solve::new();
        let import = f.import(&[1, 2]);
        f.session("session.reset");
        assert_eq!(f.layer.completion().start, SolveStart::AtHome);
        f.undo();
        if crossing {
            f.jumble(true);
            f.jumble(false);
        }
        assert_eq!((f.layer.completion().solve, f.layer.completion().start), (import, SolveStart::Mixed));
        let turn = f.turn(&[-2, -1]);
        assert_eq!(f.moments(), [(Complete, turn)], "crossing: {crossing}");
        (f, import, [(Complete, turn)])
    };
    play(true);
    let (mut f, import, earned) = play(false);

    // An import and its undo, and its redo with what it earned itself.
    let other = f.import(&[3]);
    assert_eq!(f.moments(), []);
    let second = f.turn(&[-3]);
    f.undo();
    f.undo();
    assert_eq!((f.layer.completion().solve, f.moments()), (import, earned.to_vec()));
    f.redo();
    assert_eq!((f.layer.completion().solve, f.moments()), (other, vec![(Complete, second)]));
    f.reopens("the import again");
    f.undo();
    f.turn(&[7]);
    assert_eq!(f.moments(), earned, "another line after the import");
    f.reopens("another line");

    // The position names a moment also when a reset, and a turn after it, came before anyone looked.
    f.import(&[4]);
    let before = f.layer.position().order;
    let turn = f.turn(&[-4]);
    f.turn(&[9]);
    f.session("session.reset");
    f.turn(&[9]);
    let since: Vec<u64> =
        f.layer.position().moments.iter().map(|moment| moment.entry).filter(|&entry| entry > before).collect();
    assert!(!since.is_empty() && since.iter().all(|entry| *entry == turn), "{since:?}");
}

/// 3. With Jumble on the puzzle is finished by its own facts: the solve goes on through the crossing, a piece off the
/// lattice is counted as such, and the turn that brings every sticker home earns the moment once.
#[test]
fn a_solve_is_finished_with_jumble_on() {
    let items = menu().for_cap(&ctx(), 0).unwrap();
    let inverse = q5::transpose(&items[12].matrix);
    let undone = items.iter().position(|item| *item.matrix == inverse).unwrap() as u64;
    let mut f = Solve::new();
    f.import(&back(&letters_of(0, 1)));
    f.jumble(true);
    f.agrees("on");
    f.twist(0, 12);
    f.agrees("off the lattice");
    let facts = f.layer.completion().facts.unwrap();
    assert!(facts.off_lattice > 0 && !facts.complete && !facts.colours_restored);
    f.reopens("off the lattice");
    f.twist(0, undone);
    assert_eq!(f.told(), [], "what was home when the solve began is home again");
    let turn = f.twist(0, 1);
    f.agrees("finished");
    assert_eq!(f.moments(), [(Complete, turn)]);
    assert!(matches!(f.told()[..], [(PiecePlaced, _), (OrbitFinished { .. }, _), .., (Complete, _)]));
    f.jumble(false);
    f.agrees("off");
    f.turn(&[1]);
    f.turn(&[-1]);
    assert_eq!(f.moments(), [(Complete, turn)]);
    f.reopens("off");
}

/// Never: what was asked for in a solve that is over is taken for one of this solve, because the two look the same.
#[test]
fn another_solve_and_another_mode_begin_anew() {
    let mut f = Solve::new();
    let mut last = f.layer.beginnings();
    let mut began = |f: &Solve, by: u64, what: &str| {
        let now = f.layer.beginnings();
        assert_eq!(now - std::mem::replace(&mut last, now), by, "{what}");
    };
    f.turn(&[1]);
    f.undo();
    began(&f, 0, "a turn and its undo");
    f.session("session.reset");
    began(&f, 1, "a reset");
    f.session("session.reset");
    began(&f, 1, "a reset of a solve without a turn");
    f.jumble(true);
    began(&f, 1, "Jumble on");
    f.jumble(false);
    began(&f, 1, "Jumble off");
    f.undo();
    began(&f, 1, "the undo of the crossing back");
}

/// 3. The undo of the session's opening, planned beside the head and written as one gesture, leaves the same solve as a
/// reopen, and the session's moments stand.
#[test]
fn the_undo_of_the_opening_leaves_the_first_solve() {
    let mut f = Solve::new();
    f.session("session.new");
    f.import(&[1, 2]);
    let turn = f.turn(&[-2, -1]);
    let written = Arc::new(AtomicUsize::new(0));
    let steps_written = written.clone();
    f.layer.arm_opening_undo(1, move |store, steps| {
        steps_written.store(steps.len(), Ordering::Relaxed);
        steps.iter().map(|step| store.transact(step)).find(|fate| *fate != Fate::Durable).unwrap_or(Fate::Durable)
    });
    let hint = f.layer.rollback_hint(0).unwrap();
    f.done(ROLLBACK_ROW, json::object([("hint", hint.to_json())]));
    assert_eq!(written.load(Ordering::Relaxed), 3, "one gesture");
    let reading = f.layer.completion();
    assert_eq!((reading.solve, reading.start, reading.moments), (0, SolveStart::AtHome, vec![]));
    let entries: Vec<_> = f.layer.position().moments.iter().map(|moment| moment.entry).collect();
    assert!(!entries.is_empty() && entries.iter().all(|entry| *entry == turn), "{entries:?}");
    f.agrees("the opening undone");
    f.reopens("the opening undone");
}

/// 4. The commit of a staged scramble begins the solve in the mixed state: it is not a turn, and what the solver does
/// after it earns the moments. Undone, the solve before it stands again.
#[test]
fn a_scramble_begins_a_solve() {
    let mut f = Solve::new();
    f.session("session.new");
    let word = f.stage(7, 3);
    let begun = f.scramble();
    let reading = f.layer.completion();
    assert_eq!((reading.solve, reading.start, reading.moments), (begun, SolveStart::Mixed, vec![]));
    let turn = f.turn(&back(&word));
    assert_eq!(f.moments(), [(Complete, turn)]);
    f.reopens("a scramble");
    f.undo();
    f.undo();
    assert_eq!((f.layer.completion().solve, f.layer.completion().start), (1, SolveStart::AtHome));

    // A scramble that finishes the puzzle by chance earns nothing, and a word the solver wrote is a turn.
    let mut f = Solve::new();
    f.import(&[4]);
    assert_eq!(f.stage(4440, 1), [-4]);
    let begun = f.scramble();
    assert_eq!((f.layer.completion().solve, f.moments()), (begun, vec![]));
    let import = f.import(&[4]);
    let turn = f.turn(&[1, -1, -4]);
    assert_eq!((f.layer.completion().solve, f.moments()), (import, vec![(Complete, turn)]));
}

/// 1. A practice copy is one for the whole session: also when its opening is undone and a mixed log is imported after it.
#[test]
fn a_practice_copy_stays_one_when_its_opening_is_undone() {
    let mut f = Solve::new();
    f.session("session.practice");
    f.undo();
    assert!(f.layer.completion().practice, "the opening is undone");
    f.import(&[1, 2]);
    f.turn(&[-2, -1]);
    assert_eq!((f.layer.completion().practice, f.moments()), (true, vec![]));
    assert_eq!(f.layer.position().moments, []);
    f.reopens("the copy again");
}

/// 2. A reset is undone only as a whole, also behind another one that turns nothing: its own turns lead home, so with a part
/// of them undone the last turn alone would finish the solve. The whole undo goes back to the solve before it.
#[test]
fn a_reset_is_undone_only_as_a_whole() {
    let solve = |f: &Solve| (f.layer.completion().solve, f.layer.completion().start);
    let mut f = Solve::new();
    let import = f.import(&[1, 2, 3]);
    let reset = f.session("session.reset");
    for again in [false, true] {
        if again {
            f.session("session.reset");
        }
        let before = (f.layer.snapshot().digest().to_owned(), f.layer.revision().clone(), solve(&f));
        for keep in 0..3 {
            let args = json::object([("entry", Value::Int(reset as i64)), ("move", Value::Int(keep))]);
            let Status::Refused(error) = f.press(PARTIAL_UNDO_ROW, args).status else {
                panic!("a part of a reset is undone")
            };
            assert_eq!(error.code, code::ARGUMENT_FORM);
            assert_eq!(
                (f.layer.snapshot().digest().to_owned(), f.layer.revision().clone(), solve(&f)),
                before,
                "keeps {keep}"
            );
        }
        f.reopens("still home");
    }
    f.undo();
    f.undo();
    assert_eq!(solve(&f), (import, SolveStart::Mixed));
    // One that steps back inside a mixed log stays in its solve.
    let import = f.import(&[4, 5]);
    f.done(PARTIAL_UNDO_ROW, json::object([("entry", Value::Int(import as i64)), ("move", Value::Int(1))]));
    assert_eq!((f.layer.completion().solve, f.layer.completion().start), (import, SolveStart::Mixed));
    f.reopens("inside the log");
}

/// 4. Each whole execution of a scramble begins a solve from the state it leads to, also one that the same scramble, drawn
/// again since its commit emptied the draft, began before: after a reset it is scrambled again, and who solves it again has earned it again.
#[test]
fn each_execution_of_a_scramble_begins_a_solve() {
    let solve = |f: &Solve| (f.layer.completion().solve, f.layer.completion().start);
    let mut f = Solve::new();
    f.session("session.new");
    let word = f.stage(7, 3);
    let first = f.scramble();
    let turn = f.turn(&back(&word));
    assert_eq!((solve(&f), f.moments()), ((first, SolveStart::Mixed), vec![(Complete, turn)]));
    let reset = f.session("session.reset");
    assert_eq!(f.stage(7, 3), word);
    let again = f.scramble();
    assert_eq!((solve(&f), f.moments()), ((again, SolveStart::Mixed), vec![]));
    f.reopens("scrambled again");
    let turn = f.turn(&back(&word));
    assert_eq!((solve(&f), f.moments()), ((again, SolveStart::Mixed), vec![(Complete, turn)]));
    f.reopens("solved again");

    // The undo of the second execution goes back to the solve before it, which is the reset's, and the redo comes back.
    f.undo();
    f.undo();
    assert_eq!((solve(&f), f.moments()), ((reset, SolveStart::AtHome), vec![]));
    assert_eq!(f.layer.current_draft().unwrap().concat(), word, "an undo of its commit brings the scramble back");
    f.reopens("the second undone");
    f.redo();
    assert_eq!((solve(&f), f.moments()), ((again, SolveStart::Mixed), vec![(Complete, turn)]));
    f.undo();
    let third = f.scramble();
    assert_eq!(solve(&f), (third, SolveStart::Mixed), "after an undo");

    // The state that it leads to decides. A half-turn is its own inverse, so this scramble's second execution, on top of
    // its first, leads home: that is no solved puzzle, and nothing after it is.
    let mut f = Solve::new();
    f.session("session.new");
    assert_eq!(f.stage(2104, 1), [1]);
    let first = f.scramble();
    f.stage(2104, 1);
    let home = f.scramble();
    assert_eq!((solve(&f), f.moments()), ((home, SolveStart::AtHome), vec![]));
    f.reopens("home by the scramble");
    f.undo();
    assert_eq!(solve(&f), (first, SolveStart::Mixed));
}

/// 5. The facts are of the head that the reading names, or are said to be unknown.
#[test]
fn facts_of_another_head_are_unknown() {
    let mut f = Solve::new();
    f.turn(&[1]);
    f.agrees("a turn");
    let head = f.layer.snapshot().clone();
    f.layer.fault_replace_head(kernel().solved());
    assert_eq!((f.layer.completion().facts, f.layer.completion_left(None, 1)), (None, None));
    f.layer.fault_replace_head(head);
    f.agrees("the head again");
}

/// 6. The kept facts are the full scan's after every step of a long random line, and a reopen gives the same solve.
#[test]
fn kept_facts_are_the_full_scan() {
    let mut seed: u64 = 0xC600_0004;
    let mut random = |below: u64| {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % below
    };
    let mut f = Solve::new();
    let mut done: std::collections::BTreeMap<&str, usize> = Default::default();
    for index in 0..300 {
        let letters: Vec<i64> =
            (0..1 + random(4)).map(|_| (1 + random(40) as i64) * if random(2) == 0 { 1 } else { -1 }).collect();
        let on = f.layer.jumbled().is_some();
        let what = match random(20) {
            0..=4 if on => {
                let args = f.twist_args([0, 0, 1, 77][random(4) as usize], random(60));
                if landed(&f.press(JUMBLE_TWIST_ROW, args)) {
                    "twist"
                } else {
                    "refused twist"
                }
            }
            0..=4 => {
                f.turn(&letters);
                "turn"
            }
            5..=8 if f.layer.undo_hint(Direction::Undo).is_some() => {
                f.undo();
                "undo"
            }
            9..=11 if f.layer.undo_hint(Direction::Redo).is_some() => {
                f.redo();
                "redo"
            }
            12 if !on && f.layer.head_entry().is_some_and(|(_, moves)| moves > 1) => {
                let (entry, moves) = f.layer.head_entry().unwrap();
                let keep = random(moves as u64) as i64;
                let args = json::object([("entry", Value::Int(entry as i64)), ("move", Value::Int(keep.max(1)))]);
                if landed(&f.press(PARTIAL_UNDO_ROW, args)) {
                    "partial undo"
                } else {
                    "refused partial undo"
                }
            }
            13 => {
                let target = random(f.layer.position().order + 1);
                match f.layer.rollback_hint(target) {
                    Some(hint) => {
                        f.done(ROLLBACK_ROW, json::object([("hint", hint.to_json())]));
                        "rollback"
                    }
                    None => continue,
                }
            }
            14 if !on => {
                f.layer.set_documents(Box::new(OneLog(letters)));
                let args = json::object([("checked", checked().to_json()), ("confirm", Value::Bool(true))]);
                // A log is not imported over a line that crossed into Jumble.
                if landed(&f.press(LOG_IMPORT_ROW, args)) {
                    "import"
                } else {
                    "refused import"
                }
            }
            15 if random(3) == 0 => {
                f.session("session.reset");
                "reset"
            }
            16..=17 => {
                let row = if on { JUMBLE_OFF_ROW } else { JUMBLE_ON_ROW };
                let args = json::object([("revision", f.layer.revision().to_json())]);
                if landed(&f.press(row, args)) {
                    row
                } else {
                    "refused crossing"
                }
            }
            18 if random(4) == 0 => {
                f.reopens("reopened");
                f = f.reopened();
                "reopen"
            }
            _ => continue,
        };
        *done.entry(what).or_default() += 1;
        f.agrees(&format!("step {index}, {what}"));
    }
    for what in ["turn", "twist", "undo", "redo", "partial undo", "rollback", "import", "reset", "reopen"] {
        assert!(done.contains_key(what), "the line has no {what}: {done:?}");
    }
    assert!(done.contains_key(JUMBLE_ON_ROW) && done.contains_key(JUMBLE_OFF_ROW), "{done:?}");
    f.reopens("the end");
}

/// 7. The journal says nothing new: the entry of a turn that earned a moment has the fields of any other turn's.
#[test]
fn the_journal_has_no_field_for_a_moment() {
    let mut f = Solve::new();
    f.import(&[1]);
    f.turn(&[2]);
    f.turn(&[-2, -1]);
    assert_eq!(f.moments().len(), 1);
    let fields = |entry: &Transaction| match entry.to_json() {
        Value::Object(fields) => fields.into_keys().collect::<Vec<_>>(),
        _ => panic!("an entry is an object"),
    };
    let log = &f.layer.store().inner.log;
    assert_eq!(fields(&log[2]), fields(&log[1]));
    let known =
        "blocks budget caller command confirm crossing event job kind literal orbits order policy post pre recipe \
                 record records request result revision rotation rotations row target";
    let unknown: Vec<_> = fields(&log[2]).into_iter().filter(|name| !known.split(' ').any(|k| k == name)).collect();
    assert_eq!(unknown, Vec::<String>::new());
}
