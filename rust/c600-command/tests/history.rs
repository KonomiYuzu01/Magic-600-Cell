//! P4-07. The public history read is rebuilt from admitted transactions, even with no receipt feed.
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use c600_command::{
    code, draft_args, solving, CommandLayer, Direction, Error, HeadlessFrames, JobOutput, MemoryStore, Origin, Overlay,
    Provenance, Receipt, RecordValue, Secret, Shell, Status, Table, ONE_KEY_ROW, PARTIAL_UNDO_ROW, RECORD_ROW,
};
use c600_kernel::json::{self, object, Value};
use c600_kernel::Kernel;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn word(moves: &[i64]) -> Value {
    Value::Array(vec![object([
        ("kind", text("word")),
        ("moves", Value::Array(moves.iter().copied().map(Value::Int).collect())),
    ])])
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

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Fixture {
    fn new() -> Self {
        Self::session("s1")
    }

    fn session(name: &str) -> Self {
        let k = kernel();
        let layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            MemoryStore::default(),
            name,
            k.solved(),
            k.protected_set(&[]).unwrap(),
        );
        let mut f = Self { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() };
        f.serve();
        f
    }

    fn serve(&mut self) {
        self.layer.set_provenance(Box::new(Reader));
        self.layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
    }

    fn reopen(&mut self) {
        self.layer =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), self.layer.store().clone()).unwrap();
        assert_eq!(self.layer.recovery(), None);
        self.serve();
    }

    fn invoke(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn ok(&mut self, row: &str, args: Value) -> Receipt {
        let receipt = self.invoke(row, args);
        assert_eq!(receipt.status.code(), None, "{row} {:?}", receipt.status);
        receipt
    }

    fn commit(&mut self, moves: &[i64]) {
        self.commit_draft(draft_args(&word(moves)));
    }

    fn commit_draft(&mut self, args: Value) {
        let Status::Running(id) = self.ok("operation.preview", args).status else { panic!() };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        assert!(matches!(
            self.ok("operation.execute", object([("preview", Value::Int(id as i64))])).status,
            Status::Committed(_)
        ));
    }

    fn layout(&mut self, name: &str) {
        let Status::Running(job) = self.ok("theme.select", object([("family", text("dawn"))])).status else { panic!() };
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text("dawn"), provenance: "block".into() };
        let records = [(name.into(), record)].into_iter().collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        let done = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{:?}", done.status);
    }

    fn write(&mut self, name: &str) {
        self.ok(
            RECORD_ROW,
            object([("record", text(name)), ("payload", text("macro at 12:00")), ("provenance", text("block"))]),
        );
    }

    fn step(&mut self, row: &str) {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        let hint = match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction),
            Some("desk") => self.layer.desk_hint(direction),
            _ => self.layer.undo_hint(direction),
        };
        self.ok(row, object([("hint", hint.unwrap().to_json())]));
    }

    /// Reopens the session as an earlier build wrote it, where the edits of drafts, macros, locks and records stand among
    /// the moves (ADR-D01.14). Its journal is the same but for the member that says otherwise, as long as no edit was
    /// taken back since.
    fn older(&mut self) {
        let mut store = self.layer.store().clone();
        store.log.iter_mut().for_each(|action| action.history = None);
        self.layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
        assert_eq!(self.layer.recovery(), None);
        self.serve();
    }

    /// The layer again from what is stored.
    fn layer_again(&self) -> CommandLayer {
        let store = self.layer.store().clone();
        let mut layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        layer
    }

    #[track_caller]
    fn query(&mut self) {
        let status = self.invoke("session.history", object([])).status;
        assert!(matches!(status, Status::Accepted), "{status:?}");
    }
}

fn get<'a>(mut value: &'a Value, path: &str) -> &'a Value {
    for field in path.split('.') {
        value = value.get(field).unwrap_or_else(|| panic!("missing {field} in {}", value.canonical()));
    }
    value
}

fn request(history: &str, limit: i64, before: Value, at: Value) -> Value {
    object([("history", text(history)), ("limit", Value::Int(limit)), ("before", before), ("at", at)])
}

fn page(layer: &CommandLayer, history: &str) -> Value {
    layer.history_page(&request(history, 200, Value::Null, Value::Null)).unwrap()
}

fn entries(page: &Value) -> &[Value] {
    get(page, "entries").as_array().unwrap()
}

fn entry(page: &Value, order: i64) -> &Value {
    entries(page).iter().find(|e| get(e, "entry") == &Value::Int(order)).unwrap()
}

fn select(page: &Value, order: i64, action: &str) -> Value {
    object([
        ("history", get(page, "history").clone()),
        ("at", get(page, "reading").clone()),
        ("entry", Value::Int(order)),
        ("action", text(action)),
    ])
}

fn with(mut value: Value, key: &str, field: Value) -> Value {
    let Value::Object(fields) = &mut value else { panic!() };
    fields.insert(key.into(), field);
    value
}

impl Fixture {
    fn resolve(&mut self, page: &Value, order: i64, action: &str) -> Value {
        self.layer.history_action(&select(page, order, action)).unwrap()
    }

    fn send(&mut self, action: &Value, confirm: bool) -> Receipt {
        let row = get(action, "row").as_str().unwrap();
        let mut args = get(action, "args").clone();
        if confirm {
            assert_eq!(get(action, "confirm"), &Value::Bool(true));
            args = with(args, "confirm", Value::Bool(true));
        }
        println!("ACTION {row} {}", args.canonical());
        self.invoke(row, args)
    }

    fn protect(&mut self, orbits: &[i64]) {
        let set = Value::Array(orbits.iter().copied().map(Value::Int).collect());
        self.ok("protection.orbit.set", object([("orbits", set), ("confirm", Value::Bool(true))]));
    }
}

#[test]
fn mixed_session_reopens_with_all_redo_stacks() {
    let mut f = Fixture::new();
    f.commit(&[1, 2, 3]); // 1
    f.layout("theme"); // 2
    f.commit(&[7]); // 3
    f.step("session.undo"); // 4
    f.commit(&[2]); // 5 replaces 3
    f.layout("density"); // 6
    f.step("layout.undo"); // 7
    f.step("session.undo"); // 8
    f.write("note"); // 9 leaves the undone turn and layout to their redo
    f.write("other"); // 10
    f.step("desk.undo"); // 11
    let live = [page(&f.layer, "moves"), page(&f.layer, "layout"), page(&f.layer, "desk")];
    f.reopen();
    f.query();
    let moves = page(&f.layer, "moves");
    let layout = page(&f.layer, "layout");
    let desk = page(&f.layer, "desk");
    let expected = [
        vec![(5, "word", "undone", 1), (3, "word", "replaced", 1), (1, "word", "applied", 3)],
        vec![(6, "workspace", "undone", 0), (2, "workspace", "applied", 0)],
        vec![(10, "record", "undone", 0), (9, "record", "applied", 0)],
    ];
    for (i, p) in [&moves, &layout, &desk].into_iter().enumerate() {
        assert_eq!(get(p, "version"), &Value::Int(1));
        assert_eq!(get(p, "revision"), &f.layer.revision().to_json());
        assert_eq!(get(p, "reading.order"), &Value::Int(11));
        assert_ne!(get(p, "reading"), get(&live[i], "reading"));
        assert_eq!(get(p, "head"), get(&live[i], "head"));
        assert_eq!(entries(p), entries(&live[i]));
        assert_eq!(entries(p).len(), expected[i].len());
        for (e, &(order, class, state, letters)) in entries(p).iter().zip(&expected[i]) {
            let t = &f.layer.store().log[order as usize - 1];
            assert_eq!(get(e, "entry"), &Value::Int(order));
            assert_eq!(get(e, "event"), &text(&t.event));
            assert_eq!(get(e, "row"), &text(&t.row));
            assert_eq!(get(e, "class"), &text(class));
            assert_eq!(get(e, "caller"), &t.caller.to_json());
            assert_eq!(get(e, "state"), &text(state));
            assert_eq!(get(e, "letters"), &Value::Int(letters));
            if letters > 0 {
                assert_eq!(
                    get(e, "witness"),
                    &object([
                        ("event", text(&t.event)),
                        ("literal", text(&t.literal)),
                        ("pre", text(&t.pre)),
                        ("post", text(&t.post))
                    ])
                );
            } else {
                assert_eq!(get(e, "witness"), &Value::Null);
            }
        }
    }
    assert_eq!(get(entry(&moves, 3), "ended_by"), &Value::Int(5));
    assert_eq!(get(entry(&moves, 3), "actions.rollback.unavailable"), &text(code::UNDO_SUPERSEDED));
    assert_eq!(get(&moves, "head.entry"), &Value::Int(1));
    assert_eq!(get(&layout, "head.entry"), &Value::Int(2));
    assert_eq!(get(&moves, "head.redo.args.hint.target"), &Value::Int(5));
    assert_eq!(get(&layout, "head.redo.args.hint.target"), &Value::Int(6));
    assert_eq!((get(&desk, "head.entry"), get(&desk, "head.redo.args.hint.target")), (&Value::Int(9), &Value::Int(10)));
    assert!(get(entry(&layout, 6), "actions").get("rollback").is_none());
    assert!(get(entry(&desk, 10), "actions").get("rollback").is_none());
    let stale = f.resolve(&moves, 5, "redo");
    assert!(matches!(f.send(get(&layout, "head.redo"), false).status, Status::Committed(_)));
    assert_eq!(f.send(&stale, false).status.code(), Some(code::UNDO_SUPERSEDED));
    let layout = page(&f.layer, "layout");
    assert!(matches!(f.send(get(&layout, "head.undo"), false).status, Status::Committed(_)));
    let desk = page(&f.layer, "desk");
    assert!(matches!(f.send(get(&desk, "head.redo"), false).status, Status::Committed(_)));
    let moves = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&moves, "head.redo"), false).status, Status::Committed(_)));
    assert_eq!(f.layer.head_entry(), Some((5, 1)));
}

