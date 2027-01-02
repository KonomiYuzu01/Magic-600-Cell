//! The readings over a real layer in memory: the full kernel, the pinned I_a menu and the product's provenance reader.
//! `tests/data/solve-readings.json` holds answers of this module, which LookLab's K2Readings tests read, so that the two
//! sides cannot drift apart. Source evidence: no display, no journal on a disk and no Windows evidence. The C interface is
//! in `tests/services.rs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use c600_command::{Direction, HeadlessFrames, MemoryStore, Secret, Shell, Status, Table};
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::Kernel;
use c600_tools::workspace;

use super::*;

mod endgame;
mod reference;
mod find;
mod fourth;
mod locks;
mod moved;
mod piece;
mod places;
mod tree;

const SECRET: [u8; 32] = [7; 32];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn model() -> &'static (Arc<Kernel>, Arc<Exact>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Exact>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let record = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&record).unwrap().get("menu").unwrap().clone();
        let exact = crate::preload::load_exact(&checkout().join("assets")).unwrap();
        (Arc::new(Kernel::load(&checkout().join("assets")).unwrap()), exact, menu)
    })
}

fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_798_196_584)
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(values.into_iter().collect())
}

fn letters(moves: &[i64]) -> Value {
    list(moves.iter().copied().map(Value::Int))
}

fn recipe(moves: &[i64]) -> Value {
    json::object([("recipe", list([json::object([("kind", text("word")), ("moves", letters(moves))])]))])
}

fn named(name: &str, version: u64) -> Value {
    json::object([("record", text(&format!("macro/{name}"))), ("version", number(version))])
}

fn beside(effects: &Effects, names: &crate::find::Names) -> Beside {
    let (effects, names) = (effects.clone(), names.clone());
    let (setups, pieces, moved, laying, fourth) = Default::default();
    Beside { setups, effects, laying, fourth, names, pieces, moved, documents: [0; 2], source: None, route: Route::START }
}

/// The value at `at`, field names separated by `.`.
#[track_caller]
fn get<'a>(value: &'a Value, at: &str) -> &'a Value {
    at.split('.').fold(value, |value, key| {
        value.get(key).unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

#[track_caller]
fn rows<'a>(value: &'a Value, at: &str) -> &'a [Value] {
    get(value, at).as_array().unwrap()
}

fn page(history: &str, limit: u64, after: Option<&Value>) -> Value {
    let (before, at) = after
        .map_or((Value::Null, Value::Null), |page| (get(page, "value.next").clone(), get(page, "reading").clone()));
    json::object([
        ("read", text("history.page")),
        ("history", text(history)),
        ("limit", number(limit)),
        ("before", before),
        ("at", at),
    ])
}

fn action(page: &Value, entry: &Value, action: &str) -> Value {
    json::object([
        ("read", text("history.action")),
        ("history", get(page, "value.history").clone()),
        ("at", get(page, "reading").clone()),
        ("entry", entry.clone()),
        ("action", text(action)),
    ])
}

fn library(limit: u64, after: Option<&Value>) -> Value {
    let (after, at) = after
        .map_or((Value::Null, Value::Null), |page| (get(page, "value.next").clone(), get(page, "reading").clone()));
    json::object([("read", text("macro.library")), ("limit", number(limit)), ("after", after), ("at", at)])
}

fn bare(read: &str) -> Value {
    json::object([("read", text(read))])
}

/// The arguments of `row` for the turn of cap 0 by `item` of the pinned menu, whose binding the row takes as `field`.
fn turn_args(row: &str, field: &str, item: u64, revision: Value) -> Value {
    let (_, exact, menu) = model();
    let menu = Menu::from_record(exact, menu).unwrap();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let request = menu_request(&pin.set, &pin.order, item);
    let binding = Binding { request, cap: 0, operation: Operation::MenuDirect, menu: Some(pin) };
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").unwrap();
    let Value::Object(mut args) = json::object([("cap", cap), (field, Value::Object(fields))]) else {
        panic!("arguments are an object")
    };
    if row.starts_with("jumble.") {
        args.insert("revision".into(), revision);
    }
    Value::Object(args)
}

