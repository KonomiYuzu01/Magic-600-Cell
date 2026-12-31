//! Journals written before the desk history (ADR-D01.14; owner, 31 December 2026). A solver's older solve must open with
//! the state, the two histories and the undo and redo that it had: the new history is of new actions alone.
//!
//! `data/old-journals/*.json` holds two journals as the code before the change wrote them, frame by frame, the record
//! objects that they cite, and what that code read of them: where the session stands after each action, what its lists of
//! the two histories say, and every state that its undo and redo reach from there. The start state's object is the solved
//! state's, which the test writes itself. The first version of this file, of the last commit before the change, holds the
//! code that wrote them (`write_the_fixtures`); run now, it would keep what the later code writes. A third journal,
//! `an-arrangement-by-hand`, holds no such reading: `backup.rs` compares its solve, its copy and its log.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use c600_command::{
    CommandLayer, Direction, Error, HeadlessFrames, HistoryPosition, Kind, Overlay, Provenance, Receipt, Secret, Shell,
    Status, Table,
};
use c600_kernel::json::{self, object, Value};
use c600_session::disk::MemDisk;
use c600_session::{journal, JournalStore};

const SECRET: [u8; 32] = [7; 32];
/// The two journals.
const SOLVES: [&str; 2] = ["a-draft-between-commits", "both-lists-and-a-tool"];

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
}

fn serve(layer: &mut CommandLayer<JournalStore>) {
    layer.set_provenance(Box::new(Reader));
    let overlay = |entry: &str| Overlay { module: "tools/design".into(), entry: entry.into() };
    layer.serve_row("theme.select", overlay("theme")).unwrap();
    layer.register_overlay("tool.m.keep", Kind::Workspace, &[], overlay("keep")).unwrap();
}

fn open(disk: &MemDisk) -> Solve {
    disk.end_holder();
    let store = JournalStore::open(Box::new(disk.clone())).expect("the journal opens");
    let table = Table::h08().with_drafts();
    let mut layer = match CommandLayer::open(common::kernel(), table, Secret::fixed(SECRET), store) {
        Ok(layer) => layer,
        Err(error) => panic!("the session does not reopen: {error:?}"),
    };
    assert_eq!(layer.recovery(), None, "it opens read-only");
    serve(&mut layer);
    Solve { layer, shell: Shell::new(Secret::fixed(SECRET), "again") }
}

impl Solve {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    #[track_caller]
    fn ok(&mut self, row: &str, args: Value) {
        let receipt = self.press(row, args);
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
    }