#[test]
fn missing_provenance_and_record_cuts() {
    let mut f = Fixture::new();
    f.write("shared");
    f.layout("shared");
    f.step("layout.undo");
    f.write("shared");
    f.commit(&[1, 2]);
    f.reopen();
    f.query();
    let moves = page(&f.layer, "moves");
    let layout = page(&f.layer, "layout");
    let desk = page(&f.layer, "desk");
    for (e, by) in [(entry(&desk, 1), 2), (entry(&layout, 2), 4)] {
        assert_eq!(get(e, "state"), &text("overwritten"));
        assert_eq!(get(e, "ended_by"), &Value::Int(by));
        assert_eq!(get(e, "actions.redo.unavailable"), &text(code::UNDO_SUPERSEDED));
    }
    // A session from before the notes says of each entry that its time and origin are not known.
    let mut store = f.layer.store().clone();
    store.notes.clear();
    let old = CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
    for e in entries(&page(&old, "moves")).iter().chain(entries(&page(&old, "layout"))) {
        assert_eq!((get(e, "utc"), get(e, "origin")), (&Value::Null, &Value::Null));
        assert_eq!(get(e, "aids"), &text("not recorded"));
    }
    assert_eq!(get(&page(&old, "moves"), "unrecorded"), &Value::Null);
    assert!(!desk.canonical().contains("macro at 12:00"));
    assert_eq!(get(entry(&moves, 5), "class"), &text("word"));
    assert_eq!(entries(&moves).len(), 1, "the move history holds commits only");
    assert_eq!(get(entry(&desk, 4), "class"), &text("record"));
}

fn overlay() -> Overlay {
    Overlay { module: "tools/test".into(), entry: "run".into() }
}

impl Fixture {
    fn complete(&mut self, row: &str, name: Option<&str>) {
        let args =
            if row == "grip.select" { object([("cap", Value::Int(1)), ("frame", Value::Int(0))]) } else { object([]) };
        let Status::Running(job) = self.ok(row, args).status else { panic!() };
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text("changed"), provenance: "block".into() };
        let records = name.into_iter().map(|n| (n.into(), record.clone())).collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        let done = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)));
    }
}

#[test]
fn agh01_long_row_keeps_actions_and_the_next_page() {
    use c600_command::layer::history::PAGE_BYTES;
    let mut f = Fixture::new();
    f.commit(&[1, 2]);
    let row = format!("overlay.{}", "a".repeat(131_000));
    f.layer.register_overlay(&row, c600_command::Kind::Workspace, &[], overlay()).unwrap();
    f.complete(&row, Some("before"));
    f.complete(&row, Some("large"));
    let first = f.layer.history_page(&request("desk", 1, Value::Null, Value::Null)).unwrap();
    assert!(first.canonical().len() <= PAGE_BYTES);
    let stub = entry(&first, 3);
    assert_eq!(get(stub, "notice"), &text("This entry's text is too long to list."));
    assert_eq!(get(stub, "class"), &text("workspace"));
    let undo = f.resolve(&first, 3, "undo");
    assert_eq!(get(stub, "actions.undo"), &undo);
    let next = request("desk", 1, get(&first, "next").clone(), get(&first, "reading").clone());
    let second = f.layer.history_page(&next).unwrap();
    assert_eq!(get(entry(&second, 2), "notice"), &text("This entry's text is too long to list."));
    assert_eq!(get(&second, "next"), &Value::Null);
    assert!(matches!(f.send(&undo, false).status, Status::Committed(_)));
}

#[test]
fn agh01_long_gesture_keeps_rollback_progress() {
    use c600_command::layer::history::PAGE_BYTES;
    let mut f = Fixture::new();
    f.commit(&[1]);
    f.commit(&[2]);
    let p = page(&f.layer, "moves");
    f.shell = Shell::new(secret(), &"x".repeat(PAGE_BYTES));
    // The shell before spent the first tokens of this secret.
    let start = get(&p, "head.start.args").clone();
    (0..2).for_each(|_| _ = f.shell.prepare(&f.layer, "session.rollback", start.clone()).unwrap());
    let went = f.send(get(&p, "head.start"), false).status;
    assert!(matches!(went, Status::Committed(_)), "{went:?}");
    f.reopen();
    let p = page(&f.layer, "moves");
    assert!(p.canonical().len() <= PAGE_BYTES);
    assert_eq!(get(&p, "rollback.landed"), &Value::Int(2));
    assert_eq!(get(&p, "rollback.gesture"), &Value::Null);
    assert_eq!(entries(&p).len(), 2);
    assert!(matches!(f.send(get(&p, "head.redo"), false).status, Status::Committed(_)));
}

#[test]
fn agh01_long_session_name_keeps_a_bound_cursor() {
    use c600_command::layer::history::PAGE_BYTES;
    let mut f = Fixture::session(&"x".repeat(PAGE_BYTES));
    f.write("first");
    f.write("second");
    let first = f.layer.history_page(&request("desk", 1, Value::Null, Value::Null)).unwrap();
    assert!(first.canonical().len() <= PAGE_BYTES);
    assert_eq!(get(&first, "revision.session"), &Value::Null);
    let at = get(&first, "reading").clone();
    let next = request("desk", 1, get(&first, "next").clone(), at.clone());
    assert_eq!(get(&f.layer.history_page(&next).unwrap(), "next"), &Value::Null);
    let changed = with(at, "session_digest", text(&"0".repeat(64)));
    assert_eq!(f.layer.history_page(&with(next, "at", changed)).unwrap_err().code, code::REVISION_CHANGED);
}

#[test]
fn agh02_non_undoable_writes_and_empty_completions_are_listed() {
    let mut f = Fixture::new();
    f.write("shared");
    f.layout("other");
    f.step("layout.undo");
    let grip = "grip.select";
    f.layer.serve_row(grip, overlay()).unwrap();
    f.complete(grip, Some("shared"));
    f.complete(grip, None);
    let check = |f: &mut Fixture| {
        let desk = page(&f.layer, "desk");
        assert_eq!(get(entry(&desk, 1), "ended_by"), &Value::Int(4));
        let layout = page(&f.layer, "layout");
        assert_eq!(get(&layout, "head.redo.args.hint.target"), &Value::Int(2));
        for order in [4, 5] {
            let step = entry(&layout, order);
            assert_eq!(get(step, "row"), &text(grip));
            assert_eq!(get(step, "state"), &text("not_undoable"));
            for action in ["undo", "redo"] {
                assert!(f.resolve(&layout, order, action).get("unavailable").is_some());
            }
        }
    };
    check(&mut f);
    f.reopen();
    check(&mut f);
}

