//! A solve that a test plays through the rows, for `tests/branches.rs` and `tests/stretches.rs`.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    draft_args, solving, CommandLayer, Direction, Error, HeadlessFrames, MemoryStore, Provenance, Receipt, Secret,
    Shell, Status, Table, Transaction, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW,
    PARTIAL_UNDO_ROW, POLICY_ROW, SCRAMBLE_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet};

pub const OPEN: &str = "session.branch.open";
pub const SELECT: &str = "session.branch.select";

pub fn read(text: &str) -> Value {
    json::parse(text.as_bytes()).expect("the test's JSON")
}

pub fn get<'v>(value: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(value, |value, key| match key.parse::<usize>() {
        Ok(at) => &value.as_array().expect(path)[at],
        Err(_) => value.get(key).unwrap_or_else(|| panic!("no `{path}` in {}", value.canonical())),
    })
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

pub fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}

pub fn menu() -> Menu {
    static RECORD: OnceLock<Value> = OnceLock::new();
    let read = || {
        let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        json::parse(&fixture).unwrap().get("menu").unwrap().clone()
    };
    Menu::from_record(&ctx(), RECORD.get_or_init(read)).unwrap()
}

pub fn secret() -> Secret {
    Secret::fixed([7; 32])
}

pub fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

pub fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

pub fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
pub fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

/// A provenance reader that accepts every block.
pub struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

/// A solve that the solver plays through the rows.
pub struct Game {
    pub layer: CommandLayer,
    pub shell: Shell,
    pub frames: HeadlessFrames,
}

pub fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

/// What a stretch of the solve looks like from outside: the state, its mode, the head, the undo and the redo target, the
/// journal's length and the tree.
pub type Stands = (String, String, String, [Option<u64>; 2], usize, Value);

impl Game {
    pub fn new() -> Game {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(ctx(), menu()).unwrap();
        Game::over(layer)
    }

    pub fn over(mut layer: CommandLayer) -> Game {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        Game { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    pub fn opened(log: Vec<Transaction>, from: &MemoryStore) -> CommandLayer {
        let store = MemoryStore { log, ..from.clone() };
        CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), menu()).unwrap()
    }

    /// The solve as the next opening of the program finds it, which must be the solve that stands.
    pub fn reopened(&self) -> Game {
        let layer = Game::opened(self.log(), self.layer.store());
        assert_eq!(layer.recovery(), None);
        let other = Game::over(layer);
        assert_eq!(other.stands(), self.stands(), "the solve opened again");
        other
    }

    pub fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    pub fn done(&mut self, row: &str, args: Value) -> u64 {
        let before = self.log().len();
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        assert_eq!(self.log().len(), before + 1, "{row}: one act is one action");
        self.layer.position().order
    }

    pub fn turn(&mut self, letters: &[i64]) -> u64 {
        let id = self.preview(draft_args(&word(letters)));
        self.done("operation.execute", json::object([("preview", number(id))]))
    }