    /// Steps the history of `row` once.
    #[track_caller]
    fn step(&mut self, row: &str) {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        let hint = match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction),
            Some("desk") => self.layer.desk_hint(direction),
            _ => self.layer.undo_hint(direction),
        };
        let hint = hint.unwrap_or_else(|| panic!("{row} has no target"));
        self.ok(row, object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
    }

    /// The newest entries of a history's list, all that a page takes.
    fn page(&self, history: &str) -> Value {
        let request = parse(&format!(r#"{{"at": null, "before": null, "history": "{history}", "limit": 200}}"#));
        self.layer.history_page(&request).unwrap()
    }
}

/// Where a session stands: its state, what is locked, every record's value and where its histories stand.
fn stands(solve: &Solve) -> Value {
    let layer = &solve.layer;
    let target = |of: Option<u64>| of.map_or(Value::Null, number);
    let side = |at: HistoryPosition| {
        Value::Array(vec![number(at.undo), number(at.redo), target(at.undo_target), target(at.redo_target)])
    };
    let at = layer.position();
    let records: BTreeMap<String, Value> = names(solve)
        .into_iter()
        .map(|name| {
            let value = layer.record(&name).map_or(Value::Null, |value| text(&digest(&value.to_json())));
            (name, value)
        })
        .collect();
    object([
        ("state", text(&at.revision.digest)),
        ("order", number(at.order)),
        ("moves", side(at.moves)),
        ("layout", side(at.layout)),
        ("orbits", Value::Array(layer.protected().orbits().iter().map(|&orbit| number(orbit as u64)).collect())),
        ("policy", text(c600_command::policy_name(layer.policy()))),
        ("records", Value::Object(records)),
    ])
}

fn digest(value: &Value) -> String {
    c600_digest::sha256_hex(value.canonical().as_bytes())
}

/// The records that the journal of `solve` wrote.
fn names(solve: &Solve) -> Vec<String> {
    let history = solve.layer.store().history_reader().history().unwrap();
    let writes = history.transactions.iter().flat_map(|t| t.record.iter().chain(&t.records));
    let mut names: Vec<String> = writes.map(|write| write.name.clone()).collect();
    names.sort();
    names.dedup();
    names
}

/// What a list says of its entries: their number, class, row, state and what ended them, and the rows that step it.
fn listed(solve: &Solve, history: &str) -> Value {
    let page = solve.page(history);
    let field = |value: &Value, name: &str| value.get(name).cloned().unwrap();
    let entry = |e: &Value| {
        let of = ["entry", "class", "row", "state", "ended_by", "letters"].map(|name| field(e, name));
        Value::Array(of.to_vec())
    };
    let way = |name: &str| {
        let action = field(&field(&page, "head"), name);
        Value::Array(vec![
            action.get("row").cloned().unwrap_or(Value::Null),
            action.get("confirm").cloned().unwrap_or(Value::Null),
        ])
    };
    object([
        ("entries", Value::Array(page.get("entries").unwrap().as_array().unwrap().iter().map(entry).collect())),
        ("undo", way("undo")),
        ("redo", way("redo")),
    ])
}

/// A journal as a fixture keeps it: the payload of each frame, and the record objects that the frames cite.
struct Journal {
    frames: Vec<Value>,
    objects: Vec<Value>,
}

impl Journal {
    /// A disk that holds the first `frames` frames.
    fn disk(&self, frames: usize) -> MemDisk {
        let disk = MemDisk::new();
        let bytes = self.frames[..frames].iter().flat_map(|payload| journal::frame(payload.canonical().as_bytes()));
        disk.overwrite("journal", &bytes.collect::<Vec<u8>>());
        let solved = common::kernel().solved();
        let labels: Vec<u8> = solved.labels().iter().flat_map(|label| label.to_le_bytes()).collect();
        disk.overwrite(&format!("objects/{}", solved.digest()), &labels);
        for object in &self.objects {
            disk.overwrite(&format!("objects/{}", digest(object)), object.canonical().as_bytes());
        }
        disk
    }

    /// What the code reads of the journal: the session after each of its actions, its lists, and every state that the
    /// undo of each history reaches down to the start and the redo from there up to the end.
    fn read(&self) -> Value {
        let action = |payload: &Value| payload.get("transaction").is_some();
        let actions = (0..self.frames.len()).filter(|&at| action(&self.frames[at]));
        let after = actions.map(|at| stands(&open(&self.disk(at + 1)))).collect();
        let mut ways = BTreeMap::new();
        for history in ["session", "layout"] {
            let mut solve = open(&self.disk(self.frames.len()));
            for way in ["undo", "redo"] {
                let row = format!("{history}.{way}");
                let mut steps = Vec::new();
                while solve.has(&row) {
                    solve.step(&row);
                    steps.push(stands(&solve));
                }
                ways.insert(row, Value::Array(steps));
            }
        }
        let solve = open(&self.disk(self.frames.len()));
        object([
            ("after", Value::Array(after)),
            ("moves", listed(&solve, "moves")),
            ("layout", listed(&solve, "layout")),
            ("ways", Value::Object(ways)),
        ])
    }
}

impl Solve {
    fn has(&self, row: &str) -> bool {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction).is_some(),
            Some("desk") => self.layer.desk_hint(direction).is_some(),
            _ => self.layer.undo_hint(direction).is_some(),
        }
    }
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/old-journals").join(format!("{name}.json"))
}

fn fixture(name: &str) -> (Journal, Value) {
    let kept = std::fs::read(file(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let kept = json::parse(&kept).unwrap();
    let list = |field: &str| kept.get(field).unwrap().as_array().unwrap().to_vec();
    (Journal { frames: list("frames"), objects: list("objects") }, kept.get("read").unwrap().clone())
}

/// The first place where two readings differ.
fn differs(at: &str, now: &Value, then: &Value) -> Option<String> {
    match (now, then) {
        (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => {
            a.iter().find_map(|(key, value)| differs(&format!("{at}.{key}"), value, &b[key]))
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            a.iter().zip(b).enumerate().find_map(|(i, (a, b))| differs(&format!("{at}[{i}]"), a, b))
        }
        _ => (now != then).then(|| format!("{at}: {} now, {} then", now.canonical(), then.canonical())),
    }
}

/// An orbit that was locked before there were layers is judged and refused as it was, word for word, and stands among the
/// layers by its number. The solve had no layer, and closing one beside it changes nothing of that.
#[test]
fn an_older_solves_locked_orbit_refuses_as_it_did() {
    let (journal, _) = fixture(SOLVES[0]);
    let number_of = |frame: &Value| frame.get("transaction").and_then(|t| t.get("order")).and_then(Value::as_i64);
    let frames = |order: i64| journal.frames.iter().position(|frame| number_of(frame) == Some(order)).unwrap() + 1;
    let k = common::kernel();
    let moves = |rotation: i32, orbit: i32| {
        let (from, to) = k.letter_pairs(rotation).unwrap();
        let of = |slot: i32| k.position_orbits()[k.slot_positions()[slot as usize] as usize];
        from.iter().zip(to).any(|(from, to)| from != to && of(*from) == orbit)
    };
    assert!(moves(1, 3), "the turn moves the locked orbit");
    // After action 12 orbit 3 is locked under Net, and after action 18 under Strict.
    for (order, policy) in [(12, "net"), (18, "strict")] {
        for layer in [false, true] {
            let (mut solve, mut shown) = (open(&journal.disk(frames(order))), HeadlessFrames::new());
            assert_eq!(c600_command::policy_name(solve.layer.policy()), policy);
            if layer {
                let holds = parse(r#"{"groups": [], "orbits": [], "pieces": [], "places": [177119]}"#);
                let kept = object([("name", text("Far")), ("holds", holds), ("on", Value::Bool(true))]);
                solve.ok("protection.layer.save", kept);
            }
            let word = object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(1)]))]);
            let preview = solve.press("operation.preview", c600_command::draft_args(&Value::Array(vec![word]))).status;
            let Status::Running(id) = preview else { panic!("{policy}: {preview:?}") };
            assert_eq!(solve.layer.run_jobs(), 1);
            shown.present(&mut solve.shell, &mut solve.layer, id).unwrap();
            let refused = solve.press("operation.execute", object([("preview", number(id))])).status;
            let Status::Refused(error) = refused else { panic!("{policy}: {refused:?}") };
            let said = object([
                ("code", text("KN2:protection.orbit_would_move")),
                ("detail", text(c600_kernel::PROTECTED_MESSAGE)),
            ]);
            assert_eq!(error.to_json(), said, "{policy}");
            let locks = solve.layer.solve_locks(&object([])).unwrap();
            let locks = locks.get("layers").and_then(Value::as_array).unwrap();
            let single = locks.last().unwrap();
            assert_eq!((locks.len(), single.get("name")), (1 + usize::from(layer), Some(&text("O03"))));
            assert_eq!((single.get("layer"), single.get("orbit")), (Some(&Value::Null), Some(&number(3))));
        }
    }
}