#[test]
fn agh03_explore_and_recovery_invalidate_pages_and_actions() {
    use c600_command::{Fate, EXPLORE_ROW};
    let mut f = Fixture::new();
    f.commit(&[1]);
    f.commit(&[2]);
    let check = |f: &mut Fixture, p: &Value| {
        let next = request("moves", 1, get(p, "next").clone(), get(p, "reading").clone());
        assert_eq!(f.layer.history_page(&next).err().map(|e| e.code), Some(code::REVISION_CHANGED));
        let action = select(p, 2, "undo");
        assert_eq!(f.layer.history_action(&action).unwrap_err().code, code::REVISION_CHANGED);
        let fresh = page(&f.layer, "moves");
        assert_eq!(get(&fresh, "reading.generation"), &Value::Int(f.layer.generation() as i64));
    };
    let first = request("moves", 1, Value::Null, Value::Null);
    let old = f.layer.history_page(&first).unwrap();
    f.ok(EXPLORE_ROW, object([("on", Value::Bool(true))]));
    check(&mut f, &old);
    f.ok(EXPLORE_ROW, object([("on", Value::Bool(false))]));
    let old = f.layer.history_page(&first).unwrap();
    f.layer.store_mut().inject.push_back(Fate::Unknown);
    let args = object([("record", text("note")), ("payload", text("x")), ("provenance", text("ok"))]);
    assert_eq!(f.invoke(RECORD_ROW, args).status, Status::UnknownOutcome);
    check(&mut f, &old);
}

#[test]
fn agh04_history_is_never_an_overlay() {
    let mut f = Fixture::new();
    assert_eq!(f.layer.serve_row("session.history", overlay()).unwrap_err().code, code::OVERLAY_ROW_CONFLICT);
    f.query();
}

#[test]
fn pages_are_bounded_and_revision_bound() {
    use c600_command::layer::history::{PAGE_BYTES, PAGE_LIMIT};
    let mut f = Fixture::new();
    f.query();
    for _ in 0..205 {
        f.commit(&[1]);
    }
    let first = page(&f.layer, "moves");
    assert!(entries(&first).len() < PAGE_LIMIT as usize, "byte ceiling must bind here");
    let at = get(&first, "reading").clone();
    let next = get(&first, "next").clone();
    let mut p = first;
    let mut seen = Vec::new();
    loop {
        assert!(p.canonical().len() <= PAGE_BYTES);
        seen.extend(entries(&p).iter().map(|e| get(e, "entry").as_i64().unwrap()));
        let cursor = get(&p, "next");
        if *cursor == Value::Null {
            break;
        }
        assert_eq!(cursor.as_i64(), seen.last().copied());
        p = f.layer.history_page(&request("moves", 13, cursor.clone(), at.clone())).unwrap();
        assert!(entries(&p).len() <= 13);
    }
    assert_eq!(seen, (1..=205).rev().collect::<Vec<_>>());
    let valid = request("moves", 2, next.clone(), at.clone());
    for invalid in [
        with(valid.clone(), "history", text("other")),
        with(valid.clone(), "at", Value::Null),
        with(valid.clone(), "limit", Value::Int(0)),
        with(valid.clone(), "limit", Value::Int(PAGE_LIMIT as i64 + 1)),
        with(valid.clone(), "more", Value::Null),
        with(valid.clone(), "before", Value::Int(-1)),
    ] {
        assert_eq!(f.layer.history_page(&invalid).unwrap_err().code, code::ARGUMENT_FORM);
    }
    assert_eq!(f.layer.history_page(&request("layout", 1, next, at)).unwrap_err().code, code::REVISION_GONE);
    f.layout("theme");
    assert_eq!(f.layer.history_page(&valid).unwrap_err().code, code::REVISION_CHANGED);
    assert_eq!(f.layer.history_action(&select(&p, 1, "undo")).unwrap_err().code, code::REVISION_CHANGED);
    let now = page(&f.layer, "desk");
    f.layer.restart(secret());
    assert_eq!(
        f.layer.history_page(&with(valid, "at", get(&now, "reading").clone())).unwrap_err().code,
        code::REVISION_CHANGED
    );
}

// The oracle uses a chronological vector and a cursor per list. It never
// looks at the layer's receipts, journal, stacks or hints to predict a step.
#[derive(Default)]
struct Line {
    all: Vec<i64>,
    branch: Vec<i64>,
    replaced: std::collections::BTreeMap<i64, i64>,
    cursor: usize,
}

impl Line {
    fn push(&mut self, order: i64) {
        for retired in self.branch.drain(self.cursor..) {
            self.replaced.insert(retired, order);
        }
        self.branch.push(order);
        self.all.push(order);
        self.cursor += 1;
    }

    fn check(&self, layer: &CommandLayer, history: &str, order: i64) {
        let p = page(layer, history);
        assert_eq!(get(&p, "reading.order"), &Value::Int(order));
        let applied = &self.branch[..self.cursor];
        let undo = applied.last().copied();
        let redo = self.branch.get(self.cursor).copied();
        assert_eq!(get(&p, "head.entry"), &Value::Int(undo.unwrap_or(0)));
        assert_eq!(entries(&p).len(), self.all.len());
        // A jump says how many steps it goes: the distance on the branch between where the solve stands and its end.
        let steps = |id: i64| self.branch.iter().position(|&one| one == id).map(|at| (at + 1).abs_diff(self.cursor));
        for (&id, e) in self.all.iter().rev().zip(entries(&p)) {
            let state = if self.replaced.contains_key(&id) {
                "replaced"
            } else if applied.contains(&id) {
                "applied"
            } else {
                "undone"
            };
            assert_eq!(get(e, "entry"), &Value::Int(id));
            assert_eq!(get(e, "state"), &text(state));
            assert_eq!(get(e, "ended_by"), &self.replaced.get(&id).copied().map_or(Value::Null, Value::Int));
            for (name, enabled) in [
                ("undo", undo == Some(id)),
                ("redo", redo == Some(id)),
                ("rollback", history == "moves" && state != "replaced" && undo != Some(id)),
            ] {
                let a = get(e, "actions").get(name);
                if enabled {
                    assert_eq!(
                        get(a.unwrap(), "args.hint"),
                        &object([("order", Value::Int(order)), ("target", Value::Int(id))])
                    );
                    let said = a.unwrap().get("steps");
                    assert_eq!(said.cloned(), (name == "rollback").then(|| Value::Int(steps(id).unwrap() as i64)));
                } else {
                    assert!(a.is_none_or(|value| value.get("unavailable").is_some()));
                }
            }
        }
    }
}

#[test]
fn sequences_match_an_independent_model() {
    for mut seed in [13_u64, 741, 6174] {
        let mut f = Fixture::new();
        f.query();
        let mut lines = [Line::default(), Line::default(), Line::default()];
        let mut order = 0;
        for n in 0..64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let index = ((seed >> 32) % 3) as usize;
            let line = &mut lines[index];
            let press = |id| object([("hint", object([("order", Value::Int(order)), ("target", Value::Int(id))]))]);
            match (seed >> 34) % 8 {
                0..=2 if line.cursor > 0 => {
                    line.cursor -= 1;
                    f.ok(["session.undo", "layout.undo", "desk.undo"][index], press(line.branch[line.cursor]));
                    order += 1;
                }
                3 if line.cursor < line.branch.len() => {
                    f.ok(["session.redo", "layout.redo", "desk.redo"][index], press(line.branch[line.cursor]));
                    line.cursor += 1;
                    order += 1;
                }
                4 if index == 0 && !line.branch.is_empty() => {
                    let dest = (seed >> 40) as usize % (line.branch.len() + 1);
                    if dest != line.cursor {
                        let target = line.branch[..dest].last().copied().unwrap_or(0);
                        f.ok("session.rollback", press(target));
                        order += line.cursor.abs_diff(dest) as i64;
                        line.cursor = dest;
                    }
                }
                _ => {
                    match index {
                        0 => f.commit(&[1, 2]),
                        1 => f.layout("theme"),
                        _ => f.write("notes"),
                    }
                    order += 1;
                    line.push(order);
                }
            }
            if n % 23 == 22 {
                f.reopen();
            }
            lines[0].check(&f.layer, "moves", order);
            lines[1].check(&f.layer, "layout", order);
            lines[2].check(&f.layer, "desk", order);
        }
    }
}

