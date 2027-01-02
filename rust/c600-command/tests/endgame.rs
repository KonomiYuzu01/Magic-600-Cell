//! K2 P6.26: the four constructions of the last buffer (`endgame.choices`, `.check`, `.configure`), for the values that the
//! solver names. Each case that must never happen is a test of its own.
//!
//! The oracle is 0.4's library: `data/endgame-0.4.json` holds what it answers, as `data/record_endgame.py` recorded it
//! once. Source fixtures and the full kernel; no Windows evidence.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::layer::endgame::{Family, CHECK, CHOICES, CONFIGURE, FRAMES, LETTERS};
use c600_command::{
    code, Caller, CancelReason, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames, Invocation,
    Kind, MemoryStore, Overlay, Provenance, Receipt, RecordValue, Secret, Shell, Status, Table, Transaction,
    TransactionKind, JUMBLE_ON_ROW, RECORD_ROW,
};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ORBITS};

const SECRET: [u8; 32] = [7; 32];
/// An orbit whose group has 10 elements, and short stars.
const O6: usize = 6;
/// The orbit with the largest group, 60 elements, and the longest words.
const O34: usize = 34;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

// ----- what 0.4 answers -----

fn recorded() -> &'static Value {
    static RECORDED: OnceLock<Value> = OnceLock::new();
    RECORDED.get_or_init(|| {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/endgame-0.4.json");
        json::parse(&std::fs::read(file).unwrap()).unwrap()
    })
}

fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

fn items(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn int(value: &Value) -> i64 {
    value.as_i64().unwrap()
}

fn orbit(number: usize) -> &'static Value {
    &items(at(recorded(), "orbits"))[number]
}

/// The recorded constructions of `family` in an orbit.
fn rows(of: usize, family: &str) -> Vec<&'static Value> {
    items(at(orbit(of), "rows")).iter().filter(|row| at(row, "family").as_str() == Some(family)).collect()
}

// ----- arguments -----

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn choices(family: &str, position: i64) -> Value {
    json::object([("family", text(family)), ("position", Value::Int(position))])
}

fn named(row: &Value) -> Value {
    json::object(["family", "parameters"].map(|name| (name, at(row, name).clone())))
}

/// `row`'s arguments with the value `name` in place of its own, or without it.
fn with(row: &Value, name: &str, value: Option<Value>) -> Value {
    let Value::Object(mut args) = named(row) else { unreachable!() };
    let Some(Value::Object(parameters)) = args.get_mut("parameters") else { unreachable!() };
    match value {
        Some(value) => _ = parameters.insert(name.into(), value),
        None => _ = parameters.remove(name),
    }
    Value::Object(args)
}

fn x_of(row: &Value) -> i64 {
    int(at(at(row, "parameters"), "x"))
}

fn page(args: &Value, limit: i64, after: i64) -> Value {
    let Value::Object(mut args) = args.clone() else { unreachable!() };
    args.extend([("limit".to_owned(), Value::Int(limit)), ("after".to_owned(), Value::Int(after))]);
    Value::Object(args)
}

// ----- the session -----

struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture() -> Fixture {
    let kernel = kernel();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel, table, Secret::fixed(SECRET), store, "solve", start, protected);
    layer.set_provenance(Box::new(Reader));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn open(store: MemoryStore) -> CommandLayer {
    CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap()
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `endgame.check` and lets it run: the answer, which the receipt names.
    fn checked(&mut self, args: Value) -> Value {
        let press = self.call(CHECK, args);
        let Status::Running(job) = press.status else { panic!("{:?}", press.status) };
        self.layer.run_jobs();
        let answer = self.layer.endgame_checked(job).expect("the newest check").clone();
        let Status::Completed(Completion { kind: CompletionKind::Query, result: Some(result), .. }) =
            self.settled(&press)
        else {
            panic!("{:?}", self.settled(&press))
        };
        assert_eq!((result.job, result.digest), (Some(job), c600_command::digest(&answer)));
        answer
    }

    fn settled(&self, press: &Receipt) -> Status {
        self.layer.outcome(&press.command, &press.request).unwrap().status
    }

    /// What may not change by a question: the revision, the records and the journal.
    fn stands(&self) -> (String, usize, usize) {
        (self.layer.revision().to_json().canonical(), self.layer.records().len(), self.layer.store().log.len())
    }

    /// Refused beforehand and at the press with the same code, and nothing is written and no job waits.
    fn refused(&mut self, row: &str, args: Value, expected: &str) {
        let before = self.stands();
        assert_eq!(self.layer.availability_for(row, &args).unwrap_err().code, expected, "{row} {}", args.canonical());
        let answer = self.call(row, args);
        assert_eq!(answer.status.code(), Some(expected), "{row}: {:?}", answer.status);
        assert_eq!((self.stands(), self.layer.live_jobs().len()), (before, 0));
    }

    fn kept(&mut self, args: Value) {
        let (answer, log) = (self.call(CONFIGURE, args), self.layer.store().log.len());
        assert!(
            matches!(answer.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{:?}",
            answer.status
        );
        assert!(log > 0 && self.layer.preview().is_none() && self.layer.live_jobs().is_empty());
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let answer = self.call(row, json::object([("hint", hint.to_json())]));
        assert_eq!(answer.status.code(), None, "{row}: {:?}", answer.status);
    }

    /// Previews the stars of a check's answer, as the window does, and gives the number of the preview.
    fn previewed(&mut self, answer: &Value) -> u64 {
        let draft = json::object([("recipe", at(answer, "recipe").clone())]);
        let Status::Running(id) = self.call("operation.preview", json::object([("draft", draft)])).status else {
            panic!("no preview")
        };
        self.layer.run_jobs();
        id
    }

    fn executed(&mut self, answer: &Value) {
        let id = self.previewed(answer);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let done = self.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
    }

    /// Opens the journal with its last action changed by `change`, which no session wrote. It must stop there.
    fn forged(&self, change: impl FnOnce(&mut Transaction)) -> Error {
        let mut store = self.layer.store().clone();
        change(store.log.last_mut().unwrap());
        open(store).recovery().expect("a forged action is not admitted").clone()
    }
}

// ----- the same answers as 0.4 -----

/// Whether `answer` is what 0.4 recorded as `row` of orbit `of`.
fn agrees(answer: &Value, of: usize, row: &Value) {
    let what = format!("O{of} {}", named(row).canonical());
    for name in ["family", "parameters", "result", "turns", "net_sha256"] {
        assert_eq!(at(answer, name), at(row, name), "{what}: {name}");
    }
    let stars = items(at(answer, "recipe")).iter().map(|star| {
        assert_eq!((at(star, "kind").as_str(), int(at(star, "orbit"))), (Some("star"), of as i64), "{what}");
        Value::Array(vec![at(star, "node").clone(), at(star, "sign").clone()])
    });
    assert_eq!(&Value::Array(stars.collect()), at(row, "stars"), "{what}");
    let counts = |row: &Value| Value::Array(["orbit", "stickers", "pieces"].map(|name| at(row, name).clone()).into());
    let support = items(at(answer, "support")).iter().map(counts).collect();
    assert_eq!(&Value::Array(support), at(row, "support"), "{what}");
    let collateral = items(at(answer, "collateral")).iter().map(|row| at(row, "orbit").clone()).collect();
    assert_eq!(&Value::Array(collateral), at(row, "collateral"), "{what}");
    assert_eq!(Some(&*c600_command::digest(at(answer, "pairs"))), at(row, "pairs_sha256").as_str(), "{what}");
    let checks = at(answer, "checks");
    assert_eq!(at(checks, "places_kept"), at(row, "places_kept"), "{what}");
    assert_eq!(at(checks, "nothing_moves"), at(row, "nothing_moves"), "{what}");
    assert_eq!(at(checks, "effect"), &Value::Bool(true), "{what}");
    assert_eq!(at(answer, "buffers"), at(orbit(of), "buffers"), "{what}");
}

/// Never: a construction is another one than 0.4's for the same values. All four families in all 35 orbits, with every
/// element at one position, and for `final-b` every result that there is: the stars, the turns, the whole effect by its
/// digest and by orbit, and where each sticker of the orbit goes.
#[test]
fn every_recorded_construction_is_the_same() {
    let mut f = fixture();
    assert_eq!(at(recorded(), "model").as_str(), Some(&*kernel().identity().model_id));
    let mut count = 0;
    for of in 0..ORBITS {
        for row in items(at(orbit(of), "rows")) {
            agrees(&f.checked(named(row)), of, row);
            count += 1;
        }
    }
    assert_eq!(count, 452);
    assert!(Family::ALL.iter().all(|family| (0..ORBITS).all(|of| !rows(of, family.name()).is_empty())));
}

/// Never: the stickers of a position have another order than in 0.4, so that one list of numbers means two turnings. The
/// order at every position of every orbit has 0.4's digest, and each position has every element of the group once.
#[test]
fn the_order_of_the_stickers_is_that_of_0_4() {
    let kernel = kernel();
    assert_eq!(at(recorded(), "frames").as_str(), Some(FRAMES));
    let (layer, places) = (fixture().layer, kernel.slot_positions());
    for of in 0..ORBITS {
        let mut frames: BTreeMap<i64, Vec<i32>> = BTreeMap::new();
        let mut elements: BTreeMap<i64, BTreeSet<Vec<i64>>> = BTreeMap::new();
        for node in 0..kernel.star_nodes(of).unwrap() {
            let own = kernel.star_frame(of, node).unwrap();
            let position = places[own[0] as usize].into();
            let frame = frames.entry(position).or_insert_with(|| own.to_vec());
            let index = |slot: &i32| frame.iter().position(|held| held == slot).unwrap() as i64;
            assert!(elements.entry(position).or_default().insert(own.iter().map(index).collect()), "O{of}: twice");
        }
        let numbers = |list: &[i64]| Value::Array(list.iter().copied().map(Value::Int).collect());
        let group = at(orbit(of), "elements");
        let whole = |held: &BTreeSet<Vec<i64>>| &Value::Array(held.iter().map(|one| numbers(one)).collect()) == group;
        assert!(elements.values().all(whole), "O{of}: every position has the whole group");
        for (&position, frame) in frames.iter().take(2).chain(frames.iter().last()) {
            let answer = layer.endgame_choices(&choices("transfer", position)).unwrap();
            let frame: Vec<i64> = frame.iter().copied().map(i64::from).collect();
            assert_eq!((at(&answer, "frame"), at(&answer, "elements")), (&numbers(&frame), group), "O{of} {position}");
        }
        for (buffer, frame) in kernel.orbit_buffers(of).unwrap().into_iter().zip(kernel.buffer_frames(of).unwrap()) {
            frames.insert(buffer as i64, frame.to_vec());
        }
        let bytes: Vec<u8> = frames.values().flatten().flat_map(|slot| slot.to_le_bytes()).collect();
        assert_eq!(Some(&*c600_digest::sha256_hex(&bytes)), at(orbit(of), "frame_sha256").as_str(), "O{of}");
    }
}

/// The word of a construction is what its stars say, letter by letter: the pages together have the digest and the number of
/// turns of the check, and the kernel's replay of them gives the same effect. The window previews the stars, and the
/// preview has that effect too.
#[test]
fn the_word_the_check_and_the_preview_are_one() {
    let mut f = fixture();
    for (of, family) in [(O6, "buffer-a"), (O6, "final-b"), (O34, "final-b")] {
        let row = *rows(of, family).last().unwrap();
        let (args, answer) = (named(row), f.checked(named(row)));
        let (mut letters, mut after) = (Vec::new(), Some(0));
        while let Some(from) = after {
            let page = f.layer.endgame_word(&page(&args, LETTERS as i64, from)).unwrap();
            assert_eq!(at(&page, "turns"), at(&answer, "turns"));
            letters.extend(items(at(&page, "letters")).iter().map(int));
            after = at(&page, "next").as_i64();
            assert!(after.is_none_or(|next| next == letters.len() as i64));
        }
        assert_eq!(letters.len() as i64, int(at(&answer, "turns")));
        let parts = letters.chunks(100_000).map(|part| {
            let moves = Value::Array(part.iter().copied().map(Value::Int).collect());
            json::object([("kind", text("word")), ("moves", moves)])
        });
        let replayed = kernel().effect_by_replay(&kernel().recipe(&Value::Array(parts.collect())).unwrap()).unwrap();
        assert_eq!(Some(&*replayed.expansion_sha256), at(&answer, "literal").as_str());
        assert_eq!(Some(&*replayed.net_sha256), at(&answer, "net_sha256").as_str());
        let id = f.previewed(&answer);
        let preview = f.layer.preview().filter(|preview| preview.id == id).unwrap();
        assert_eq!(Some(&*preview.effect.net_sha256), at(&answer, "net_sha256").as_str());
        assert_eq!(Some(&*preview.effect.expansion_sha256), at(&answer, "literal").as_str());
    }
    let args = named(rows(O6, "transfer")[1]);
    for (limit, after) in [(0, 0), (LETTERS as i64 + 1, 0), (1, 1_000_000), (1, -1)] {
        assert_eq!(f.layer.endgame_word(&page(&args, limit, after)).unwrap_err().code, code::ARGUMENT_FORM);
    }
}

// ----- whose choice it is -----

/// Never: the list of the values marks one, leaves one out, or has an order that says something. It has every element once in
/// the order of their numbers, and nothing beside them; the same for each family that takes them.
#[test]
fn the_choices_are_a_plain_list() {
    let mut f = fixture();
    let before = f.stands();
    for of in [O6, 1, O34] {
        let x = int(at(orbit(of), "x"));
        let mut lists = BTreeSet::new();
        for family in Family::ALL.map(Family::name) {
            let answer = f.layer.endgame_choices(&choices(family, x)).unwrap();
            let members: Vec<&str> = answer.as_object().unwrap().keys().map(String::as_str).collect();
            assert_eq!(
                members,
                ["buffers", "elements", "family", "frame", "frames", "orbit", "position", "values"],
                "no mark and no count of what fits"
            );
            let elements: Vec<Vec<i64>> =
                items(at(&answer, "elements")).iter().map(|one| items(one).iter().map(int).collect()).collect();
            assert!(elements.is_sorted() && !elements.is_empty());
            let values = if family == "final-b" { &["x", "q", "y", "r"][..] } else { &["x", "q"] };
            assert_eq!(at(&answer, "values"), &Value::Array(values.iter().map(|name| text(name)).collect()));
            lists.insert(at(&answer, "elements").canonical());
            let press = f.call(CHOICES, choices(family, x));
            let Status::Completed(Completion { kind: CompletionKind::Query, result: Some(result), .. }) = press.status
            else {
                panic!("{:?}", press.status)
            };
            assert_eq!((result.job, result.digest), (None, c600_command::digest(&answer)));
        }
        assert_eq!(lists, BTreeSet::from([at(orbit(of), "elements").canonical()]));
    }
    assert_eq!(f.stands(), before, "a question writes nothing");
}

/// Never: an answer depends on the puzzle as it stands, on a role or on a lock, and so says something of what would fit.
/// The same values have the same answer, byte for byte, at the solved state, after turns and with the orbit locked.
#[test]
fn no_answer_reads_the_state() {
    let mut f = fixture();
    let x = int(at(orbit(O6), "x"));
    let asks = |f: &mut Fixture| {
        let mut told = vec![f.layer.endgame_choices(&choices("final-b", x)).unwrap().canonical()];
        for family in ["placement-star", "transfer", "buffer-a", "final-b"] {
            told.push(f.checked(named(rows(O6, family).last().unwrap())).canonical());
        }
        told
    };
    let solved = asks(&mut f);
    let star = f.checked(named(rows(O6, "placement-star")[3]));
    f.executed(&star);
    assert_ne!(f.layer.snapshot().digest(), kernel().solved().digest());
    assert!(asks(&mut f) == solved, "after turns");
    let target = json::object([("destination", Value::Int(x)), ("piece", Value::Int(x))]);
    let target = f.call("target.current.set", target);
    assert_eq!(target.status.code(), None, "{:?}", target.status);
    assert!(asks(&mut f) == solved, "with a target");
    let locked = json::object([("orbits", Value::Array(vec![Value::Int(O6 as i64)]))]);
    let locked = f.call("protection.orbit.set", locked);
    assert_eq!(locked.status.code(), None, "{:?}", locked.status);
    assert!(asks(&mut f) == solved, "with the orbit locked");
}

/// Never: a value that names nothing, or one too many or too few, is taken, changed into another or filled in.
#[test]
fn only_exact_values_are_taken() {
    let mut f = fixture();
    let (transfer, last) = (rows(O6, "transfer")[1], *rows(O6, "final-b").last().unwrap());
    let (x, y) = (int(at(orbit(O6), "x")), int(at(orbit(O6), "y")));
    let buffer = items(at(orbit(O6), "buffers"))[1].clone();
    let list = |numbers: &[i64]| Value::Array(numbers.iter().copied().map(Value::Int).collect());
    let none = |row: &Value, name: &str| with(row, name, None);
    let other = |row: &Value, name: &str, value: Value| with(row, name, Some(value));
    let width = items(at(at(transfer, "parameters"), "q")).len() as i64;
    let identity: Vec<i64> = (0..width).collect();
    // Two stickers exchanged, which no turning of the piece does.
    let mut swapped = identity.clone();
    swapped.swap(0, 1);
    let form = [
        none(transfer, "q"),
        none(transfer, "x"),
        other(transfer, "y", Value::Int(y)),
        other(transfer, "r", list(&identity)),
        other(transfer, "fits", Value::Bool(true)),
        other(transfer, "x", text("x")),
        other(transfer, "x", Value::Int(-1)),
        other(transfer, "x", Value::Int(177_120)),
        other(transfer, "q", Value::Null),
        other(transfer, "q", list(&[-1])),
        none(last, "y"),
        none(last, "r"),
        json::object([("family", text("best")), ("parameters", at(transfer, "parameters").clone())]),
        json::object([("family", text("final-b")), ("parameters", at(transfer, "parameters").clone())]),
    ];
    let other_orbit = at(orbit(7), "x").clone();
    let names = [
        other(transfer, "q", list(&swapped)),
        other(transfer, "q", list(&identity[1..])),
        other(transfer, "q", list(&[0; 2])),
        other(transfer, "q", list(&[])),
        other(transfer, "x", buffer.clone()),
        other(last, "y", Value::Int(x)),
        other(last, "y", buffer.clone()),
        other(last, "y", other_orbit),
        other(last, "r", list(&swapped)),
    ];
    for row in [CHECK, CONFIGURE] {
        form.iter().for_each(|args| f.refused(row, args.clone(), code::ARGUMENT_FORM));
        names.iter().for_each(|args| f.refused(row, args.clone(), code::NAMED_OBJECT_INVALID));
    }
    f.refused(CHOICES, choices("best", x), code::ARGUMENT_FORM);
    f.refused(CHOICES, choices("transfer", -1), code::ARGUMENT_FORM);
    f.refused(CHOICES, choices("transfer", int(&buffer)), code::NAMED_OBJECT_INVALID);
    let centre = kernel().position_orbits().iter().position(|&orbit| orbit < 0).unwrap();
    f.refused(CHOICES, choices("transfer", centre as i64), code::NAMED_OBJECT_INVALID);
}

/// Never: a program lists, checks or keeps a construction, or takes the place of one of the rows.
#[test]
fn only_the_solver_names_a_construction() {
    let mut f = fixture();
    let overlay = || Overlay { module: "tools/m".into(), entry: "run".into() };
    f.layer.register_overlay("tool.m.run", Kind::Query, &[], overlay()).unwrap();
    f.call("tool.m.run", json::object([]));
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    let args = named(rows(O6, "transfer")[1]);
    for (row, args) in
        [(CHOICES, choices("transfer", int(at(orbit(O6), "x")))), (CHECK, args.clone()), (CONFIGURE, args)]
    {
        let epoch = f.layer.revision().epoch;
        let press = Invocation { command: row.into(), row: row.into(), args, token: None, epoch, budget: None };
        assert_eq!(f.layer.invoke(&run, press).status.code(), Some(code::NOT_GRANTED), "{row}");
        let mut table = Table::h08().with_drafts();
        assert_eq!(table.serve_row(row, overlay()).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    assert!(f.layer.endgame_values() == json::parse(br#"{"values": []}"#).unwrap());
}

// ----- a check -----

/// Never: a construction is made while Jumble is on, whose turns are another puzzle's.
#[test]
fn none_is_made_with_jumble_on() {
    let mut f = fixture();
    let menu = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let menu = at(&json::parse(&menu).unwrap(), "menu").clone();
    let exact = Arc::new(Context::load(&repository().join("assets")).unwrap());
    let twists = Menu::from_record(&exact, &menu).unwrap();
    f.layer.pin_menu(exact, twists).unwrap();
    let on = f.call(JUMBLE_ON_ROW, json::object([("revision", f.layer.revision().to_json())]));
    assert!(matches!(on.status, Status::Committed(_)), "{:?}", on.status);
    let row = rows(O6, "transfer")[1];
    for (id, args) in [(CHECK, named(row)), (CONFIGURE, named(row)), (CHOICES, choices("transfer", x_of(row)))] {
        let answer = f.call(id, args);
        assert_eq!(answer.status.code(), Some(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF), "{id}");
    }
    assert!(f.layer.live_jobs().is_empty() && f.layer.records().is_empty());
}

/// Never: a check previews, turns or writes something, or ends the preview that stands.
#[test]
fn a_check_only_answers() {
    let mut f = fixture();
    let first = f.checked(named(rows(O6, "transfer")[1]));
    let id = f.previewed(&first);
    let (before, state) = (f.stands(), f.layer.snapshot().digest().to_owned());
    f.checked(named(rows(O6, "buffer-a")[2]));
    assert_eq!((f.stands(), f.layer.snapshot().digest()), (before, &*state));
    assert_eq!(f.layer.preview().map(|preview| preview.id), Some(id), "the preview stands");
}

/// Never: the answer of an older ask stands for a newer one, or a result that nobody waits for is taken in.
#[test]
fn only_the_newest_check_answers() {
    let mut f = fixture();
    let (old, new) = (named(rows(O6, "transfer")[1]), named(rows(O6, "transfer")[2]));
    let first = f.call(CHECK, old.clone());
    let Status::Running(stale) = first.status else { panic!("{:?}", first.status) };
    let late = f.layer.take_endgame_job().expect("the job");
    assert!(f.layer.live_jobs().iter().any(|job| job.id == stale && job.running && job.row == CHECK));
    let second = f.call(CHECK, new.clone());
    assert!(matches!(f.settled(&first), Status::Cancelled(CancelReason::Superseded(by)) if by == second.command));
    assert!(f.layer.finish_endgame_job(late.run()).is_none() && f.layer.endgame_checked(stale).is_none());
    f.layer.run_jobs();
    let Status::Running(job) = second.status else { panic!("{:?}", second.status) };
    assert_eq!(at(f.layer.endgame_checked(job).unwrap(), "parameters"), at(&new, "parameters"));

    // A thread that is lost fails the check, and the answer before it stays what it was.
    let third = f.call(CHECK, old.clone());
    let lost = f.layer.take_endgame_job().unwrap().lost("the thread ended");
    assert_eq!(f.layer.finish_endgame_job(lost).unwrap().status.code(), Some(code::ENGINE_LOST));
    assert_eq!(f.settled(&third).code(), Some(code::ENGINE_LOST));
    assert!(f.layer.endgame_checked(job).is_some());

    // One that the solver stopped gives nothing either.
    let fourth = f.call(CHECK, old);
    let Status::Running(stopped) = fourth.status else { panic!("{:?}", fourth.status) };
    let held = f.layer.take_endgame_job().unwrap();
    f.call("job.stop", json::object([("job", Value::Int(stopped as i64))]));
    assert!(matches!(f.settled(&fourth), Status::Cancelled(CancelReason::ByUser)));
    assert!(f.layer.finish_endgame_job(held.run()).is_none() && f.layer.endgame_checked(stopped).is_none());
}

/// The last buffer goes home by values that the solver names: after a final-buffer commutator only the piece at B is turned
/// in its orbit, and the one with x and y, q and r exchanged undoes that. Nothing says beforehand that it does.
#[test]
fn a_last_buffer_goes_home() {
    let mut f = fixture();
    let row = rows(O6, "final-b").into_iter().find(|row| at(row, "nothing_moves") == &Value::Bool(false)).unwrap();
    let away = f.checked(named(row));
    f.executed(&away);
    let left = |f: &Fixture| {
        let rows = f.layer.completion().facts.unwrap().orbits;
        rows.into_iter().find(|row| row.orbit == O6 as i32).unwrap()
    };
    assert!(
        left(&f).home + 1 == left(&f).pieces && left(&f).turned_in_place == 1 && !items(at(&away, "pairs")).is_empty()
    );
    let parameters = at(row, "parameters");
    let exchanged =
        [("x", "y"), ("q", "r"), ("y", "x"), ("r", "q")].map(|(to, from)| (to, at(parameters, from).clone()));
    let back = f.checked(json::object([("family", text("final-b")), ("parameters", json::object(exchanged))]));
    f.executed(&back);
    assert!(left(&f).home == left(&f).pieces);
}

// ----- the values that are kept -----

/// The values of each family are kept apart, each press one step of the desk's history, and a reopen has them.
#[test]
fn the_values_are_kept_as_steps_of_the_desk() {
    let mut f = fixture();
    let (first, second, last) = (rows(O6, "transfer")[1], rows(O6, "transfer")[2], rows(O34, "final-b")[7]);
    let held = |rows: &[&Value]| json::object([("values", Value::Array(rows.iter().map(|row| named(row)).collect()))]);
    for row in [last, first, second] {
        f.kept(named(row));
    }
    assert_eq!(f.layer.endgame_values(), held(&[second, last]));
    f.step(Direction::Undo);
    assert_eq!(f.layer.endgame_values(), held(&[first, last]));
    f.step(Direction::Undo);
    assert_eq!(f.layer.endgame_values(), held(&[last]));
    f.step(Direction::Redo);
    let again = open(f.layer.store().clone());
    assert_eq!((again.recovery(), again.endgame_values()), (None, held(&[first, last])));
    let texts: Vec<String> = f.layer.records().keys().cloned().collect();
    assert_eq!(texts, ["endgame/final-b", "endgame/transfer"]);
}

/// Never: a journal holds values that the solver did not keep, or values that name nothing, and no other row writes them.
#[test]
fn forged_values_are_not_admitted() {
    let mut f = fixture();
    let provenance = text("own");
    let args = [("payload", Value::Int(1)), ("provenance", provenance), ("record", text("endgame/transfer"))];
    assert_eq!(f.call(RECORD_ROW, json::object(args)).status.code(), Some(code::ARGUMENT_FORM));
    f.kept(named(rows(O6, "transfer")[1]));
    fn value(t: &mut Transaction) -> &mut RecordValue {
        t.record.as_mut().and_then(|write| write.value.as_mut()).unwrap()
    }
    /// The same payload with the provenance that the row would give it.
    fn as_written(t: &mut Transaction, parameters: Value) {
        let payload = json::object([("parameters", parameters)]);
        value(t).provenance = format!("{CONFIGURE}/endgame/transfer/{}", c600_command::digest(&payload));
        value(t).payload = payload;
    }
    let nothing = with(rows(O6, "transfer")[1], "q", Some(Value::Array(vec![Value::Int(0); 2])));
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Transaction));
    let changes: [Change; 7] = [
        ("by another row", &|t| t.row = RECORD_ROW.into()),
        ("confirmed", &|t| t.confirm = true),
        ("of another family", &|t| t.record.as_mut().unwrap().name = "endgame/buffer-a".into()),
        ("of another content", &|t| value(t).payload = json::object([("parameters", Value::Int(1))])),
        ("that name nothing", &|t| as_written(t, at(&nothing, "parameters").clone())),
        ("of the wrong names", &|t| as_written(t, at(rows(O6, "final-b")[0], "parameters").clone())),
        ("by a job", &|t| {
            t.kind = TransactionKind::Workspace;
            t.records = t.record.take().into_iter().collect();
            (t.job, t.result) = (Some(9), Some("0".repeat(64)));
        }),
    ];
    for (what, change) in changes {
        assert!(f.forged(change).detail.contains("construction"), "{what}: {:?}", f.forged(change));
    }
}

/// The time of a check by its turns: `cargo test --release -p c600-command --test endgame -- --ignored --nocapture measured`.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured() {
    for of in [23, O6, 28, 2, O34] {
        for again in [false, true] {
            let mut f = fixture();
            let row = *rows(of, "final-b").last().unwrap();
            if again {
                f.checked(named(row));
            }
            let start = std::time::Instant::now();
            let answer = f.checked(named(row));
            println!("O{of}, {} turns, again {again}: {:?}", int(at(&answer, "turns")), start.elapsed());
        }
    }
    let (f, args) = (fixture(), named(rows(O34, "final-b").last().unwrap()));
    let start = std::time::Instant::now();
    f.layer.endgame_word(&page(&args, LETTERS as i64, 90_000)).unwrap();
    println!("a page of its word: {:?}", start.elapsed());
    let start = std::time::Instant::now();
    f.layer.endgame_choices(&choices("final-b", int(at(orbit(O34), "x")))).unwrap();
    println!("its choices: {:?}", start.elapsed());
}