/// An older solve opens with the state, the records, the locks, the lists and the undo and redo that it had, after each
/// of its actions and through every step of both histories.
#[test]
fn an_older_solve_keeps_its_states_its_histories_and_its_undo_and_redo() {
    for name in SOLVES {
        let (journal, then) = fixture(name);
        assert_eq!(differs(name, &journal.read(), &then), None);
    }
}

/// An older solve goes on in this build. Its new edits are steps of the desk, its older ones stay steps of the moves, and
/// no step is lost, doubled or thrown away: all of them undone, the session stands where the code before the change came
/// to when it undid all that it had written.
#[test]
fn an_older_solve_goes_on_with_a_history_of_the_desk() {
    for name in SOLVES {
        let (journal, then) = fixture(name);
        let disk = journal.disk(journal.frames.len());
        let mut solve = open(&disk);
        let (before, older) = (stands(&solve), solve.layer.position());
        let redo = older.moves.redo;
        assert_eq!((older.desk.undo, older.desk.redo), (0, 0), "{name}: an older journal has no steps of the desk");

        let word = |moves: &str| parse(&format!(r#"{{"recipe": [{{"kind": "word", "moves": {moves}}}]}}"#));
        solve.ok("operation.phase.edit", object([("phase", text("Core")), ("word", word("[11, 12]"))]));
        solve.ok("operation.phase.edit", object([("phase", text("Core")), ("word", word("[13]"))]));
        let args = [("confirm", Value::Bool(true)), ("name", text("a new one")), ("word", word("[3, 4]"))];
        solve.ok("macro.save", object(args));
        let at = solve.layer.position();
        let steps = older.moves.undo + 3;
        assert_eq!(at.moves.undo + at.desk.undo, steps, "{name}: every step stands in one history");
        assert!(at.desk.undo >= 3 && at.moves.redo <= redo, "{name}: {at:?}");
        let commits = |solve: &Solve| {
            let page = solve.page("moves");
            let entries = page.get("entries").unwrap().as_array().unwrap().to_vec();
            let undone = |e: &Value| {
                let is = |name: &str, what: &str| e.get(name).and_then(Value::as_str) == Some(what);
                is("state", "undone") && !is("class", "record") && !is("class", "workspace")
            };
            entries.iter().filter(|e| undone(e)).count()
        };
        let waiting = commits(&open(&journal.disk(journal.frames.len())));
        assert_eq!(commits(&solve), waiting, "{name}: no redo of a turn was thrown away");

        let now = stands(&solve);
        let mut again = open(&disk);
        assert_eq!(differs(name, &stands(&again), &now), None);
        // The three new steps taken back, the solve stands as it did.
        (0..3).for_each(|_| again.step("desk.undo"));
        for field in ["state", "orbits", "policy"] {
            assert_eq!(stands(&again).get(field), before.get(field), "{name}: {field}");
        }
        let written = |of: &Value| of.get("records").and_then(Value::as_object).unwrap().clone();
        let (now, stood) = (written(&stands(&again)), written(&before));
        assert!(stood.iter().all(|(record, value)| now.get(record) == Some(value)), "{name}: {now:?} {stood:?}");
        // And everything taken back, in this build and in the one before.
        for row in ["desk.undo", "session.undo", "layout.undo"] {
            while again.has(row) {
                again.step(row);
            }
        }
        let undone = |row: &str| then.get("ways").unwrap().get(row).unwrap().as_array().unwrap().last().cloned();
        let end = undone("session.undo").unwrap();
        for field in ["state", "orbits", "policy"] {
            assert_eq!(stands(&again).get(field), end.get(field), "{name}: {field} at the start");
        }
        assert!(written(&stands(&again)).values().all(|value| *value == Value::Null), "{name}");
    }
}