#[test]
fn actions_use_exact_arguments_and_require_confirmation() {
    let mut f = Fixture::new();
    f.commit(&[1, 2, 3]);
    f.query();
    let p = page(&f.layer, "moves");
    println!("PAGE {}", p.canonical());
    println!("REQUEST {}", request("moves", 200, Value::Null, Value::Null).canonical());
    println!("COPY REQUEST {}", select(&p, 1, "copy").canonical());
    println!("PREVIEW REQUEST {}", select(&p, 1, "preview").canonical());
    let copy = f.resolve(&p, 1, "copy");
    println!("COPY {}", copy.canonical());
    assert_eq!(get(&copy, "recipe"), &word(&[1, 2, 3]));
    // The solver goes to a step on any line, also to one that they left.
    assert_eq!(get(&f.resolve(&p, 1, "branch"), "unavailable"), &text("You are there already."));
    let go = f.resolve(&p, 0, "branch");
    assert_eq!(get(&go, "row"), &text("session.branch.select"));
    assert_eq!((get(&go, "args.head"), get(&go, "confirm")), (&Value::Int(0), &Value::Bool(true)));
    let save = f.resolve(&p, 1, "save");
    println!("SAVE {}", save.canonical());
    assert_eq!((get(&save, "row"), get(&save, "confirm")), (&text("macro.save"), &Value::Bool(true)));
    let stale = f.resolve(&p, 0, "rollback");
    f.protect(&[0]); // 2
    f.protect(&[]); // 3
    f.write("note"); // 4
    assert_eq!(f.send(&stale, false).status.code(), Some(code::UNDO_SUPERSEDED));
    // An earlier build kept the three edits among the moves, and a rollback of that session goes over them.
    f.older();
    f.query();
    let p = page(&f.layer, "moves");
    let rollback = f.resolve(&p, 1, "rollback");
    assert_eq!(&rollback, get(entry(&p, 1), "actions.rollback"));
    assert_eq!(get(&rollback, "confirm"), &Value::Bool(true));
    assert_eq!(get(&f.resolve(&p, 2, "rollback"), "confirm"), &Value::Bool(false));
    assert_eq!(get(&p, "head.undo.confirm"), &Value::Bool(false));
    // Undoing the record and restoring the protected set succeed. The
    // unconfirmed release stops the gesture with exactly two of three durable.
    f.send(&rollback, false);
    assert_eq!(f.layer.rollback().unwrap().landed, 2);
    f.reopen();
    let p = page(&f.layer, "moves");
    assert_eq!(get(&p, "rollback.landed"), &Value::Int(2));
    assert_eq!(get(&p, "rollback.of"), &Value::Int(3));
    assert_eq!(get(&p, "rollback.target"), &Value::Int(1));
    assert_eq!(get(&p, "rollback.resume"), &f.resolve(&p, 1, "rollback"));
    assert_eq!(get(&p, "head.undo.confirm"), &Value::Bool(true));
    assert_eq!(get(&p, "head.redo.confirm"), &Value::Bool(true));
    assert_eq!(f.send(get(&p, "head.undo"), false).status.code(), Some(code::CONFIRMATION_REQUIRED));
    assert!(matches!(f.send(get(&p, "rollback.resume"), true).status, Status::Committed(_)));
    let p = page(&f.layer, "moves");
    assert_eq!(get(&p, "rollback.landed"), &Value::Int(1));
    assert_eq!(get(&p, "rollback.resume"), &Value::Null);
    let forward = f.resolve(&p, 4, "rollback");
    assert_eq!(get(&forward, "confirm"), &Value::Bool(true));
    assert!(matches!(f.send(&forward, true).status, Status::Committed(_)));
    assert_eq!(f.layer.rollback().unwrap().landed, 3);
    let p = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&p, "head.undo"), false).status, Status::Committed(_)));
    let p = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&p, "head.undo"), false).status, Status::Committed(_)));
    let p = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&p, "head.redo"), true).status, Status::Committed(_)));
    let p = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&p, "head.start"), true).status, Status::Committed(_)));
    assert_eq!(f.layer.head_entry(), None);
    f.commit(&[4]);
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 1), "state"), &text("replaced"));
    assert_eq!(f.resolve(&p, 1, "copy"), copy);
    let preview = f.resolve(&p, 1, "preview");
    assert_eq!(get(&preview, "args"), &draft_args(&word(&[1, 2, 3])));
    let pos = f.layer.position();
    assert!(matches!(f.send(&preview, false).status, Status::Running(_)));
    assert_eq!(f.layer.history_action(&select(&p, 1, "preview")).unwrap_err().code, code::REVISION_CHANGED);
    let p = page(&f.layer, "moves");
    assert_eq!(get(&f.resolve(&p, 1, "preview"), "unavailable"), &text(code::LANE_FULL));
    assert_eq!(f.layer.run_jobs(), 1);
    assert_eq!(f.layer.position(), pos);
    assert_eq!(f.layer.preview().unwrap().literal, f.layer.store().log[0].literal);
}

#[test]
fn reads_leave_the_session_untouched() {
    let mut f = Fixture::new();
    f.query();
    assert!(f.layer.availability("session.history").is_ok());
    assert_eq!(
        f.invoke("session.history", object([("limit", Value::Int(1))])).status.code(),
        Some(code::ARGUMENT_FORM)
    );
    f.commit(&[1, 2]);
    let pos = f.layer.position();
    let generation = f.layer.generation();
    let store = f.layer.store().clone();
    let p = page(&f.layer, "moves");
    for action in ["undo", "redo", "partial", "rollback", "copy", "preview", "branch", "save"] {
        let _ = f.resolve(&p, 1, action);
    }
    assert_eq!(f.layer.history_action(&select(&p, 2, "copy")).unwrap_err().code, code::REVISION_GONE);
    assert_eq!(p, page(&f.layer, "moves"));
    assert!(entries(&page(&f.layer, "layout")).is_empty());
    assert_eq!(f.layer.generation(), generation);
    assert_eq!(f.layer.position(), pos);
    assert_eq!(f.layer.store().log, store.log);
    assert_eq!(f.layer.store().epochs, store.epochs);
    assert!(f.layer.live_jobs().is_empty());
}

#[test]
fn partial_undo_names_the_original_word_and_rechecks_protection() {
    let mut f = Fixture::new();
    f.commit(&[1, 2, 3, 4]);
    f.write("notes");
    let p = page(&f.layer, "moves");
    assert_eq!(get(&p, "head.entry"), &Value::Int(1));
    assert_eq!(get(&p, "head.inside.entry"), &Value::Int(1));
    let partial = |p, n| with(select(p, 1, "partial"), "move", Value::Int(n));
    let keep = f.layer.history_action(&partial(&p, 2)).unwrap();
    assert!(matches!(f.send(&keep, false).status, Status::Committed(_)));
    f.reopen();
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 3), "class"), &text("partial_undo"));
    assert_eq!(get(entry(&p, 3), "partial"), get(&p, "head.inside"));
    assert_eq!(get(&p, "head.inside.applied"), &Value::Int(2));
    assert_eq!(get(&f.layer.history_action(&partial(&p, 2)).unwrap(), "unavailable"), &text(code::UNDO_SUPERSEDED));
    assert_eq!(get(&f.resolve(&p, 3, "partial"), "unavailable"), &text(code::UNDO_SUPERSEDED));
    assert_eq!(get(&f.resolve(&p, 3, "copy"), "recipe"), &word(&[-4, -3]));
    let action = f.resolve(&p, 1, "partial");
    assert_eq!(get(&action, "args"), &object([("entry", Value::Int(1)), ("move", Value::Int(1))]));
    let raced = f.shell.prepare(&f.layer, "session.undo.partial", get(&action, "args").clone()).unwrap();
    f.protect(&[0]);
    assert_eq!(f.shell.send(&mut f.layer, raced).status.code(), Some(code::REVISION_CHANGED));
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 1), "actions.partial.unavailable"), &text(code::ORBIT_WOULD_MOVE));
    assert_eq!(f.send(&action, false).status.code(), Some(code::ORBIT_WOULD_MOVE));
    assert_eq!(p, page(&f.layer, "moves"));
    f.protect(&[]);
    let p = page(&f.layer, "moves");
    let action = f.resolve(&p, 1, "partial");
    assert!(matches!(f.send(&action, false).status, Status::Committed(_)));
    assert_eq!(f.layer.head_entry(), Some((1, 1)));
}

#[test]
fn net_and_strict_judge_the_selected_suffix() {
    let mut f = Fixture::new();
    f.commit(&[1, 2, -2]);
    f.protect(&[0]);
    let p = page(&f.layer, "moves");
    let back_two = |p| with(select(p, 1, "partial"), "move", Value::Int(1));
    let net = f.layer.history_action(&back_two(&p)).unwrap();
    assert_eq!(get(&net, "row"), &text("session.undo.partial"));
    assert_eq!(get(entry(&p, 1), "actions.partial.unavailable"), &text(code::ORBIT_WOULD_MOVE));
    f.ok("protection.policy.set", object([("policy", text("strict")), ("confirm", Value::Bool(true))]));
    let p = page(&f.layer, "moves");
    let strict = f.layer.history_action(&back_two(&p)).unwrap();
    assert_eq!(get(&strict, "unavailable"), &text(code::ORBIT_WOULD_MOVE));
    assert_eq!(f.send(&net, false).status.code(), Some(code::ORBIT_WOULD_MOVE));
    f.ok("protection.policy.set", object([("policy", text("net")), ("confirm", Value::Bool(true))]));
    let p = page(&f.layer, "moves");
    let net = f.layer.history_action(&back_two(&p)).unwrap();
    assert!(matches!(f.send(&net, false).status, Status::Committed(_)));
}