struct Solve {
    effects: Effects,
    names: crate::find::Names,
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Solve {
    fn new() -> Solve {
        let (kernel, exact, menu) = model();
        let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
        let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
        let mut layer =
            CommandLayer::new(kernel.clone(), table, Secret::fixed(SECRET), store, "solve", start, protected);
        layer.pin_menu(exact.clone(), Menu::from_record(exact, menu).unwrap()).unwrap();
        Solve::over(layer)
    }

    /// The same solve opened again: another epoch.
    fn reopened(&self) -> Solve {
        Solve::opened(self.layer.store().clone())
    }

    /// The same solve as a build before the history of the desk (ADR-D01.14) wrote it, opened now: no action says which
    /// history it stands in, so the steps of the desk and the locks stand among the moves.
    fn older(&self) -> Solve {
        let mut store = self.layer.store().clone();
        store.log.iter_mut().for_each(|action| action.history = None);
        Solve::opened(store)
    }

    fn opened(store: MemoryStore) -> Solve {
        let (kernel, exact, menu) = model();
        let (table, menu) = (Table::h08().with_drafts(), Menu::from_record(exact, menu).unwrap());
        let layer =
            CommandLayer::open_with_menu(kernel.clone(), table, Secret::fixed(SECRET), store, exact.clone(), menu)
                .unwrap();
        assert_eq!(layer.recovery(), None);
        Solve::over(layer)
    }

    fn over(mut layer: CommandLayer) -> Solve {
        workspace::install(&mut layer);
        layer.set_wall_clock(noon);
        let (effects, names) = (Effects::default(), Default::default());
        Solve {
            effects,
            names,
            layer,
            shell: Shell::new(Secret::fixed(SECRET), "shell"),
            frames: HeadlessFrames::new(),
        }
    }

    #[track_caller]
    fn run(&mut self, row: &str, args: Value) -> Status {
        let status = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert_eq!(status.code(), None, "{row}: {status:?}");
        status
    }

    fn commit(&mut self, moves: &[i64]) {
        self.preview(json::object([("draft", recipe(moves))]));
    }

    fn preview(&mut self, args: Value) {
        let Status::Running(id) = self.run("operation.preview", args) else { panic!("no preview") };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.run("operation.execute", json::object([("preview", number(id))]));
    }

    fn save(&mut self, name: &str, word: Value) {
        self.run("macro.save", json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]));
    }

    fn mark(&mut self, name: &str, again: bool) {
        let revision = self.layer.revision().to_json();
        let args = [("confirm", Value::Bool(again)), ("name", text(name)), ("revision", revision)];
        self.run("session.checkpoint.save", json::object(args));
    }

    fn select(&mut self, name: &str, version: u64) {
        self.run("macro.select", json::object([("macro", named(name, version))]));
    }

    fn protect(&mut self, orbits: &[i64]) {
        self.run("protection.orbit.set", json::object([("orbits", letters(orbits)), ("confirm", Value::Bool(true))]));
    }

    /// The turn of cap 0 by `item` of the pinned menu, whose binding the row takes as `field`.
    fn turn(&mut self, row: &str, field: &str, item: u64) {
        let args = turn_args(row, field, item, self.layer.revision().to_json());
        self.run(row, args);
    }

    fn cross(&mut self, row: &str) {
        let revision = self.layer.revision().to_json();
        self.run(row, json::object([("revision", revision)]));
    }

    /// A step of the layout, as a program's theme makes one.
    fn theme(&mut self, name: &str) {
        let Status::Running(job) = self.run("theme.select", json::object([("family", text(name))])) else {
            panic!("no job")
        };
        self.layer.take_program_job().unwrap();
        let record = c600_command::RecordValue { payload: text(name), provenance: "block".into() };
        let records = [("design/theme".to_owned(), record)].into_iter().collect();
        let output = c600_command::JobOutput { value: Value::Null, views: Vec::new(), records };
        self.layer.finish_program_job_with(job, Ok(output)).unwrap();
    }

    fn back(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).unwrap();
        self.run("session.undo", json::object([("hint", hint.to_json())]));
    }

    fn desk_back(&mut self) {
        let hint = self.layer.desk_hint(Direction::Undo).unwrap();
        self.run("desk.undo", json::object([("hint", hint.to_json())]));
    }

    /// The whole answer, as the export gives it for opening `o1`.
    #[track_caller]
    fn read(&mut self, request: &Value) -> Value {
        stamped(answer(&mut self.layer, beside(&self.effects, &self.names), &request.canonical()).unwrap(), "o1")
    }

    /// The answer once every effect in it is worked out.
    #[track_caller]
    fn settled(&mut self, request: &Value) -> Value {
        let (start, pending) = (Instant::now(), json::object([("pending", Value::Bool(true))]).canonical());
        loop {
            let answer = self.read(request);
            if !answer.canonical().contains(&pending[1..pending.len() - 1]) {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "an effect never came");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[track_caller]
    fn value(&mut self, request: &Value) -> Value {
        let answer = self.read(request);
        assert_eq!(get(&answer, "refused"), &Value::Null, "{}", answer.canonical());
        answer
    }

    #[track_caller]
    fn refused(&mut self, request: &Value, code: &str) {
        let answer = self.read(request);
        assert_eq!(get(&answer, "refused.code"), &text(code));
        assert!(!get(&answer, "refused.message").as_str().unwrap().is_empty());
        assert_eq!(get(&answer, "value"), &Value::Null, "a reading that failed has no value");
    }
}

/// A solve with each kind of thing that the readings tell: turns, an undone word, macros of both alphabets, a draft of
/// typed turns and a macro, and a macro that is chosen.
fn told() -> Solve {
    let mut solve = steps();
    solve.select("cycle", 2);
    solve
}

/// [`told`] as an earlier build wrote it.
fn told_before() -> Solve {
    let mut solve = steps().older();
    solve.select("cycle", 2);
    solve
}

fn steps() -> Solve {
    let mut solve = Solve::new();
    solve.commit(&[1]);
    solve.commit(&[2, 3, -4]);
    solve.save("cycle", recipe(&[3, -7, 12]));
    solve.save("cycle", recipe(&[3, -7, 12, 5]));
    solve.save("turns of the menu", json::object([("menu", list([letters(&[17, 12])]))]));
    let typed = json::object([("text", text("word[1, -2]"))]);
    solve.run("operation.phase.edit", json::object([("phase", text("Prepare")), ("word", typed)]));
    solve.run("macro.add", json::object([("phase", text("Core")), ("macro", named("cycle", 2))]));
    solve.preview(json::object([("draft", c600_command::solving::draft_ref())]));
    solve.commit(&[9, 10]);
    solve.back();
    solve
}

/// [`told`], whose draft was committed, with the same steps taken back into the draft.
fn drafted() -> Solve {
    let mut solve = told();
    solve.run("operation.phase.edit", taking_back());
    solve
}

fn taking_back() -> Value {
    json::object([("phase", text("Prepare")), ("word", c600_command::solving::draft_ref())])
}

/// The provenance of the themes of [`Solve::theme`], which no tool of the workspace made.
struct AnyBlock;

impl c600_command::Provenance for AnyBlock {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

/// A solve of an earlier build with each kind of entry that this harness can make, over more than one page of 50: its
/// start and a reset, a turn, typed words, macros, Jumble with a turn of it, a protected orbit and three undone entries;
/// and two steps of the layout, one of them undone.
fn lived() -> Solve {
    let mut solve = Solve::new();
    let session = json::object([("session", text("solve")), ("confirm", Value::Bool(true))]);
    solve.run("session.new", session.clone());
    solve.commit(&[1, 2]);
    solve.run("session.reset", session);
    for i in 0..40 {
        solve.commit(&[i + 1]);
    }
    solve.turn("twist.apply", "rotation", 1);
    let typed = json::object([("text", text("word[1, -2, 3]"))]);
    solve.run("operation.phase.edit", json::object([("phase", text("Core")), ("word", typed)]));
    solve.preview(json::object([("draft", c600_command::solving::draft_ref())]));
    solve.save("cycle", recipe(&[3, -7, 12]));
    let none = json::object([("text", text("word[]"))]);
    solve.run("operation.phase.edit", json::object([("phase", text("Core")), ("word", none)]));
    solve.run("macro.add", json::object([("phase", text("Core")), ("macro", named("cycle", 1))]));
    solve.preview(json::object([("draft", c600_command::solving::draft_ref())]));
    solve.cross("jumble.on");
    solve.turn("jumble.twist.menu", "letter", 1);
    solve.turn("jumble.twist.menu", "letter", 1);
    solve.cross("jumble.off");
    solve.protect(&[0]);
    for name in ["one", "two", "three"] {
        solve.save(name, recipe(&[5]));
    }
    let mut solve = solve.older();
    for _ in 0..3 {
        solve.back();
    }
    let overlay = c600_command::Overlay { module: "tools/design".into(), entry: "theme".into() };
    solve.layer.serve_row("theme.select", overlay).unwrap();
    solve.layer.set_provenance(Box::new(AnyBlock));
    solve.theme("dawn");
    solve.theme("dusk");
    let hint = solve.layer.layout_hint(Direction::Undo).unwrap();
    solve.run("layout.undo", json::object([("hint", hint.to_json())]));
    solve
}

/// A solve of an earlier build whose rollback stopped on its way: the protected set that it would let go was not
/// confirmed.
fn stopped() -> Solve {
    let mut solve = Solve::new();
    solve.commit(&[1, 2, 3]);
    solve.protect(&[0]);
    solve.protect(&[]);
    solve.save("note", recipe(&[5]));
    let mut solve = solve.older();
    let first = solve.value(&page("moves", 4, None));
    let back = solve.value(&action(&first, &number(1), "rollback"));
    solve.shell.invoke(&mut solve.layer, "session.rollback", get(&back, "value.args").clone()).unwrap();
    let rollback = solve.layer.rollback().unwrap();
    assert_eq!((rollback.landed, rollback.of), (2, 3));
    solve
}

/// What a reading must leave as it was: the revision, the position in both histories, the journal and its notes, the
/// epochs, the records, the jobs, the previews and the generation, which a token's or a lane's admission advances.
fn stood(solve: &Solve) -> String {
    let (layer, store) = (&solve.layer, solve.layer.store());
    let preview = layer.preview().map(|preview| preview.id);
    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{preview:?}\n{:?}\n{}\n{:?}",
        layer.position(),
        store.log,
        store.notes,
        store.handed,
        store.epochs,
        layer.records(),
        layer.live_jobs(),
        layer.generation(),
        layer.selected_macro(),
    )
}

/// The requests that `solve` answers, one for each reading and one for each action that an entry can have.
fn requests(solve: &mut Solve) -> Vec<Value> {
    let mut requests = vec![page("moves", 3, None), page("layout", 3, None), page("desk", 3, None), library(2, None)];
    requests.extend(["macro.selected", "draft.phases"].map(bare));
    requests.extend([completion(3, None), record(0)]);
    let of_moves = ["undo", "redo", "rollback", "partial", "copy", "preview", "save", "branch"];
    for (history, actions) in [("moves", &of_moves[..]), ("desk", &of_moves[..2])] {
        let first = solve.value(&page(history, 200, None));
        for entry in rows(&first, "value.entries") {
            for name in actions {
                requests.push(action(&first, get(entry, "entry"), name));
            }
        }
    }
    requests
}

/// No reading writes, starts, mints or moves anything, whatever it answers.
#[test]
fn a_reading_changes_nothing() {
    let mut solve = told();
    let before = stood(&solve);
    let requests = requests(&mut solve);
    assert!(requests.len() > 40);
    for request in &requests {
        solve.value(request);
        assert!(stood(&solve) == before, "{} changed the solve", request.canonical());
    }
    let stale = json::object([("read", text("macro.library")), ("limit", number(0))]);
    solve.refused(&stale, code::ARGUMENT_FORM);
    assert!(stood(&solve) == before);
}

/// Every answer names the opening, the session, the epoch and the revision that it is of, and the request that it answers.
/// After a turn it is another revision, and after a reopen another epoch.
#[test]
fn every_answer_names_the_solve_that_it_is_of() {
    let mut solve = told();
    let mut earlier = Vec::new();
    for request in requests(&mut solve) {
        let answer = solve.read(&request);
        assert_eq!(get(&answer, "request"), &request);
        assert_eq!(get(&answer, "read"), get(&request, "read"));
        assert_eq!(get(&answer, "opening"), &text("o1"));
        assert_eq!(get(&answer, "revision"), &solve.layer.revision().to_json());
        assert_eq!(get(&answer, "reading"), &solve.layer.reading());
        earlier.push(answer);
    }
    solve.commit(&[5]);
    let again =
        |solve: &mut Solve| [page("moves", 3, None), library(2, None), bare("draft.phases")].map(|r| solve.read(&r));
    for answer in again(&mut solve) {
        assert!(earlier.iter().all(|old| get(old, "revision") != get(&answer, "revision")));
        assert!(earlier.iter().all(|old| get(old, "reading") != get(&answer, "reading")));
    }
    let now = solve.layer.revision().epoch;
    for answer in again(&mut solve.reopened()) {
        assert_ne!(get(&answer, "revision.epoch"), &number(now));
    }
}

/// The pages of a list hold every row once, in order, whatever their size; a page that was asked for before an action, or
/// in the opening before, is refused in words and never goes on.
#[test]
fn pages_skip_and_repeat_nothing_and_go_on_over_no_change() {
    let mut solve = told();
    for i in 0..23 {
        solve.save(&format!("m{i:02}"), recipe(&[1 + i]));
    }
    type Next = fn(u64, Option<&Value>) -> Value;
    let lists: [(Next, &str, &str); 2] =
        [(|limit, after| page("moves", limit, after), "value.entries", "entry"), (library, "value.macros", "name")];
    for (request, at, key) in lists {
        let keys = |answer: &Value| rows(answer, at).iter().map(|row| get(row, key).clone()).collect::<Vec<_>>();
        let whole = solve.value(&request(200, None));
        assert_eq!(get(&whole, "value.next"), &Value::Null);
        let whole = keys(&whole);
        for limit in [1, 7, 24, whole.len() as u64] {
            let mut part = solve.value(&request(limit, None));
            let mut all = keys(&part);
            while get(&part, "value.next") != &Value::Null {
                part = solve.value(&request(limit, Some(&part)));
                assert!((1..=limit as usize).contains(&rows(&part, at).len()));
                all.extend(keys(&part));
            }
            assert_eq!(all, whole, "pages of {limit}");
        }
        let first = solve.value(&request(7, None));
        solve.refused(&request(0, None), code::ARGUMENT_FORM);
        solve.refused(&request(201, None), code::ARGUMENT_FORM);
        solve.reopened().refused(&request(7, Some(&first)), code::REVISION_CHANGED);
        solve.commit(&[8]);
        solve.refused(&request(7, Some(&first)), code::REVISION_CHANGED);
    }
    // A cursor that no page gave starts nowhere.
    let mut other = solve.value(&library(7, None));
    let Value::Object(fields) = &mut other else { unreachable!() };
    fields.insert("value".to_owned(), json::object([("next", text("macro/none"))]));
    solve.refused(&library(7, Some(&other)), code::REVISION_GONE);
}

/// A page of long names ends at its bytes, not at its limit, and the next one goes on behind it.
#[test]
fn a_page_of_the_library_is_bounded_in_bytes() {
    let mut solve = Solve::new();
    for i in 0..30 {
        solve.save(&format!("{i:02}{}", "\u{1f9e9}\"".repeat(500)), recipe(&[1 + i]));
    }
    let (mut count, mut pages, mut after) = (0, 0, None::<Value>);
    loop {
        let part = solve.value(&library(200, after.as_ref()));
        assert!(get(&part, "value").canonical().len() <= PAGE_BYTES);
        (count, pages) = (count + rows(&part, "value.macros").len(), pages + 1);
        if get(&part, "value.next") == &Value::Null {
            break;
        }
        after = Some(part);
    }
    assert!(count == 30 && pages > 2, "{count} macros in {pages} pages");
}

/// `[orbit, pieces, stickers]` as the kernel itself gives them for `moves`.
#[cfg(debug_assertions)]
fn effect_of(moves: &[i64]) -> Value {
    let kernel = &model().0;
    let effect = kernel.effect(&kernel.word(moves).unwrap()).unwrap();
    list(
        effect
            .support
            .iter()
            .map(|row| list([i64::from(row.orbit), row.pieces as i64, row.stickers as i64].map(Value::Int))),
    )
}

/// Never: a page of long macros makes a frame wait. It ends after so many turns, whatever `limit` says, skips none, and
/// waits for no effect; and a solve that closes does not wait for them either.
#[test]
fn a_page_of_long_macros_ends_early_and_waits_for_no_effect() {
    let mut solve = Solve::new();
    for i in 0..13 {
        let word: Vec<i64> = (0..10_000).map(|k| 1 + (i * 7 + k * 131) % 1_200).collect();
        solve.save(&format!("{i:02}"), recipe(&word));
    }
    let (mut names, mut pages, mut after) = (Vec::new(), 0, None::<Value>);
    loop {
        let part = solve.value(&library(200, after.as_ref()));
        let held = rows(&part, "value.macros");
        let turns: i64 = held.iter().map(|row| get(row, "word.length").as_i64().unwrap()).sum();
        assert!(turns <= PAGE_TURNS as i64, "{turns} turns on one page");
        for row in held {
            assert_eq!((get(row, "effect"), get(row, "pending")), (&Value::Null, &Value::Bool(true)));
            names.push(get(row, "name").as_str().unwrap().to_owned());
        }
        pages += 1;
        if get(&part, "value.next") == &Value::Null {
            break;
        }
        after = Some(part);
    }
    assert_eq!((names, pages), ((0..13).map(|i| format!("{i:02}")).collect(), 2));
    // Far more than one opening waits for: each of these takes about a hundred times as long as a frame.
    let kernel = Arc::clone(solve.layer.kernel());
    for i in 0..60 {
        let word: Vec<i64> = (0..100_000).map(|k| 1 + (i * 7 + k * 131) % 1_200).collect();
        assert_eq!(solve.effects.of(&kernel, &format!("long {i}"), &word), (Value::Null, true));
    }
    let start = Instant::now();
    drop(solve);
    assert!(start.elapsed() < Duration::from_secs(5), "the close waited for the effects: {:?}", start.elapsed());
}

/// Never: an effect is shown for other letters than the macro's: not that of the version before, and none for a damaged
/// macro whose digest names other letters, or for one of the twist menu.
#[cfg(debug_assertions)]
#[test]
fn an_effect_is_that_of_the_macros_own_turns() {
    use c600_command::RecordValue;
    let mut solve = Solve::new();
    solve.save("cycle", recipe(&[3, -7, 12]));
    let effects = |answer: &Value| -> Vec<(Value, Value)> {
        let row = |row: &Value| (get(row, "effect").clone(), get(row, "pending").clone());
        rows(answer, "value.macros").iter().map(row).collect()
    };
    let known = |moves: &[i64]| vec![(effect_of(moves), Value::Bool(false))];
    assert_eq!(effects(&solve.settled(&library(9, None))), known(&[3, -7, 12]));
    solve.save("cycle", recipe(&[5]));
    let first = effects(&solve.value(&library(9, None)));
    assert!(first == known(&[5]) || first == [(Value::Null, Value::Bool(true))], "{first:?}");
    assert_eq!(effects(&solve.settled(&library(9, None))), known(&[5]));
    solve.desk_back();
    assert_eq!(effects(&solve.value(&library(9, None))), known(&[3, -7, 12]), "one that is known is there at once");

    let held = solve.layer.record("macro/cycle").unwrap().clone();
    let mut fields = held.payload.as_object().unwrap().clone();
    fields.insert("letters".into(), letters(&[3, -7, 14]));
    let damaged = RecordValue { payload: Value::Object(fields), provenance: held.provenance };
    solve.layer.fault_replace_record("macro/cycle", damaged);
    solve.save("menu", json::object([("menu", list([letters(&[17, 12])]))]));
    let none = (Value::Null, Value::Bool(false));
    assert_eq!(effects(&solve.value(&library(9, None))), [none.clone(), none]);
}

/// The library says of each macro how it was saved, when, and with which tile and note, also in the next opening. A macro
/// without a note has none, and reads as before.
#[test]
fn the_library_says_where_each_macro_is_from() {
    let mut solve = Solve::new();
    solve.commit(&[1, 2]);
    solve.commit(&[3]);
    solve.save("typed", recipe(&[4]));
    let typed = json::object([("text", text("word[1, -2]"))]);
    solve.run("operation.phase.edit", json::object([("phase", text("Prepare")), ("word", typed)]));
    solve.save("phase", json::object([("record", text("solving/draft/prepare"))]));
    let entries = json::object([("first", number(1)), ("last", number(2))]);
    solve.save("run", json::object([("history", entries.clone())]));
    let tile = json::object([("colour", Value::Int(2)), ("lit", Value::Int(11))]);
    let metadata = json::object([("note", text("two turns")), ("tile", tile.clone())]);
    solve.run("macro.metadata.set", json::object([("macro", named("run", 1)), ("metadata", metadata)]));
    let told = |solve: &mut Solve| {
        let answer = solve.settled(&library(9, None));
        let field = |row: &Value, at: &str| get(row, at).clone();
        let row = |row: &Value| {
            ["name", "origin.kind", "origin.phase", "origin.entries", "origin.label", "saved", "tile", "note"]
                .map(|at| field(row, at))
        };
        rows(&answer, "value.macros").iter().map(row).collect::<Vec<_>>()
    };
    let (noon, none) = (text("2026-12-25T11:03:04Z"), Value::Null);
    let bare = |name: &str, kind: &str, phase: Value| {
        [text(name), text(kind), phase, none.clone(), none.clone(), noon.clone(), none.clone(), text("")]
    };
    let mut run = bare("run", "history", none.clone());
    (run[3], run[6], run[7]) = (entries, tile, text("two turns"));
    let expected = [bare("phase", "phase", text("Prepare")), run, bare("typed", "typed", none.clone())];
    assert_eq!(told(&mut solve), expected);
    assert_eq!(told(&mut solve.reopened()), expected);
    let word = [("read", text("macro.word")), ("macro", named("run", 1)), ("after", number(2)), ("limit", number(5))];
    let page = solve.value(&json::object(word.clone()));
    assert_eq!(rows(&page, "value.turns").len(), 1);
    solve.save("run", recipe(&[9]));
    solve.refused(&json::object(word), code::REVISION_CHANGED);
}

/// An action is asked for by the entry's stable number, never by its place in the list, and an entry that cannot do it says
/// why in the layer's word. A number that is no entry is refused.
#[test]
fn an_action_names_its_entry_and_says_why_it_cannot_be_done() {
    let mut solve = told();
    let first = solve.value(&page("moves", 200, None));
    let entries = rows(&first, "value.entries");
    let undone = entries.iter().find(|entry| get(entry, "state") == &text("undone")).unwrap();
    let redo = solve.value(&action(&first, get(undone, "entry"), "redo"));
    assert_eq!(get(&redo, "value.args.hint.target"), get(undone, "entry"));
    for entry in entries {
        for name in ["undo", "redo", "rollback", "partial"] {
            let told = solve.value(&action(&first, get(entry, "entry"), name));
            assert_eq!(get(&told, "value"), get(entry, &format!("actions.{name}")), "the page says the same");
            let unavailable = get(&told, "value").get("unavailable").and_then(Value::as_str);
            assert!(unavailable.is_none_or(|why| !why.is_empty()));
            assert!(unavailable.is_some() || get(&told, "value").get("row").is_some());
        }
    }
    solve.refused(&action(&first, &number(999), "undo"), code::REVISION_GONE);
}

/// Q5.3 of the owner's picks of 31 December 2026: a commit empties the draft and says how many turns it took from it. The
/// same steps come back in one row, which undoes nothing, and then the draft has no commit to tell of.
#[test]
fn a_committed_draft_is_empty_and_says_what_went() {
    let mut solve = told();
    let turns = |solve: &mut Solve| {
        let told = solve.value(&bare("draft.phases"));
        let phases: Vec<_> = rows(&told, "value.phases").iter().map(|phase| get(phase, "turns").clone()).collect();
        (get(&told, "value.committed").clone(), phases)
    };
    assert_eq!(turns(&mut solve), (number(6), vec![number(0); 3]));
    let (state, before) = (solve.layer.revision().state, solve.layer.position());
    solve.run("operation.phase.edit", taking_back());
    assert_eq!(turns(&mut solve), (Value::Null, vec![number(2), number(4), number(0)]));
    let now = solve.layer.position();
    assert_eq!((solve.layer.revision().state, now.moves.undo), (state, before.moves.undo));
    assert_eq!(now.desk.undo, before.desk.undo + 1, "it is a step of the desk and of nothing else");
}

/// A phase that is too long for an answer says so, and its turns are still counted; the other phases are whole.
#[test]
fn a_long_phase_is_told_as_long_and_not_as_empty() {
    let mut solve = Solve::new();
    let long: Vec<i64> = (0..20_000).map(|i| 1 + i % 1_200).collect();
    let phase = |name: &str, word: Value| json::object([("phase", text(name)), ("word", word)]);
    solve.run("operation.phase.edit", phase("Core", recipe(&long)));
    solve.run("operation.phase.edit", phase("Cleanup", recipe(&[4])));
    let told = solve.value(&bare("draft.phases"));
    assert!(told.canonical().len() < PAGE_BYTES);
    let [prepare, core, cleanup] = rows(&told, "value.phases") else { panic!("three phases") };
    assert_eq!([get(core, "parts"), get(core, "letters")], [&Value::Null; 2]);
    assert_eq!((get(core, "turns"), get(core, "notice")), (&number(20_000), &text(LONG_PHASE)));
    assert_eq!((get(cleanup, "letters"), get(cleanup, "notice")), (&letters(&[4]), &Value::Null));
    assert_eq!((get(prepare, "turns"), get(prepare, "parts")), (&number(0), &list([])));
}

fn completion(limit: u64, after: Option<&Value>) -> Value {
    let (after, at) = after
        .map_or((Value::Null, Value::Null), |page| (get(page, "value.next").clone(), get(page, "reading").clone()));
    json::object([("read", text("solve.completion")), ("limit", number(limit)), ("after", after), ("at", at)])
}

/// `solve.completion`: 35 orbits in their fixed order beside the centres, whose numbers add up; the pieces that are left
/// once each in the order of their numbers, over pages that stop at a change; and nothing where nothing is known.
#[test]
fn the_facts_name_their_head_and_the_pieces_come_in_number_order() {
    let mut solve = Solve::new();
    let home = solve.value(&completion(1, None));
    assert_eq!(get(&home, "value.facts.complete"), &Value::Bool(true));
    assert_eq!((rows(&home, "value.pieces").len(), get(&home, "value.next")), (0, &Value::Null));
    assert_eq!(get(&home, "value.solve.start"), &text("home"));
    solve.commit(&[1]);
    let facts = solve.value(&completion(0, None));
    assert_eq!(get(&facts, "revision"), &solve.layer.revision().to_json());
    let int = |value: &Value, at: &str| get(value, at).as_i64().unwrap();
    let left = int(&facts, "value.facts.left");
    let orbits = rows(&facts, "value.facts.orbits");
    assert!(orbits.iter().map(|row| int(row, "orbit")).eq(0..35));
    for row in orbits.iter().chain([get(&facts, "value.facts.centres")]) {
        let parts = ["home", "moved", "turned", "off_lattice"].map(|part| int(row, part));
        assert_eq!(parts.iter().sum::<i64>(), int(row, "pieces"));
        assert_eq!(get(row, "solved"), &Value::Bool(parts[1..] == [0, 0, 0]));
    }
    assert_eq!(orbits.iter().map(|row| int(row, "pieces") - int(row, "home")).sum::<i64>(), left);

    let (mut pieces, mut page) = (Vec::new(), solve.value(&completion(700, None)));
    loop {
        pieces.extend(rows(&page, "value.pieces").iter().map(|piece| int(piece, "piece")));
        if get(&page, "value.next") == &Value::Null {
            break;
        }
        page = solve.value(&completion(700, Some(&page)));
    }
    assert!(pieces.windows(2).all(|two| two[0] < two[1]));
    assert_eq!(pieces.len() as i64, left);
    let first = solve.value(&completion(1, None));
    solve.commit(&[2]);
    solve.refused(&completion(1, Some(&first)), code::REVISION_CHANGED);
    for bad in [completion(LEFT_LIMIT as u64 + 1, None), completion(1, Some(&home))] {
        solve.refused(&bad, code::ARGUMENT_FORM);
    }

    solve.layer.fault_replace_head(solve.layer.kernel().solved());
    let unknown = solve.value(&completion(5, None));
    assert_eq!((get(&unknown, "value.facts"), rows(&unknown, "value.pieces").len()), (&Value::Null, 0));
}

/// A request of another form is no reading.
#[test]
fn a_request_of_another_form_answers_no_reading() {
    let mut solve = Solve::new();
    let forms = [
        "",
        "[]",
        "{}",
        r#"{"read":7}"#,
        r#"{"read":"history"}"#,
        r#"{"read":"draft.phases","limit":1}"#,
        r#"{"read":"solve.roles","orbit":3}"#,
        r#"{"read":"input.route","phase":"Core"}"#,
    ];
    for request in forms {
        assert_eq!(
            answer(&mut solve.layer, beside(&solve.effects, &solve.names), request).unwrap_err().0,
            M6H_E_INVALID_ARGUMENT,
            "{request}"
        );
    }
}

fn record(solve: u64) -> Value {
    json::object([("read", text("solve.record")), ("solve", number(solve))])
}

/// A solve that is finished by two steps, with words on both and on itself.
fn finished() -> Solve {
    let mut solve = Solve::new();
    solve.commit(&[1, 2]);
    solve.save("back", recipe(&[-2]));
    solve.run("macro.add", json::object([("phase", text("Core")), ("macro", named("back", 1))]));
    solve.preview(json::object([("draft", c600_command::solving::draft_ref())]));
    solve.commit(&[-1]);
    for (entry, words) in [(Value::Null, "Two turns there,\ntwo back."), (number(5), "All of it.")] {
        let of = json::object([("solve", number(0)), ("entry", entry)]);
        solve.run("solve.record.note", json::object([("record", of), ("text", text(words))]));
    }
    solve
}

/// `solve.record`: the layer's own record, whole; a solve that never was has none.
#[test]
fn a_record_is_that_of_the_solve_it_names() {
    let mut solve = finished();
    let read = solve.value(&record(0));
    assert_eq!(get(&read, "value"), &solve.layer.solve_record(0).unwrap());
    assert_eq!(get(&read, "value.words.text"), &text("Two turns there,\ntwo back."));
    let steps = rows(&read, "value.finished");
    assert_eq!((steps.len(), get(&steps[0], "entry"), rows(&steps[0], "orbits").len()), (1, &number(5), 35));
    assert_eq!(get(&steps[0], "words.text"), &text("All of it."));
    solve.refused(&record(3), c600_command::code::REVISION_GONE);
    let mut other = record(0).as_object().unwrap().clone();
    other.insert("entry".to_owned(), Value::Null);
    solve.refused(&Value::Object(other), c600_command::code::ARGUMENT_FORM);
    solve.refused(&bare("solve.record"), c600_command::code::ARGUMENT_FORM);
}

fn checkpoints(limit: u64, after: Value) -> Value {
    json::object([("read", text("checkpoints")), ("limit", number(limit)), ("after", after)])
}

/// The marks come in pages, the newest first, each with its return or with why there is none.
#[test]
fn the_marks_say_where_a_return_leads_and_why_there_is_none() {
    let mut solve = Solve::new();
    solve.commit(&[3, 5]);
    ["one", "two", "three"].iter().for_each(|name| solve.mark(name, false));
    let first = solve.value(&checkpoints(2, Value::Null));
    let names =
        |page: &Value| rows(page, "value.marks").iter().map(|mark| get(mark, "name").clone()).collect::<Vec<_>>();
    assert_eq!(names(&first), [text("three"), text("two")]);
    let here = get(&rows(&first, "value.marks")[0], "return.unavailable").as_str().unwrap().to_owned();
    assert_eq!(here, "The puzzle stands as it did at this mark.");
    solve.commit(&[7]);
    let rest = solve.value(&checkpoints(2, get(&first, "value.next").clone()));
    assert_eq!((names(&rest), get(&rest, "value.next")), (vec![text("one")], &Value::Null));
    let mark = &rows(&rest, "value.marks")[0];
    assert_eq!((get(mark, "entry"), get(mark, "return.turns")), (&number(1), &number(1)));
    solve.protect(&[4]);
    let page = solve.value(&checkpoints(1, Value::Null));
    let locked = get(&rows(&page, "value.marks")[0], "return.unavailable").as_str().unwrap().to_owned();
    assert_eq!(locked, "The return would change locked orbits: 4.");
    for (limit, after) in [(0, Value::Null), (PAGE_LIMIT as u64 + 1, Value::Null), (1, text("one"))] {
        solve.refused(&checkpoints(limit, after), c600_command::code::ARGUMENT_FORM);
    }
    solve.refused(&bare("checkpoints"), c600_command::code::ARGUMENT_FORM);
}

/// `solve.goals`: the layer's own rows, whose reference the rows of a goal take, and whose `undo` a rollback goes to.
#[test]
fn the_goals_give_what_their_rows_take() {
    let mut solve = Solve::new();
    assert_eq!(get(&solve.value(&bare("solve.goals")), "value"), &json::parse(br#"{"goals":[]}"#).unwrap());
    solve.commit(&[1]);
    solve.run("solve.goal.begin", json::object([("name", text("ring")), ("done", text("when it is closed"))]));
    solve.commit(&[2, 3]);
    let goal = |solve: &mut Solve| rows(&solve.value(&bare("solve.goals")), "value.goals")[0].clone();
    let first = goal(&mut solve);
    assert_eq!((get(&first, "name"), get(&first, "done")), (&text("ring"), &text("when it is closed")));
    assert_eq!((get(&first, "from"), get(&first, "to"), get(&first, "undo")), (&number(1), &Value::Null, &number(1)));
    let named = json::object([("goal", get(&first, "goal").clone()), ("name", text("outer ring"))]);
    solve.run("solve.goal.name", named);
    let now = goal(&mut solve);
    solve.run("solve.goal.end", json::object([("goal", get(&now, "goal").clone())]));
    let target = get(&goal(&mut solve), "undo").as_i64().unwrap() as u64;
    let hint = solve.layer.rollback_hint(target).unwrap();
    solve.run("session.rollback", json::object([("hint", hint.to_json())]));
    let back = goal(&mut solve);
    assert_eq!(
        (get(&back, "undo"), get(&back, "to"), get(&rows(&back, "on")[0], "turns")),
        (&Value::Null, &number(4), &number(2))
    );
    let more = json::object([("read", text("solve.goals")), ("limit", number(1))]);
    solve.refused(&more, c600_command::code::ARGUMENT_FORM);
}

/// `solve.tree`: a page and its cursor as every list here has them, and what a way says before the solver goes it.
#[test]
fn the_tree_is_read_in_pages_and_says_how_far_a_step_is() {
    let mut solve = Solve::new();
    solve.commit(&[1, 2]);
    solve.commit(&[3]);
    solve.run("session.branch.open", json::object([("at", number(1)), ("name", text("other corner"))]));
    solve.commit(&[4, 5]);
    let page = |from: Value, limit: u64, at: Value| {
        json::object([("read", text("solve.tree")), ("from", from), ("limit", number(limit)), ("at", at)])
    };
    let first = solve.value(&page(Value::Null, 1, Value::Null));
    assert_eq!(rows(&first, "value.lines").len(), 1);
    let more = page(get(&first, "value.next").clone(), 9, get(&first, "reading").clone());
    let next = solve.value(&more);
    let line = &rows(&next, "value.lines")[0];
    assert_eq!(
        (get(line, "name"), get(line, "leaves.after"), get(line, "turns")),
        (&text("other corner"), &number(1), &number(2))
    );
    assert_eq!(get(&next, "value.next"), &Value::Null);
    let way = json::object([("read", text("solve.tree")), ("way", number(2))]);
    let told = solve.value(&way);
    let known = [("back", 1), ("forward", 1), ("turns", 3), ("crossings", 0)];
    assert!(known.iter().all(|(name, n)| get(&told, &format!("value.{name}")) == &number(*n)), "{}", told.canonical());
    assert_eq!(get(&told, "value.possible"), &Value::Bool(true));
    assert_eq!(rows(&solve.value(&bare("solve.tree")), "value.lines").len(), 2);
    for wrong in [
        page(Value::Null, 0, Value::Null),
        page(get(&first, "value.next").clone(), 1, Value::Null),
        page(Value::Null, 1, get(&first, "reading").clone()),
        json::object([("read", text("solve.tree")), ("way", number(2)), ("limit", number(1))]),
    ] {
        solve.refused(&wrong, c600_command::code::ARGUMENT_FORM);
    }
    solve.commit(&[6]);
    solve.refused(&more, c600_command::code::REVISION_CHANGED);
}

/// `tests/data/solve-readings.json` is what this module answers now, but for the epoch, which is random: 7 stands for it.
/// Run with `C600_WRITE_READINGS=1` to write it anew, and run LookLab's tests on it then.
#[cfg(debug_assertions)]
#[test]
fn the_tracked_answers_are_this_modules() {
    use c600_command::RecordValue;
    // The window shows the solves of earlier builds too, and their list has every kind of entry: most answers are of
    // one.
    let mut solve = told_before();
    let mut cases: Vec<String> = Vec::new();
    // A solve that was opened again has another opening and another epoch: `o2` and 8.
    let mut openings = |solve: &mut Solve, (opening, stands): (&str, u64), name: &str, request: &Value| -> Value {
        let (revision, moves) = (solve.layer.revision(), solve.layer.position().moves);
        let (epoch, revision) = (revision.epoch, revision.to_json());
        // The effects are worked out first, so that the kept answers have them.
        solve.settled(request);
        let answer = stamped(
            answer(&mut solve.layer, beside(&solve.effects, &solve.names), &request.canonical()).unwrap(),
            opening,
        );
        let steps = json::object([("cursor", number(moves.undo)), ("length", number(moves.undo + moves.redo))]);
        let case = json::object([
            ("name", text(name)),
            ("request", request.clone()),
            ("revision", revision),
            ("moves", steps),
            ("answer", answer.clone()),
        ]);
        // The names of the shell's commands hold the epoch too.
        cases.push(
            ["\"epoch\":", "\"shell/"]
                .iter()
                .fold(case.canonical(), |case, of| case.replace(&format!("{of}{epoch}"), &format!("{of}{stands}"))),
        );
        answer
    };
    let mut case = |solve: &mut Solve, name: &str, request: &Value| openings(solve, ("o1", 7), name, request);
    let first = case(&mut solve, "history first", &page("moves", 4, None));
    let next = case(&mut solve, "history next", &page("moves", 4, Some(&first)));
    case(&mut solve, "history last", &page("moves", 4, Some(&next)));
    case(&mut solve, "history layout", &page("layout", 4, None));
    let entry = |at: usize| get(&rows(&first, "value.entries")[at], "entry").clone();
    case(&mut solve, "action redo", &action(&first, &entry(0), "redo"));
    case(&mut solve, "action undo", &action(&first, &entry(1), "undo"));
    case(&mut solve, "action copy", &action(&first, &entry(1), "copy"));
    case(&mut solve, "action preview", &action(&first, &entry(1), "preview"));
    case(&mut solve, "action save", &action(&first, &entry(1), "save"));
    case(&mut solve, "selected", &bare("macro.selected"));
    // The commit that emptied the draft is known in its own opening only.
    case(&mut told(), "phases committed", &bare("draft.phases"));
    let mut drafted = drafted();
    case(&mut drafted, "phases", &bare("draft.phases"));
    case(&mut solve, "completion", &completion(2, None));
    let names = ["O30.C1.bad", "@O30.C1.bad", "C3", "C1.bad", "O30.C1.zzz"];
    for (name, what) in ["find piece", "find place", "find cell", "find short", "find none"].into_iter().zip(names) {
        case(&mut solve, name, &find::asked(what));
    }

    let good = solve.layer.record("macro/cycle").unwrap().clone();
    let with = |field: &str, value: Value| {
        let mut fields = good.payload.as_object().unwrap().clone();
        fields.insert(field.to_owned(), value);
        RecordValue { payload: Value::Object(fields), provenance: good.provenance.clone() }
    };
    let old = ["relation", "trace", "word"].map(|key| (key, text("word-key/0")));
    solve.layer.fault_replace_record("macro/damaged", with("letters", letters(&[1])));
    solve.layer.fault_replace_record("macro/old", with("keys", json::object(old)));
    let part = case(&mut solve, "library first", &library(3, None));
    case(&mut solve, "library next", &library(3, Some(&part)));

    // The macro that the draft and the choice name is another one now.
    solve.save("cycle", recipe(&[1]));
    case(&mut solve, "selected changed", &bare("macro.selected"));
    drafted.save("cycle", recipe(&[1]));
    case(&mut drafted, "phases changed", &bare("draft.phases"));
    case(&mut solve, "history stale", &page("moves", 4, Some(&first)));
    case(&mut solve, "action stale", &action(&first, &entry(1), "undo"));
    let mut before = solve.older();
    let changed = case(&mut before, "changed first", &page("moves", 4, None));
    let changed = case(&mut before, "changed next", &page("moves", 4, Some(&changed)));
    case(&mut before, "changed last", &page("moves", 4, Some(&changed)));
    case(&mut solve, "library stale", &library(3, Some(&part)));
    let mut fresh = Solve::new();
    for (name, request) in [
        ("history empty", page("moves", 4, None)),
        ("library empty", library(3, None)),
        ("selected none", bare("macro.selected")),
        ("phases empty", bare("draft.phases")),
    ] {
        case(&mut fresh, name, &request);
    }
    fresh.cross("jumble.on");
    let off = fresh.jumbled(|pose| pose.is_none());
    let off = fresh.name(off);
    case(&mut fresh, "find off the lattice", &find::asked(&off));

    // A preview that is computed changes no revision, and yet it ends the reading of the pages before it.
    let mut solve = told_before();
    let first = solve.value(&page("moves", 4, None));
    solve.run("operation.preview", json::object([("draft", recipe(&[4]))]));
    assert_eq!(solve.layer.run_jobs(), 1);
    case(&mut solve, "moved stale", &page("moves", 4, Some(&first)));
    case(&mut solve, "moved action stale", &action(&first, &number(8), "undo"));
    let first = case(&mut solve, "moved first", &page("moves", 4, None));
    case(&mut solve, "moved next", &page("moves", 4, Some(&first)));
    case(&mut solve, "moved undo", &action(&first, &number(8), "undo"));

    let mut solve = stopped();
    let first = case(&mut solve, "stopped first", &page("moves", 4, None));
    case(&mut solve, "stopped resume", &action(&first, &number(1), "rollback"));

    let mut solve = lived();
    let first = case(&mut solve, "lived first", &page("moves", 50, None));
    case(&mut solve, "lived next", &page("moves", 50, Some(&first)));
    let head = get(&first, "value.head.entry").clone();
    let newest = get(&rows(&first, "value.entries")[0], "entry").clone();
    case(&mut solve, "lived undo", &action(&first, &head, "undo"));
    case(&mut solve, "lived start", &action(&first, &number(0), "rollback"));
    case(&mut solve, "lived forward", &action(&first, &newest, "rollback"));
    let layout = case(&mut solve, "lived layout", &page("layout", 50, None));
    case(&mut solve, "lived layout undo", &action(&layout, get(&layout, "value.head.entry"), "undo"));

    // Cleanup made from Prepare: the macro in it stands inverted.
    let mut solve = self::drafted();
    solve.run("macro.add", json::object([("phase", text("Prepare")), ("macro", named("cycle", 2))]));
    let draft = json::object([("draft", c600_command::solving::draft_ref())]);
    solve.run("operation.cleanup.from_prepare", draft);
    case(&mut solve, "phases inverted", &bare("draft.phases"));

    case(&mut finished(), "record", &record(0));

    let mut solve = Solve::new();
    solve.commit(&[3, 5]);
    solve.mark("first try", false);
    solve.commit(&[7]);
    solve.mark("before Jumble", false);
    solve.commit(&[9, 11]);
    solve.mark("first try", true);
    solve.commit(&[13]);
    case(&mut solve, "marks", &checkpoints(PAGE_LIMIT as u64, Value::Null));
    case(&mut solve, "marks page", &page("moves", 4, None));
    solve.protect(&[4]);
    case(&mut solve, "marks locked", &checkpoints(PAGE_LIMIT as u64, Value::Null));

    let mut solve = told_before().reopened();
    openings(&mut solve, ("o2", 8), "opened first", &page("moves", 4, None));
    let mut rec_solve = Solve::new();
    rec_solve.layer.set_recorder(Box::new(c600_command::MemoryRecorder::new())).unwrap();
    rec_solve.run("recording.start", json::object([("name", text("r1"))]));
    rec_solve.turn("twist.apply", "rotation", 2);
    rec_solve.turn("twist.apply", "rotation", 3);
    rec_solve.turn("twist.apply", "rotation", 5);
    rec_solve.run("recording.stop", json::object([("recording", text("r1"))]));
    rec_solve.run("recording.convert", json::object([("recording", text("r1")), ("target", text("draft"))]));
    openings(&mut rec_solve, ("o1", 7), "phases recording", &bare("draft.phases"));

    // A solve of this build: the moves hold commits alone, and the desk's steps stand in a history of their own.
    let mut solve = told();
    solve.desk_back();
    openings(&mut solve, ("o1", 7), "today moves", &page("moves", 4, None));
    let desk = openings(&mut solve, ("o1", 7), "today desk", &page("desk", 4, None));
    openings(&mut solve, ("o1", 7), "today desk next", &page("desk", 4, Some(&desk)));
    openings(&mut solve, ("o1", 7), "today desk undo", &action(&desk, get(&desk, "value.head.entry"), "undo"));
    let undone = get(&rows(&desk, "value.entries")[0], "entry").clone();
    openings(&mut solve, ("o1", 7), "today desk redo", &action(&desk, &undone, "redo"));
    let cases = cases.join(",\n");
    let made = format!("{{\"format\":\"magic600-solve-readings/1\",\"cases\":[\n{cases}\n]}}\n");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/solve-readings.json");
    if std::env::var_os("C600_WRITE_READINGS").is_some() {
        std::fs::write(&path, &made).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    let differs = kept.lines().zip(made.lines()).find(|(kept, made)| kept != made);
    assert!(kept == made, "{} is not what the host answers now: {differs:?}", path.display());
}

/// `draft.phases` carries the running capture, stopped recordings and converted recording drafts across restarts,
/// hides a stale draft after re-recording under the same name, and lets `macro.save` keep the recording's origin.
#[test]
fn a_recording_and_its_draft_are_read_with_the_phases() {
    let mut solve = Solve::new();
    let recorder = c600_command::MemoryRecorder::new();
    solve.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    solve.run("recording.start", json::object([("name", text("r1"))]));
    solve.turn("twist.apply", "rotation", 2);
    solve.turn("twist.apply", "rotation", 3);
    let running = solve.value(&bare("draft.phases"));
    assert_eq!(get(&running, "value.recordings.capturing.name"), &text("r1"));
    assert_eq!(get(&running, "value.recordings.capturing.steps"), &number(2));
    solve.turn("twist.apply", "rotation", 5);
    solve.run("recording.stop", json::object([("recording", text("r1"))]));
    let stopped = solve.value(&bare("draft.phases"));
    assert_eq!(get(&stopped, "value.recordings.capturing"), &Value::Null);
    let [item] = rows(&stopped, "value.recordings.items") else { panic!("one stopped recording") };
    assert_eq!((get(item, "name"), get(item, "steps"), get(item, "draft")), (&text("r1"), &number(3), &Value::Null));

    // Stopped but not converted survives a restart.
    let mut restarted = solve.reopened();
    restarted.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    let again = restarted.value(&bare("draft.phases"));
    let [item] = rows(&again, "value.recordings.items") else { panic!("recording lost after restart") };
    assert_eq!((get(item, "name"), get(item, "steps"), get(item, "draft")), (&text("r1"), &number(3), &Value::Null));

    // Convert writes draft/recording/r1; reading exposes its record, digest, turns and letters across a restart.
    restarted.run("recording.convert", json::object([("recording", text("r1")), ("target", text("draft"))]));
    let converted = restarted.value(&bare("draft.phases"));
    let [item] = rows(&converted, "value.recordings.items") else { panic!("one converted recording") };
    assert_eq!(get(item, "draft.record"), &text("draft/recording/r1"));
    let recorded_letters = rows(item, "draft.letters").to_vec();
    assert!(!recorded_letters.is_empty());
    assert_eq!(get(item, "draft.turns"), &number(recorded_letters.len() as u64));
    let digest = get(item, "draft.digest").clone();

    let mut third = restarted.reopened();
    third.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    let after_restart = third.value(&bare("draft.phases"));
    let [item] = rows(&after_restart, "value.recordings.items") else { panic!("draft lost after restart") };
    assert_eq!((get(item, "draft.record"), get(item, "draft.digest")), (&text("draft/recording/r1"), &digest));

    // Saving from draft/recording/r1 keeps origin.kind == "recorded" and the exact recorded letters.
    third.save("mine", json::object([("record", text("draft/recording/r1"))]));
    let lib = third.settled(&library(9, None));
    let [saved] = rows(&lib, "value.macros") else { panic!("one saved macro") };
    assert_eq!(get(saved, "origin.kind"), &text("recorded"));
    assert_eq!(get(saved, "word.length"), &number(recorded_letters.len() as u64));

    // Another stretch of the name r1 takes the name, and the draft made from the older one is not shown as its own. The older
    // one is in the history as before and goes by its number.
    third.run("recording.start", json::object([("name", text("r1"))]));
    third.turn("twist.apply", "rotation", 1);
    third.run("recording.stop", json::object([("recording", text("r1"))]));
    let rerecorded = third.value(&bare("draft.phases"));
    let [item, older] = rows(&rerecorded, "value.recordings.items") else { panic!("both stretches") };
    assert_eq!((get(item, "name"), get(item, "steps"), get(item, "draft")), (&text("r1"), &number(1), &Value::Null));
    assert_eq!((get(older, "steps"), get(older, "draft")), (&number(3), &Value::Null));
    assert!(get(older, "name").as_str().unwrap().starts_with("stretch/"), "{}", older.canonical());
}

/// One page of a history of 10,000 actions, and the library of 1,000 macros, as the frame thread reads them.
#[test]
#[ignore = "long lists, measured by hand"]
fn measured_pages() {
    let mut solve = Solve::new();
    for i in 0..10_000 {
        solve.commit(&[1 + i % 1_200]);
    }
    let time = |solve: &mut Solve, name: &str, request: &Value| {
        let mut taken: Vec<Duration> = Vec::new();
        let mut told = (Value::Null, 0);
        for _ in 0..9 {
            let start = Instant::now();
            let answer = answer(&mut solve.layer, beside(&solve.effects, &solve.names), &request.canonical()).unwrap();
            let bytes = answer.canonical().len();
            taken.push(start.elapsed());
            told = (answer, bytes);
        }
        taken.sort();
        let count = ["value.entries", "value.macros"].iter().find_map(|at| {
            at.split('.').try_fold(&told.0, |value, key| value.get(key))?.as_array().map(<[Value]>::len)
        });
        println!("{name}: {count:?} rows, {} bytes, median {:?}, longest {:?}", told.1, taken[4], taken[8]);
        told.0
    };
    for limit in [50, 200] {
        let mut part = time(&mut solve, &format!("history, first {limit}"), &page("moves", limit, None));
        for _ in 0..(5_000 / limit) {
            part = solve.value(&page("moves", limit, Some(&part)));
        }
        time(&mut solve, &format!("history, middle {limit}"), &page("moves", limit, Some(&part)));
    }
    for (kind, length) in [("short", 24), ("long", 1_000)] {
        for i in 0..1_000 {
            let word: Vec<i64> = (0..length).map(|k| 1 + (i * 7 + k * 131) % 1_200).collect();
            solve.save(&format!("m{i:04}"), recipe(&word));
        }
        for limit in [50, 200] {
            let part = time(&mut solve, &format!("library {kind}, first {limit}"), &library(limit, None));
            time(&mut solve, &format!("library {kind}, second {limit}"), &library(limit, Some(&part)));
        }
        let start = Instant::now();
        assert_eq!(solve.layer.macro_library().len(), 1_000);
        println!("library {kind}, all 1,000 macros at once: {:?}", start.elapsed());
    }
}
