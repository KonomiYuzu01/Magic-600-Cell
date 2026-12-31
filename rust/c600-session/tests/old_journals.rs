//! Journals written before the desk history (ADR-D01.14; owner, 31 December 2026). A solver's older solve must open with
//! the state, the two histories and the undo and redo that it had: the new history is of new actions alone.
//!
//! `data/old-journals/*.json` holds two journals as the code before the change wrote them, frame by frame, the record
//! objects that they cite, and what that code read of them: where the session stands after each action, what its lists of
//! the two histories say, and every state that its undo and redo reach from there. The start state's object is the solved
//! state's, which the test writes itself.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use c600_command::{
    draft_args, CommandLayer, Direction, Error, HeadlessFrames, HistoryPosition, JobOutput, Kind, Overlay, Provenance,
    Receipt, RecordValue, Secret, Shell, Status, Table,
};
use c600_kernel::json::{self, object, Value};
use c600_kernel::ProtectedSet;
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
        let hint = match row.starts_with("layout.") {
            true => self.layer.layout_hint(direction),
            false => self.layer.undo_hint(direction),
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
        match row.starts_with("layout.") {
            true => self.layer.layout_hint(direction).is_some(),
            false => self.layer.undo_hint(direction).is_some(),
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

/// An older solve opens with the state, the records, the locks, the lists and the undo and redo that it had, after each
/// of its actions and through every step of both histories.
#[test]
fn an_older_solve_keeps_its_states_its_histories_and_its_undo_and_redo() {
    for name in SOLVES {
        let (journal, then) = fixture(name);
        assert_eq!(differs(name, &journal.read(), &then), None);
    }
}

// ----- how the fixtures were made -----

/// Writes the two fixtures. It ran once, on the code before the desk history; run later, it would keep what the later
/// code writes.
#[test]
#[ignore = "writes the fixtures"]
fn write_the_fixtures() {
    for (name, solve) in SOLVES.into_iter().zip([a_draft_between_commits as fn(&mut Maker), both_lists_and_a_tool]) {
        let mut maker = Maker::new();
        solve(&mut maker);
        let journal = maker.journal();
        let read = journal.read();
        let kept =
            [("frames", Value::Array(journal.frames)), ("objects", Value::Array(journal.objects)), ("read", read)];
        std::fs::create_dir_all(file(name).parent().unwrap()).unwrap();
        std::fs::write(file(name), lines(&object(kept))).unwrap();
    }
}

/// The canonical form with a line break after each member of the three lists, which the diff of a fixture can show.
fn lines(kept: &Value) -> String {
    let field = |name: &str| kept.get(name).unwrap();
    let list = |name: &str| {
        let items: Vec<String> = field(name).as_array().unwrap().iter().map(Value::canonical).collect();
        format!("\"{name}\":[\n{}\n]", items.join(",\n"))
    };
    format!("{{{},\n{},\n\"read\":{}}}\n", list("frames"), list("objects"), field("read").canonical())
}

struct Maker {
    disk: MemDisk,
    solve: Solve,
    frames: HeadlessFrames,
}

fn letters(moves: &[i64]) -> Value {
    Value::Array(moves.iter().copied().map(Value::Int).collect())
}

fn recipe(moves: &[i64]) -> Value {
    Value::Array(vec![object([("kind", text("word")), ("moves", letters(moves))])])
}

impl Maker {
    fn new() -> Maker {
        let disk = MemDisk::new();
        let (k, store) = (common::kernel(), JournalStore::create(Box::new(disk.clone())).unwrap());
        let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
        let mut layer = CommandLayer::new(k.clone(), table, secret, store, "solve", k.solved(), ProtectedSet::none());
        serve(&mut layer);
        Maker {
            disk,
            solve: Solve { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") },
            frames: HeadlessFrames::new(),
        }
    }

    /// The program ends and starts again.
    fn again(&mut self) {
        self.solve = open(&self.disk);
        self.frames = HeadlessFrames::new();
    }

    fn commit(&mut self, moves: &[i64]) {
        self.commit_draft(draft_args(&recipe(moves)));
    }

    fn commit_draft(&mut self, args: Value) {
        let solve = &mut self.solve;
        let Status::Running(id) = solve.press("operation.preview", args).status else { panic!("no preview") };
        assert_eq!(solve.layer.run_jobs(), 1);
        self.frames.present(&mut solve.shell, &mut solve.layer, id).unwrap();
        solve.ok("operation.execute", object([("preview", number(id))]));
    }

    /// Writes a word in a phase of the operation's draft.
    fn edit(&mut self, phase: &str, moves: &[i64]) {
        let word = object([("recipe", recipe(moves))]);
        self.solve.ok("operation.phase.edit", object([("phase", text(phase)), ("word", word)]));
    }

    fn save(&mut self, name: &str, moves: &[i64]) {
        let word = object([("recipe", recipe(moves))]);
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        self.solve.ok("macro.save", object(args));
    }

    fn lock(&mut self, orbits: &[i64]) {
        let args = object([("confirm", Value::Bool(true)), ("orbits", letters(orbits))]);
        self.solve.ok("protection.orbit.set", args);
    }

    /// Runs a row that a program serves, which writes the record `name`.
    fn tool(&mut self, row: &str, args: Value, name: &str, payload: &str) {
        let layer = &mut self.solve.layer;
        let Status::Running(job) = self.solve.shell.invoke(layer, row, args).unwrap().status else { panic!("no job") };
        assert_eq!(layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text(payload), provenance: "{\"author\":\"unknown\"}\n".into() };
        let output = JobOutput { value: Value::Null, views: Vec::new(), records: [(name.into(), record)].into() };
        let done = layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{row}: {:?}", done.status);
    }

    fn theme(&mut self, family: &str) {
        self.tool("theme.select", object([("family", text("dawn"))]), "theme", family);
    }

    fn journal(&self) -> Journal {
        let payloads = journal::scan(&self.disk.durable("journal").unwrap()).payloads;
        let frames: Vec<Value> = payloads.iter().map(|payload| json::parse(payload).unwrap()).collect();
        let mut names = Vec::new();
        frames.iter().for_each(|payload| cited(payload, &mut names));
        names.sort();
        names.dedup();
        let bytes = |name: &String| self.disk.durable(&format!("objects/{name}")).unwrap();
        let objects = names.iter().map(|name| json::parse(&bytes(name)).unwrap()).collect();
        Journal { frames, objects }
    }
}

/// The record objects that a frame cites.
fn cited(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Object(fields) if fields.len() == 1 && fields.contains_key("object") => {
            names.push(fields["object"].as_str().unwrap().to_owned());
        }
        Value::Object(fields) => fields.values().for_each(|value| cited(value, names)),
        Value::Array(items) => items.iter().for_each(|value| cited(value, names)),
        _ => {}
    }
}

/// Draft edits, a macro, a lock and a policy between commits, with undo and redo over all of them; at the end the draft
/// stands half taken back.
fn a_draft_between_commits(m: &mut Maker) {
    m.edit("Prepare", &[1, 2]);
    m.edit("Core", &[3, -7, 12]);
    m.commit_draft(object([("draft", c600_command::solving::draft_ref())]));
    m.edit("Core", &[5]);
    m.save("cycle", &[3, -7, 12]);
    m.solve.step("session.undo");
    m.solve.step("session.undo");
    m.solve.step("session.undo");
    m.solve.step("session.redo");
    m.solve.step("session.redo");
    m.solve.step("session.redo");
    m.again();
    m.lock(&[3]);
    m.commit(&[1, -1]);
    m.solve.step("session.undo");
    m.solve.step("session.undo");
    m.solve.step("session.redo");
    m.solve.ok("protection.policy.set", object([("confirm", Value::Bool(true)), ("policy", text("strict"))]));
    m.edit("Cleanup", &[9]);
    m.solve.step("session.undo");
    m.solve.step("session.undo");
    m.solve.step("session.undo");
    m.commit(&[4, 4]);
    m.edit("Prepare", &[2]);
    m.edit("Core", &[8, 8]);
    m.edit("Cleanup", &[-8]);
    m.again();
    m.solve.step("session.undo");
    m.solve.step("session.undo");
}

/// Commits, themes, a solver's own tool, a record, a step back inside a word and a way back over several entries, with
/// both histories open to their redo at the end.
fn both_lists_and_a_tool(m: &mut Maker) {
    m.commit(&[1, 2, 3]);
    m.theme("dawn");
    m.tool("tool.m.keep", object([]), "words/kept", "one");
    m.solve.step("session.undo");
    m.solve.step("session.redo");
    m.theme("dusk");
    m.solve.step("layout.undo");
    m.edit("Core", &[6, 6]);
    let (payload, block) = (letters(&[8]), text("{\"author\":\"unknown\"}\n"));
    m.solve.ok("workspace.set", object([("payload", payload), ("provenance", block), ("record", text("words/mine"))]));
    m.commit(&[4, 5, 6]);
    let entry = m.solve.layer.head_entry().unwrap().0;
    m.solve.ok("session.undo.partial", object([("entry", number(entry)), ("move", Value::Int(2))]));
    m.again();
    m.solve.step("layout.redo");
    m.tool("tool.m.keep", object([]), "words/kept", "two");
    m.save("turn", &[10, -10, 11]);
    let page = m.solve.page("moves");
    let entries = page.get("entries").unwrap().as_array().unwrap();
    let first = entries.last().unwrap().get("actions").unwrap().get("rollback").unwrap();
    let args = first.get("args").unwrap().clone();
    m.solve.ok("session.rollback", args);
    for _ in 0..3 {
        m.solve.step("session.redo");
    }
    m.solve.step("layout.undo");
}