#[test]
fn identity_preserves_both_redo_stacks_and_a_turn_has_a_real_witness() {
    use c600_jumble::{twist::Menu, Context};
    use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
    let context = Arc::new(Context::load(&repository().join("assets")).unwrap());
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let menu = Menu::from_record(&context, get(&json::parse(&fixture).unwrap(), "menu")).unwrap();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let args = |index| {
        let binding = Binding {
            request: menu_request(&pin.set, &pin.order, index),
            cap: 0,
            operation: Operation::MenuDirect,
            menu: Some(pin.clone()),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!() };
        let cap = fields.remove("cap").unwrap();
        object([("cap", cap), ("rotation", Value::Object(fields))])
    };
    let mut f = Fixture::new();
    f.layer.pin_menu(context.clone(), menu).unwrap();
    f.commit(&[1]);
    f.layout("theme");
    f.step("session.undo");
    f.step("layout.undo");
    let before = [page(&f.layer, "moves"), page(&f.layer, "layout")];
    assert_eq!(f.invoke("twist.apply", args(0)).status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(before, [page(&f.layer, "moves"), page(&f.layer, "layout")]);
    assert_eq!(f.layer.store().log.len(), 4);
    f.ok("twist.apply", args(1));
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 5), "class"), &text("turn"));
    assert_eq!(get(entry(&p, 5), "origin"), &Origin::Turn.to_json());
    assert_eq!(get(entry(&p, 5), "witness.event"), &text("e5"));
    assert_eq!(get(entry(&p, 1), "ended_by"), &Value::Int(5));
    assert_eq!(get(&page(&f.layer, "layout"), "head.redo.args.hint.target"), &Value::Int(2));
    // The turn is the solver's own, so its word stays the solver's when it is proposed again.
    let again = f.resolve(&p, 5, "preview");
    f.commit_draft(get(&again, "args").clone());
    assert_eq!(get(entry(&page(&f.layer, "moves"), 6), "origin"), &Origin::Turn.to_json());
    f.ok("jumble.on", object([("revision", f.layer.revision().to_json())]));
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 7), "class"), &text("jumble_on"));
    assert_eq!(get(&p, "head.inside"), &Value::Null);
    assert_eq!(get(&f.resolve(&p, 5, "preview"), "unavailable"), &text(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF));
    let menu = Menu::from_record(&context, get(&json::parse(&fixture).unwrap(), "menu")).unwrap();
    let opened =
        CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), f.layer.store().clone(), context, menu).unwrap();
    assert_eq!(opened.recovery(), None);
    assert_eq!(entries(&p), entries(&page(&opened, "moves")));
}

/// Never: an edit of an older solve that can no longer be taken back, a record that two histories hold, or a turn that is
/// lost to its redo, since a new edit wrote the record of an older one. Among the moves of an older journal stand edits
/// that share records two by two; a new edit of one takes along what hangs together with it and no other.
#[test]
fn older_edits_go_over_beneath_a_new_edit_of_the_same_record() {
    const TOOL: &str = "tool.m.keep";
    fn keep(f: &mut Fixture, names: &[&str]) {
        let Status::Running(job) = f.ok(TOOL, object([])).status else { panic!() };
        assert_eq!(f.layer.take_program_job().unwrap().job, job);
        let payload = text(&format!("job {job}"));
        let record = RecordValue { payload, provenance: "block".into() };
        let records = names.iter().map(|name| ((*name).to_owned(), record.clone())).collect();
        let done =
            f.layer.finish_program_job_with(job, Ok(JobOutput { value: Value::Null, views: Vec::new(), records }));
        assert!(matches!(done.unwrap().status, Status::Completed(_)));
    }
    type Kept = Vec<(String, Option<RecordValue>)>;
    let kept = |layer: &CommandLayer| -> Kept {
        ["a", "b", "c", "d"].map(|name| (name.to_owned(), layer.record(name).cloned())).to_vec()
    };
    let next = |layer: &CommandLayer| {
        [Direction::Undo, Direction::Redo]
            .map(|way| [layer.undo_hint(way), layer.desk_hint(way)].map(|hint| hint.map(|hint| hint.target)))
    };
    let mut f = Fixture::new();
    f.layer.register_overlay(TOOL, c600_command::Kind::Workspace, &[], overlay()).unwrap();
    let mut were = vec![kept(&f.layer)];
    for order in 1..=8 {
        match order {
            1 => f.commit(&[1]),
            2 => keep(&mut f, &["a"]),
            3 => keep(&mut f, &["a", "b"]),
            4 => keep(&mut f, &["b", "c"]),
            5 => keep(&mut f, &["d"]),
            6 => f.commit(&[2]),
            7 => keep(&mut f, &["c"]),
            _ => f.commit(&[3]),
        }
        were.push(kept(&f.layer));
    }
    f.older();
    assert_eq!(next(&f.layer), [[Some(8), None], [None, None]]);
    // `back`: how many of the last three older actions are taken back before the new edit.
    for back in 0..=3 {
        let mut f =
            Fixture { layer: f.layer_again(), shell: Shell::new(secret(), "again"), frames: HeadlessFrames::new() };
        (0..back).for_each(|_| f.step("session.undo"));
        f.write("a");
        let edit = f.layer.position().order;
        let (stands, redo) = [(8, None), (7, Some(8)), (6, Some(8)), (5, Some(6))][back];
        // The turns alone are left to the moves, with the edit of another record.
        let moves: Vec<u64> = [1, 5, 6, 8].into_iter().filter(|order| *order <= stands).collect();
        let desk: Vec<u64> = [2, 3, 4, 7].into_iter().filter(|order| *order <= stands).chain([edit]).collect();
        assert_eq!(next(&f.layer), [[moves.last().copied(), Some(edit)], [redo, None]], "{back} back");
        for reopened in [false, true] {
            let mut f =
                Fixture { layer: f.layer_again(), shell: Shell::new(secret(), "way"), frames: HeadlessFrames::new() };
            let again = |f: &mut Fixture| {
                if reopened {
                    f.reopen()
                }
            };
            // What was taken back of the turns comes again, and the undone edit of a record that went over does not.
            let turns: Vec<u64> = [6, 8].into_iter().filter(|order| *order > stands).collect();
            for turn in &turns {
                assert_eq!(next(&f.layer)[1][0], Some(*turn), "{back} back");
                f.step("session.redo");
                again(&mut f);
            }
            assert_eq!(next(&f.layer)[1], [None, None]);
            for (i, order) in desk.iter().enumerate().rev() {
                assert_eq!(next(&f.layer)[0], [Some(8), Some(*order)], "{back} back");
                f.step("desk.undo");
                again(&mut f);
                // Each record is as it was before the step, whatever the turns between did.
                let before = if *order == edit { desk[i - 1] as usize } else { *order as usize - 1 };
                let now = kept(&f.layer);
                for (name, value) in &were[before][..3] {
                    assert_eq!(
                        now.iter().find(|(kept, _)| kept == name).map(|(_, value)| value),
                        Some(value),
                        "{order}"
                    );
                }
                assert_eq!(now[3], were[8][3], "the edit of the other record stays");
            }
            for order in moves.iter().chain(&turns).rev() {
                assert_eq!(next(&f.layer)[0], [Some(*order), None]);
                f.step("session.undo");
                again(&mut f);
            }
            assert_eq!((kept(&f.layer), next(&f.layer)), (were[0].clone(), [[None, None], [Some(1), Some(2)]]));
            assert_eq!(f.layer.revision().digest, Fixture::new().layer.revision().digest);
            moves.iter().chain(&turns).for_each(|_| f.step("session.redo"));
            desk.iter().for_each(|_| f.step("desk.redo"));
            assert_eq!(next(&f.layer), [[Some(8), Some(edit)], [None, None]]);
            assert_eq!(f.layer.record("a").map(|value| &value.payload), Some(&text("macro at 12:00")));
        }
    }
}

/// The explore state pauses the turns with their undo and redo, and no edit of the desk with its own.
#[test]
fn explore_leaves_the_edits_of_the_desk_their_undo_and_redo() {
    let mut f = Fixture::new();
    f.commit(&[1]);
    f.write("before");
    f.ok(c600_command::EXPLORE_ROW, object([("on", Value::Bool(true))]));
    f.write("while");
    f.step("desk.undo");
    f.step("desk.undo");
    f.step("desk.redo");
    let page = page(&f.layer, "desk");
    assert_eq!((get(&page, "head.entry"), get(&page, "head.redo.args.hint.target")), (&Value::Int(2), &Value::Int(3)));
    assert!(matches!(f.send(get(&page, "head.undo"), false).status, Status::Committed(_)));
    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
    let undo = f.invoke("session.undo", object([("hint", hint.to_json())]));
    assert_eq!(undo.status.code(), Some(code::COMMITS_PAUSED));
}