    /// Previews and presents a word; its number.
    pub fn preview(&mut self, args: Value) -> u64 {
        let Status::Running(id) = self.press("operation.preview", args).status else { panic!("no preview") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        id
    }

    /// Begins another solve with a scramble of three turns.
    pub fn scramble(&mut self) -> u64 {
        let args = [("seed", Value::Int(7)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        let id = self.preview(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", json::object([("preview", number(id))]))
    }

    pub fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.press(row, json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]))
    }

    pub fn undo(&mut self) {
        assert!(landed(&self.step(Direction::Undo)));
    }

    pub fn redo(&mut self) {
        assert!(landed(&self.step(Direction::Redo)));
    }

    pub fn part(&mut self, entry: u64, keep: u64) -> u64 {
        self.done(PARTIAL_UNDO_ROW, json::object([("entry", number(entry)), ("move", number(keep))]))
    }

    pub fn lock(&mut self, orbits: &[i64]) {
        let orbits = Value::Array(orbits.iter().copied().map(Value::Int).collect());
        self.done("protection.orbit.set", json::object([("confirm", Value::Bool(true)), ("orbits", orbits)]));
    }

    pub fn policy(&mut self, policy: &str) {
        self.done(POLICY_ROW, json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]));
    }

    pub fn jumble(&mut self, on: bool) -> u64 {
        let revision = self.layer.revision().to_json();
        self.done(if on { JUMBLE_ON_ROW } else { JUMBLE_OFF_ROW }, json::object([("revision", revision)]))
    }

    /// Menu item `item` at cap 0, where the items 1 to 11 are turns of the puzzle without Jumble.
    pub fn twist(&mut self, item: u64) -> u64 {
        let ((cap, letter), revision) = (letter(item), self.layer.revision().to_json());
        self.done(JUMBLE_TWIST_ROW, json::object([("cap", cap), ("letter", letter), ("revision", revision)]))
    }

    /// The items as one word with Jumble on.
    pub fn menu_word(&mut self, items: &[u64]) -> u64 {
        let letter = |&item| {
            let (cap, letter) = letter(item);
            json::object([("cap", cap), ("letter", letter)])
        };
        let letters = json::object([("letters", Value::Array(items.iter().map(letter).collect()))]);
        self.preview(json::object([("draft", letters)]));
        let args = self.layer.word_preview().expect("a word's preview").commit_args();
        self.done(JUMBLE_WORD_ROW, args)
    }

    /// Goes to the state after the action `head`.
    pub fn go(&mut self, head: u64) -> u64 {
        self.done(SELECT, to(head))
    }

    /// Opens a line at the step `at` and gives its number.
    pub fn open_at(&mut self, at: u64) -> u64 {
        self.done(OPEN, json::object([("at", number(at))]))
    }

    pub fn digest(&self) -> String {
        self.layer.revision().digest.clone()
    }

    pub fn log(&self) -> Vec<Transaction> {
        self.layer.store().log.clone()
    }

    pub fn page(&self) -> Value {
        self.layer.solve_tree(&json::object([])).unwrap()
    }

    pub fn told(&self, path: &str) -> Value {
        get(&self.page(), path).clone()
    }

    /// The solver's line and step, and the line that stands.
    pub fn place(&self) -> (u64, u64, u64) {
        let n = |path: &str| self.told(path).as_i64().unwrap() as u64;
        (n("current.line"), n("current.step"), n("stands"))
    }

    /// The line that each entry of the history of the moves names, over all its pages.
    pub fn listed_lines(&self) -> BTreeMap<u64, u64> {
        let (mut lines, mut before, mut at) = (BTreeMap::new(), Value::Null, Value::Null);
        loop {
            let asked = [("at", at), ("before", before), ("history", text("moves")), ("limit", number(200))];
            let page = self.layer.history_page(&json::object(asked)).unwrap();
            let n = |entry: &Value, name: &str| get(entry, name).as_i64().unwrap() as u64;
            let entries = get(&page, "entries").as_array().unwrap();
            lines.extend(entries.iter().map(|entry| (n(entry, "entry"), n(entry, "line"))));
            (at, before) = (get(&page, "reading").clone(), get(&page, "next").clone());
            if before == Value::Null {
                return lines;
            }
        }
    }

    /// What the reading says of the way to `step`.
    pub fn way(&self, step: u64) -> Value {
        self.layer.solve_tree(&json::object([("way", number(step))])).unwrap()
    }

    pub fn stands(&self) -> Stands {
        let revision = self.layer.revision();
        let hints = [Direction::Undo, Direction::Redo].map(|way| self.layer.undo_hint(way).map(|hint| hint.target));
        let (digest, mode, head) = (revision.digest.clone(), revision.mode.to_owned(), revision.head.clone());
        (digest, mode, head, hints, self.log().len(), self.page())
    }

    pub fn refuses(&mut self, row: &str, args: Value, code: &str, said: &str) {
        let before = self.stands();
        let receipt = self.press(row, args.clone());
        let Status::Refused(error) = &receipt.status else { panic!("{row} is not refused: {:?}", receipt.status) };
        assert_eq!(error.code, code, "{row} {}: {error:?}", args.canonical());
        assert!(error.detail.contains(said), "{row} {}: {error:?}", args.canonical());
        assert_eq!(self.stands(), before, "{row} {}", args.canonical());
    }

    /// Requires that no press leads to `step`, that the reading says so too with the same words, and that nothing changed.
    pub fn bars(&mut self, step: u64, code: &str, said: &str) {
        let told = self.way(step);
        assert_eq!(get(&told, "possible"), &Value::Bool(false), "{}", told.canonical());
        let why = get(&told, "why").as_str().unwrap().to_owned();
        assert!(why.contains(said), "the reading says: {why}");
        self.refuses(SELECT, to(step), code, &why);
        self.refuses(OPEN, json::object([("at", number(step))]), code, &why);
    }
}

/// Cap 0 and the letter of the menu's item `item` there.
fn letter(item: u64) -> (Value, Value) {
    let menu = menu();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let request = menu_request(&menu.identity, &menu.order, item);
    let binding = Binding { request, cap: 0, operation: Operation::MenuDirect, menu: Some(pin) };
    let Value::Object(mut fields) = binding.to_json() else { panic!("an object") };
    let cap = fields.remove("cap").unwrap();
    (cap, Value::Object(fields))
}

pub fn to(head: u64) -> Value {
    json::object([("confirm", Value::Bool(true)), ("head", number(head))])
}