#[test]
fn agh05_explore_allows_preview_and_layout_but_pauses_commits() {
    let mut f = Fixture::new();
    f.commit(&[1, 2]);
    f.layout("theme");
    f.ok(c600_command::EXPLORE_ROW, object([("on", Value::Bool(true))]));
    let p = page(&f.layer, "moves");
    for action in ["undo", "partial"] {
        assert_eq!(get(&f.resolve(&p, 1, action), "unavailable"), &text(code::COMMITS_PAUSED));
    }
    assert_eq!(get(&p, "head.start.unavailable"), &text(code::COMMITS_PAUSED));
    assert!(f.layer.availability("operation.preview").is_ok());
    assert_eq!(get(entry(&p, 1), "actions.preview.row"), &text("operation.preview"));
    let preview = f.resolve(&p, 1, "preview");
    assert!(matches!(f.send(&preview, false).status, Status::Running(_)));
    assert_eq!(f.layer.run_jobs(), 1);
    let layout = page(&f.layer, "layout");
    assert!(matches!(f.send(get(&layout, "head.undo"), false).status, Status::Committed(_)));
}

#[test]
fn an_opening_and_reset_replay_and_recovery_exposes_only_the_valid_prefix() {
    let mut f = Fixture::new();
    let args = object([("session", text("s1")), ("confirm", Value::Bool(true))]);
    f.ok("session.new", args.clone());
    f.commit(&[1, 2]);
    f.ok("session.reset", args);
    f.reopen();
    let p = page(&f.layer, "moves");
    assert_eq!(get(entry(&p, 1), "class"), &text("opening"));
    assert_eq!(get(entry(&p, 3), "class"), &text("reset"));
    assert_eq!(get(entry(&p, 3), "witness.event"), &text("e3"));
    let mut store = f.layer.store().clone();
    store.log[2].post.clear();
    let mut opened = CommandLayer::open(kernel(), Table::h08(), secret(), store).unwrap();
    assert!(opened.recovery().is_some());
    let p = page(&opened, "moves");
    assert_eq!(entries(&p).len(), 2);
    assert_eq!(get(&p, "head.entry"), &Value::Int(2));
    assert_eq!(get(&p, "head.undo.unavailable"), &text(code::READ_ONLY_RECOVERY));
    assert_eq!(get(entry(&p, 2), "actions.preview.unavailable"), &text(code::READ_ONLY_RECOVERY));
    assert_eq!(get(&opened.history_action(&select(&p, 2, "copy")).unwrap(), "recipe"), &word(&[1, 2]));
}

#[test]
fn a_crash_during_forward_rollback_keeps_a_durable_prefix_across_layout_steps() {
    use c600_command::Fate;
    let mut f = Fixture::new();
    f.commit(&[1]);
    f.write("note");
    f.commit(&[2]);
    f.older();
    let p = page(&f.layer, "moves");
    assert!(matches!(f.send(get(&p, "head.start"), false).status, Status::Committed(_)));
    let mut store = f.layer.store().clone();
    store.inject.extend([Fate::Durable, Fate::Unknown]);
    f.layer = CommandLayer::open(kernel(), Table::h08(), secret(), store).unwrap();
    let p = page(&f.layer, "moves");
    let forward = f.resolve(&p, 3, "rollback");
    assert_eq!(f.send(&forward, false).status, Status::UnknownOutcome);
    f.reopen();
    f.layout("theme");
    f.reopen();
    let p = page(&f.layer, "moves");
    assert_eq!(get(&p, "rollback.direction"), &text("redo"));
    assert_eq!(get(&p, "rollback.landed"), &Value::Int(1));
    assert_eq!(get(&p, "rollback.of"), &Value::Int(3));
    assert_eq!(get(&p, "rollback.target"), &Value::Int(3));
    assert_eq!(get(&p, "rollback.resume.args.hint.order"), &Value::Int(8));
    assert!(matches!(f.send(get(&p, "rollback.resume"), false).status, Status::Committed(_)));
    assert_eq!(f.layer.head_entry(), Some((3, 1)));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "2,000 entries measured in a release build")]
fn two_thousand_entries() {
    use std::time::Instant;
    let mut f = Fixture::new();
    for i in 0..2000 {
        f.commit(&[1 + i % 1200]);
    }
    let read = |request: &Value| {
        let start = Instant::now();
        let page = f.layer.history_page(request).unwrap();
        let bytes = page.canonical().len();
        let elapsed = start.elapsed();
        (page, bytes, elapsed)
    };
    // Compare equal-sized pages. The byte cap is tested separately.
    let first = request("moves", 100, Value::Null, Value::Null);
    let (mut p, bytes, elapsed) = read(&first);
    println!("FIRST entries={} bytes={bytes} elapsed={elapsed:?}", entries(&p).len());
    let mut count = entries(&p).len();
    while *get(&p, "next") != Value::Null {
        let req = request("moves", 100, get(&p, "next").clone(), get(&p, "reading").clone());
        let (next, bytes, elapsed) = read(&req);
        count += entries(&next).len();
        if *get(&next, "next") == Value::Null {
            println!("LAST entries={} bytes={bytes} elapsed={elapsed:?}", entries(&next).len());
            assert_eq!(get(entries(&next).last().unwrap(), "entry"), &Value::Int(1));
        }
        p = next;
    }
    assert_eq!(count, 2000);
}

// ----- the time and the origin of an entry -----

const NOON: &str = "2026-12-25T11:03:04Z";

fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_798_196_584)
}

fn record_draft(name: &str) -> Value {
    object([("draft", object([("record", text(name))]))])
}

impl Fixture {
    /// The solver's own word under `name`, as `workspace.set` keeps it.
    /// Keeps a word whose block reads (`c600-command/tests/commit_block.rs`) and does not say who made it.
    fn keep(&mut self, name: &str, letters: &[i64]) {
        let payload = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let block = text("{\"author\":\"unknown\"}\n");
        self.ok(RECORD_ROW, object([("record", text(name)), ("payload", payload), ("provenance", block)]));
    }

    fn phase(&mut self, phase: &str, word: (&str, &str)) {
        let args = object([("phase", text(phase)), ("word", object([(word.0, text(word.1))]))]);
        self.ok(solving::EDIT_ROW, args);
    }

    #[track_caller]
    fn origin(&self, history: &str, order: i64, origin: Option<Origin>) {
        let page = page(&self.layer, history);
        let e = entry(&page, order);
        assert_eq!(get(e, "origin"), &origin.map_or(Value::Null, |o| o.to_json()), "entry {order}");
        assert_eq!(get(e, "utc"), &text(NOON), "entry {order}");
    }
}

#[test]
fn every_entry_names_its_time_and_its_origin() {
    let mut f = Fixture::new();
    f.layer.set_wall_clock(noon);
    f.commit(&[1, 2, 3]); // 1
    f.keep("words/mine", &[8]); // 2, no macro: the layer does not guess whose word it is
    f.commit_draft(record_draft("words/mine")); // 3
    f.ok(ONE_KEY_ROW, record_draft("words/mine")); // 4
    f.commit(&[4, 5, 6]); // 5
    f.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(5)), ("move", Value::Int(2))])); // 6
    f.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(5)), ("move", Value::Int(1))])); // 7
    f.layout("theme"); // 8
    f.step("session.undo"); // 9
    f.step("layout.undo"); // 10
    f.protect(&[]); // 11
    let check = |f: &Fixture| {
        for (order, origin) in [
            (1, Some(Origin::Typed)),
            (3, None),
            (4, None),
            (5, Some(Origin::Typed)),
            (6, Some(Origin::Typed.part(2, 3))),
            (7, Some(Origin::Typed.part(1, 3))),
        ] {
            f.origin("moves", order, origin);
        }
        f.origin("layout", 8, Some(Origin::Workspace));
        f.origin("desk", 2, Some(Origin::Workspace));
        assert_eq!(entries(&page(&f.layer, "desk")).len(), 1, "a lock is an entry of no history");
        assert_eq!(f.layer.store().notes[&11].origin, Some(Origin::Workspace));
        assert_eq!(get(&page(&f.layer, "moves"), "unrecorded"), &Value::Null);
        // A step back or forward is no entry. Its note says where the word it moved over came from.
        let notes = &f.layer.store().notes;
        assert_eq!(notes.len(), 11, "one note for each durable action");
        assert_eq!(notes[&9].origin, Some(Origin::Typed.part(1, 3)));
        assert_eq!(notes[&10].origin, Some(Origin::Workspace));
    };
    check(&f);
    let live = [page(&f.layer, "moves"), page(&f.layer, "layout")];
    f.reopen();
    check(&f);
    assert_eq!(
        live.each_ref().map(entries),
        [page(&f.layer, "moves"), page(&f.layer, "layout")].each_ref().map(entries)
    );
}

#[test]
fn an_operation_draft_is_typed_unless_it_holds_a_word_of_another_record() {
    let mut f = Fixture::new();
    f.layer.set_wall_clock(noon);
    f.phase("Prepare", ("text", "word[+1, -2]")); // 1
    f.commit_draft(object([("draft", solving::draft_ref())])); // 2
    f.keep("words/mine", &[8]); // 3
    f.phase("Core", ("record", "words/mine")); // 4
    f.commit_draft(object([("draft", solving::draft_ref())])); // 5
    f.origin("moves", 2, Some(Origin::Typed));
    f.origin("moves", 5, None);
}

/// Nobody is known to have entered a word that the layer proposed again, however its steps are written. A word whose
/// own entry says that the solver made it stays the solver's, and so does a word that no action handed out.
#[test]
fn a_word_that_was_proposed_again_is_not_typed() {
    let mut f = Fixture::new();
    f.layer.set_wall_clock(noon);
    let again = |f: &mut Fixture, order: i64| {
        let page = page(&f.layer, "moves");
        let action = f.resolve(&page, order, "preview");
        f.commit_draft(get(&action, "args").clone());
    };
    f.keep("words/mine", &[8, 9]); // 1
    f.commit_draft(record_draft("words/mine")); // 2
    f.commit(&[1, 2, 3]); // 3
    again(&mut f, 2); // 4
    again(&mut f, 4); // 5
    again(&mut f, 3); // 6
    f.commit(&[1, 2, 3]); // 7
    f.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(7)), ("move", Value::Int(1))])); // 8
    let page = page(&f.layer, "moves");
    assert_eq!(get(&f.resolve(&page, 8, "copy"), "recipe"), &word(&[-3, -2]));
    let steps = [word(&[-3]), word(&[-2])].iter().flat_map(|w| w.as_array().unwrap().to_vec()).collect();
    f.commit_draft(draft_args(&Value::Array(steps))); // 9
    f.phase("Core", ("text", "word[-3, -2]")); // 10
    f.commit_draft(object([("draft", solving::draft_ref())])); // 11
    f.commit(&[-3]); // 12
    for (order, origin) in [
        (2, None),
        (3, Some(Origin::Typed)),
        (4, None),
        (5, None),
        (6, Some(Origin::Typed)),
        (7, Some(Origin::Typed)),
        (8, Some(Origin::Typed.part(1, 3))),
        (9, None),
        (11, None),
        (12, Some(Origin::Turn)),
    ] {
        f.origin("moves", order, origin);
    }
    // What was handed out is remembered for one opening.
    f.reopen();
    f.layer.set_wall_clock(noon);
    f.commit(&[8, 9]); // 13
    f.origin("moves", 13, Some(Origin::Typed));
}

#[test]
fn a_note_that_was_not_written_changes_no_answer_and_is_told_once() {
    let mut f = Fixture::new();
    f.commit(&[1]);
    let mut store = f.layer.store().clone();
    store.refuse_notes = true;
    f.layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
    f.serve();
    f.commit(&[2]);
    f.commit(&[3]);
    let p = page(&f.layer, "moves");
    let told = object([("entries", Value::Int(2)), ("notice", text("Time not recorded."))]);
    assert_eq!(get(&p, "unrecorded"), &told);
    for (order, known) in [(1, true), (2, false), (3, false)] {
        assert_eq!(get(entry(&p, order), "utc") != &Value::Null, known);
        assert_eq!(get(entry(&p, order), "origin") != &Value::Null, known);
    }
    // The partial undo of a word whose origin is not known does not know it either.
    f.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(3)), ("move", Value::Int(0))]));
    assert_eq!(get(entry(&page(&f.layer, "moves"), 4), "origin"), &Value::Null);
    // A clock before 1970 gives no time.
    f.layer.set_wall_clock(|| UNIX_EPOCH - Duration::from_secs(1));
    f.commit(&[4]);
    assert_eq!(get(&page(&f.layer, "moves"), "unrecorded.entries"), &Value::Int(4));
}

#[test]
fn an_action_whose_fate_was_unknown_keeps_the_time_of_its_press() {
    use c600_command::Fate;
    for lands in [true, false] {
        let mut f = Fixture::new();
        let mut store = f.layer.store().clone();
        store.inject.push_back(Fate::Unknown);
        store.unknown_writes = lands;
        f.layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
        f.layer.set_wall_clock(noon);
        let args = object([("orbit", Value::Int(1))]);
        assert_eq!(f.invoke("orbit.switch", args).status, Status::UnknownOutcome);
        assert!(f.layer.store().notes.is_empty(), "nothing is noted before the action is durable");
        f.layer.set_wall_clock(|| noon() + Duration::from_secs(3_600));
        f.layer.restart(secret());
        assert_eq!(f.layer.store().notes.len(), usize::from(lands));
        if lands {
            f.origin("desk", 1, Some(Origin::Workspace));
        }
    }
}
// ----- the state of an earlier entry -----

impl Fixture {
    fn at(&self, entry: u64) -> Value {
        let revision = self.layer.revision();
        object([
            ("session", text(&revision.session)),
            ("epoch", Value::Int(revision.epoch as i64)),
            ("entry", Value::Int(entry as i64)),
        ])
    }

    /// Reads the state after each entry, in an order that goes back and forth, and checks that nothing moved.
    #[track_caller]
    fn read_states(&mut self, states: &[(u64, c600_kernel::Snapshot)]) {
        let still = |f: &Fixture| {
            let store = f.layer.store();
            let moves = page(&f.layer, "moves");
            (f.layer.position(), moves, f.layer.snapshot().digest().to_owned(), store.log.len(), store.epochs.clone())
        };
        let before = still(self);
        for (entry, state) in states.iter().rev().chain(states).chain(states.iter().step_by(3)) {
            let read = self.layer.history_state(&self.at(*entry)).unwrap();
            assert_eq!(read.digest(), state.digest(), "entry {entry}");
            assert!(read.labels() == state.labels(), "entry {entry}");
        }
        assert!(before == still(self), "a read moves nothing");
    }
}

#[test]
fn an_earlier_state_is_read_and_nothing_moves() {
    let mut f = Fixture::new();
    let mut states = vec![(0, f.layer.snapshot().clone())];
    let mut seen = |f: &Fixture| {
        let order = f.layer.position().order;
        assert_eq!(states.last().unwrap().0 + 1, order);
        states.push((order, f.layer.snapshot().clone()));
    };
    f.commit(&[1, 2, 3]);
    seen(&f);
    f.write("note"); // An entry that moves no piece has the state that it left.
    seen(&f);
    f.layout("theme");
    seen(&f);
    f.commit(&[7, -11, 40, 1_200]);
    seen(&f);
    f.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(4)), ("move", Value::Int(1))]));
    seen(&f);
    f.commit(&[9]);
    seen(&f);
    // Two steps back, then another way: entries 5 and 6 are on a branch that was replaced.
    for order in [7, 8] {
        f.step("session.undo");
        let error = f.layer.history_state(&f.at(order)).unwrap_err();
        assert_eq!(error.code, code::REVISION_GONE, "a step back is no entry");
    }
    f.commit(&[21, 22]);
    let states = [&states[..], &[(9, f.layer.snapshot().clone())]].concat();
    f.read_states(&states);
    f.reopen();
    f.read_states(&states);
    let log = f.layer.store().log.clone();
    assert_eq!(states[4].1.digest(), log[3].post, "the digest is the one that the journal recorded");
}

#[test]
fn a_read_is_bound_to_its_session_epoch_and_entry() {
    let mut f = Fixture::new();
    f.commit(&[1]);
    let old = f.at(1);
    let refused = |f: &mut Fixture, request: &Value| f.layer.history_state(request).unwrap_err().code;
    assert!(f.layer.history_state(&old).is_ok());
    assert_eq!(refused(&mut f, &with(old.clone(), "session", text("s2"))), code::UNKNOWN_SESSION);
    let next = f.at(2);
    assert_eq!(refused(&mut f, &next), code::REVISION_GONE);
    for bad in [
        with(old.clone(), "history", text("moves")),
        with(old.clone(), "entry", Value::Int(-1)),
        with(old.clone(), "entry", Value::Null),
        with(old.clone(), "session", Value::Int(1)),
        object([("entry", Value::Int(1))]),
        Value::Null,
    ] {
        assert_eq!(refused(&mut f, &bad), code::ARGUMENT_FORM, "{bad:?}");
    }
    f.reopen();
    assert_eq!(refused(&mut f, &old), code::EPOCH_CHANGED);
    assert!(f.layer.history_state(&f.at(1)).is_ok());
}

/// No retained word leads over a time with Jumble on, so a read behind it starts from a state that is stored. An entry
/// whose pieces stand off the lattice has no such state, and says so.
#[test]
fn a_state_behind_a_jumble_crossing_is_read_from_the_nearest_stored_one() {
    use c600_jumble::{twist::Menu, Context};
    use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
    let context = Arc::new(Context::load(&repository().join("assets")).unwrap());
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let fixture = json::parse(&fixture).unwrap();
    let menu = || Menu::from_record(&context, get(&fixture, "menu")).unwrap();
    let items = menu().for_cap(&context, 0).unwrap();
    let pin = MenuPin { set: menu().identity, order: menu().order };
    let back = |index: usize| {
        let inverse = c600_jumble::q5::transpose(&items[index].matrix);
        items.iter().position(|item| *item.matrix == inverse).unwrap()
    };
    let twist = |f: &Fixture, index: usize| {
        let binding = Binding {
            request: menu_request(&pin.set, &pin.order, index as u64),
            cap: 0,
            operation: Operation::MenuDirect,
            menu: Some(pin.clone()),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!() };
        let cap = fields.remove("cap").unwrap();
        object([("cap", cap), ("letter", Value::Object(fields)), ("revision", f.layer.revision().to_json())])
    };
    let mut f = Fixture::new();
    f.layer.pin_menu(context.clone(), menu()).unwrap();
    let revision = |f: &Fixture| object([("revision", f.layer.revision().to_json())]);
    let retained = |f: &Fixture| (f.layer.position().order, f.layer.snapshot().clone());
    let mut states = vec![(0, f.layer.snapshot().clone())];
    f.commit(&[1, 2]); // 1
    states.push(retained(&f));
    f.ok("jumble.on", revision(&f)); // 2
    f.read_states(&states);
    f.ok("jumble.twist.menu", twist(&f, 1)); // 3
    f.ok("jumble.twist.menu", twist(&f, back(1))); // 4
    f.ok("jumble.off", revision(&f)); // 5
    states.push(retained(&f));
    f.commit(&[30, -4]); // 6
    states.push(retained(&f));
    f.commit(&[5]); // 7
    states.push(retained(&f));
    assert_eq!(states.iter().map(|state| state.0).collect::<Vec<_>>(), [0, 1, 5, 6, 7]);
    let check = |f: &mut Fixture| {
        f.read_states(&states);
        for entry in 2..=4 {
            let error = f.layer.history_state(&f.at(entry)).unwrap_err();
            assert_eq!(error.code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "entry {entry}");
            assert_eq!(error.detail, "This entry was made with Jumble on. Its state cannot be shown with Jumble off.");
        }
    };
    check(&mut f);
    f.step("session.undo");
    check(&mut f);
    let store = f.layer.store().clone();
    f.layer = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, context.clone(), menu()).unwrap();
    assert_eq!(f.layer.recovery(), None);
    check(&mut f);
}

/// Each exit from Jumble is the only way to the entries behind it, and only the newest 16 keep their state, live and
/// after a replay. An entry behind an older one says that its state is gone; the page still lists it.
#[test]
fn only_the_newest_exits_keep_their_state() {
    use c600_jumble::{twist::Menu, Context};
    let context = Arc::new(Context::load(&repository().join("assets")).unwrap());
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let fixture = json::parse(&fixture).unwrap();
    let menu = || Menu::from_record(&context, get(&fixture, "menu")).unwrap();
    let mut f = Fixture::new();
    f.layer.pin_menu(context.clone(), menu()).unwrap();
    let mut states = vec![(0, f.layer.snapshot().clone())];
    for round in 0..18 {
        f.commit(&[round + 1]); // 1, 4, 7 ...
        states.push((f.layer.position().order, f.layer.snapshot().clone()));
        for row in ["jumble.on", "jumble.off"] {
            f.ok(row, object([("revision", f.layer.revision().to_json())]));
        }
        states.push((f.layer.position().order, f.layer.snapshot().clone())); // 3, 6, 9 ...
    }
    let newest = f.layer.history_state(&f.at(54)).unwrap();
    assert!(std::ptr::eq(newest.labels(), f.layer.snapshot().labels()), "the head's own state is not kept twice");
    // Behind the two oldest exits, entries 3 and 6, stand one word each.
    let gone = [3, 4, 6, 7];
    states.retain(|(entry, _)| !gone.contains(entry));
    let check = |f: &mut Fixture| {
        f.read_states(&states);
        for entry in gone {
            let error = f.layer.history_state(&f.at(entry)).unwrap_err();
            assert_eq!(error.code, code::REVISION_GONE, "entry {entry}");
            let detail = "The state of this entry is no longer kept. Only the 16 newest exits from Jumble keep theirs.";
            assert_eq!(error.detail, detail);
        }
        let error = f.layer.history_state(&f.at(5)).unwrap_err();
        assert_eq!(error.code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
        assert_eq!(entries(&page(&f.layer, "moves")).len(), 54);
    };
    check(&mut f);
    let store = f.layer.store().clone();
    f.layer = CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, context.clone(), menu()).unwrap();
    assert_eq!(f.layer.recovery(), None);
    check(&mut f);
}

/// What the record of a long solve costs: `FILM_STEPS` commits (20,000) of `FILM_LETTERS` turns (24) each.
#[test]
#[ignore = "a measurement: cargo test --release --features test-hooks -p c600-command --test history the_record_of -- --ignored --nocapture"]
fn the_record_of_a_long_solve() {
    use c600_command::film::FilmPlace;
    use std::time::Instant;
    let of = |name: &str, usual: i64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (count, letters) = (of("FILM_STEPS", 20_000), of("FILM_LETTERS", 24));
    let mut f = Fixture::new();
    let start = Instant::now();
    for i in 0..count {
        f.commit(&(0..letters).map(|k| 1 + (i * 7 + k * 131) % 1_200).collect::<Vec<_>>());
    }
    println!("{count} steps of {letters} turns: made in {:?}", start.elapsed());
    let store = f.layer.store();
    let history = c600_command::History {
        genesis: store.genesis.clone().unwrap(),
        epochs: vec![],
        transactions: store.log.clone(),
        damaged: None,
    };
    let inputs = c600_command::film::film_inputs(&f.layer, history);
    let start = Instant::now();
    let plan = inputs.plan(0, Default::default(), &mut || false, |entry| entry).unwrap();
    println!("its length and its {} places: {:?}", plan.places.len(), start.elapsed());
    assert_eq!(plan.steps.len() as i64, count);
    let start = Instant::now();
    let tape = inputs.tape(count as u64, &mut || false).unwrap();
    let (mut labels, end) = (tape.start().to_vec(), tape.turn_at(FilmPlace::after(count as u64)));
    println!("its tape with {end} turns in {} bytes: {:?}", tape.bytes(), start.elapsed());
    let start = Instant::now();
    tape.turn(&mut labels, 0, end, &mut || false).unwrap();
    println!("all these turns: {:?}", start.elapsed());
    let start = Instant::now();
    let state = kernel().state_from_labels(labels).unwrap();
    println!("the state and its digest: {:?}", start.elapsed());
    assert_eq!(tape.written(end), Some(state.digest()));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "long sessions measured in a release build")]
fn earlier_states_of_long_sessions() {
    use std::time::Instant;
    for (count, letters) in [(1_000, 1), (1_000, 24), (10_000, 1), (10_000, 24)] {
        let mut f = Fixture::new();
        for i in 0..count {
            f.commit(&(0..letters).map(|k| 1 + (i * 7 + k * 131) % 1_200).collect::<Vec<_>>());
        }
        f.reopen();
        let mut read = |name: &str, entry: i64| {
            let request = f.at(entry as u64);
            let start = Instant::now();
            let state = f.layer.history_state(&request).unwrap();
            println!("{count} entries of {letters}: {name} {entry} {:?}", start.elapsed());
            state
        };
        read("cold, late", count - 10);
        read("warm, the same", count - 10);
        read("warm, the next", count - 9);
        let middle = read("cold, middle", count / 2);
        read("warm, the one before", count / 2 - 1);
        let start = Instant::now();
        kernel().progress(&middle).unwrap();
        println!("solved counts of one state {:?}", start.elapsed());
    }
}
