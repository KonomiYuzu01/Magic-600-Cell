// Each test file takes what it needs.
#![allow(dead_code)]

use c600_command::customisation::{self, Change, Origin, Run};
use c600_command::{
    draft_args, identity_json, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, Fate, HeadlessFrames, ImportPlan,
    JobOutput, LogFormat, Overlay, Provenance, Receipt, RecordValue, Recorder, Reserved, Secret, Shell, Status, Table,
};
use c600_digest::sha256_hex;
use c600_jumble::{
    twist::{Menu, Twist},
    Context,
};
pub use c600_kernel::json::{self, object, Value};
use c600_kernel::{
    request::{menu_request, Binding, MenuPin, Operation},
    Kernel,
};
use c600_session::{
    command_store::SessionDisk,
    disk::{Disk, FsDisk},
    JournalStore, NOTES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::{fs, io};

#[path = "../../../c600-command/tests/older/mod.rs"]
mod older;

pub struct Copy {
    pub root: PathBuf,
    pub folder: PathBuf,
}
impl Copy {
    pub fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("k2-a-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { folder: root.join("closed"), root }
    }

    pub fn judge(&self, expect: &Value, exit: i32) -> Value {
        let before = tree(&self.folder);
        let seal = self.root.join("expect.json");
        let out = self.root.join("out.json");
        fs::write(&seal, expect.canonical()).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_c600-k2-judge"))
            .arg("replay")
            .arg(&self.folder)
            .arg("--expect")
            .arg(&seal)
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(before, tree(&self.folder), "evidence changed");
        let written = fs::read_to_string(&out).unwrap();
        let report = json::parse(written.as_bytes()).unwrap();
        fs::remove_file(out).unwrap();
        // Neither may name a folder of the machine, and the copy's own is one.
        let private = self.root.file_name().unwrap().to_str().unwrap();
        assert!(!written.contains(private), "a folder in the report");
        assert!(!String::from_utf8_lossy(&result.stderr).contains(private), "a folder on stderr");
        assert_eq!(result.status.code(), Some(exit), "{}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(v(&report, "exit"), &Value::Int(exit as i64));
        if exit == 0 {
            let mut actions = 0;
            for row in v(&report, "entries").as_array().unwrap() {
                assert_eq!(v(row, "first_difference"), &Value::Null);
                if row.get("number").is_some() {
                    actions += 1;
                    assert_eq!(v(row, "number"), &Value::Int(actions));
                    assert_eq!(v(row, "caller"), &text("shell"));
                    assert_eq!(v(row, "before"), v(row, "recorded_before"));
                    assert_eq!(v(row, "after"), v(row, "recorded_after"));
                }
            }
            assert_eq!(v(expect, "length"), &Value::Int(actions));
        } else {
            assert_ne!(v(&report, "first_difference"), &Value::Null);
        }
        report
    }
}
impl Drop for Copy {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

pub fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            files.insert(p.clone(), String::new());
            files.extend(tree(&p));
        } else {
            files.insert(p.clone(), c600_digest::sha256_hex(&fs::read(p).unwrap()));
        }
    }
    files
}

pub fn actions(report: &Value) -> Vec<&Value> {
    v(report, "entries").as_array().unwrap().iter().filter(|r| r.get("number").is_some()).collect()
}

pub fn change<'a>(value: &'a mut Value, key: &str) -> &'a mut Value {
    let Value::Object(fields) = value else { panic!() };
    fields.get_mut(key).unwrap()
}

/// Rewrites action `order` of a closed copy, with its frame and its note as whole as the product would write them.
pub fn forge(copy: &Copy, order: i64, edit: impl Fn(&mut Value)) {
    let (path, notes) = (copy.folder.join("journal"), copy.folder.join("notes"));
    let (mut frames, mut lines) = (Vec::new(), fs::read_to_string(&notes).unwrap());
    for payload in c600_session::journal::scan(&fs::read(&path).unwrap()).payloads {
        let mut record = json::parse(&payload).unwrap();
        if record.get("transaction").is_some_and(|tx| v(tx, "order") == &Value::Int(order)) {
            edit(change(&mut record, "transaction"));
            lines = lines.replace(&sha256_hex(&payload), &sha256_hex(record.canonical().as_bytes()));
        }
        frames.extend(c600_session::journal::frame(record.canonical().as_bytes()));
    }
    fs::write(path, frames).unwrap();
    fs::write(notes, lines).unwrap();
}

pub fn text(s: &str) -> Value {
    Value::String(s.into())
}
pub fn v<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap()
}

pub fn ints(list: &[i64]) -> Value {
    Value::Array(list.iter().copied().map(Value::Int).collect())
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
pub fn kernel() -> Arc<Kernel> {
    static K: OnceLock<Arc<Kernel>> = OnceLock::new();
    K.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}
fn ctx() -> Arc<Context> {
    static C: OnceLock<Arc<Context>> = OnceLock::new();
    C.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}
/// The pieces of a solved puzzle that a turn of `cap` takes along. Some turn in their places, where no sticker shows it.
pub fn part(cap: usize) -> BTreeSet<u64> {
    ctx().model.cap_members(cap).iter().map(|&piece| piece as u64).collect()
}
fn fixture() -> &'static Value {
    static F: OnceLock<Value> = OnceLock::new();
    F.get_or_init(|| {
        json::parse(&fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap()
    })
}
pub fn jumble_pin() -> Value {
    identity_json(&ctx().identity(Some(&menu())))
}
fn menu() -> Menu {
    Menu::from_record(&ctx(), v(fixture(), "menu")).unwrap()
}
fn secret() -> Secret {
    Secret::fixed([7; 32])
}

struct Reader;
impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let part =
            |block: &String| object([("role", text("content")), ("sha256", text(&sha256_hex(block.as_bytes())))]);
        let block = object([
            ("author", text("own")),
            ("block", text("fp17/1")),
            ("declassified", Value::Array(vec![])),
            ("depends", object([("read_state", text("no"))])),
            ("legacy", Value::Null),
            ("parts", Value::Array(parts.iter().map(part).collect())),
            ("pick", Value::Null),
            ("producer", object([("kind", text("manual"))])),
            ("profile", text("none")),
        ]);
        Ok(block.canonical() + "\n")
    }
}

/// The folder of a solve. The next write to the notes fails once a fault is set, after as many of its bytes landed as
/// the fault says of its length.
struct Folder {
    disk: FsDisk,
    fault: Fault,
}
type Fault = Arc<Mutex<Option<fn(usize) -> usize>>>;

impl Disk for Folder {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.disk.read(name)
    }
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.disk.read_start(name, limit)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let fault = if name == NOTES { self.fault.lock().unwrap().take() } else { None };
        let Some(landed) = fault else { return self.disk.append(name, bytes) };
        self.disk.append(name, &bytes[..landed(bytes.len())])?;
        Err(io::Error::other("injected"))
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.disk.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.disk.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.disk.sync(name)
    }
    fn lock(&mut self) -> io::Result<()> {
        self.disk.lock()
    }
}

/// The orders of the actions whose origin the product knows when it opens the folder.
pub fn known(folder: &Path) -> Vec<i64> {
    let mut store = JournalStore::open(Box::new(SessionDisk::existing(folder).unwrap())).unwrap();
    c600_command::Store::notes(&mut store).into_iter().filter(|(_, n)| n.origin.is_some()).map(|n| n.0 as i64).collect()
}

/// A document service that has checked one log.
struct Checked(ImportPlan);

impl Documents for Checked {
    fn create(&mut self, _: DocumentKind) -> Result<Value, Error> { unreachable!() }
    fn open(&mut self, _: &str) -> Result<Value, Error> { unreachable!() }
    fn save(&mut self, _: &str) -> Result<Value, Error> { unreachable!() }
    fn save_as(&mut self, _: &str, _: &str) -> Result<Value, Error> { unreachable!() }
    fn compile(&mut self, _: &str) -> Result<Value, Error> { unreachable!() }
    fn close(&mut self, _: &str, _: bool) -> Result<Value, Error> { unreachable!() }
    fn check(&mut self, _: &str) -> Result<Value, Error> { unreachable!() }
    fn reserve(&mut self, _: LogFormat, _: &str) -> Result<Reserved, Error> { unreachable!() }
    fn export_reserved(&mut self, _: &Reserved) -> Result<Value, Error> { unreachable!() }
    fn import_plan(&mut self, _: &CheckedFile) -> Result<ImportPlan, Error> { Ok(self.0.clone()) }
    fn checkpoint(&mut self) -> Result<String, Error> { Ok("session.checkpoint-1".into()) }
    fn exit(&mut self) -> Result<Value, Error> { unreachable!() }
}

pub struct Solve {
    pub layer: CommandLayer<JournalStore>,
    shell: Shell,
    menu: Menu,
    folder: PathBuf,
    fault: Fault,
    pub versions: BTreeMap<String, i64>,
    /// The recording in the making, and the actions in it that its steps do not tell: each turn with its word, and what a
    /// job wrote at its end.
    tape: Option<(older::Tape, BTreeMap<String, (u64, Value)>)>,
}

impl Solve {
    pub fn new(folder: &Path) -> Self {
        Self::named(folder, "proof-a")
    }

    pub fn named(folder: &Path, session: &str) -> Self {
        let fault = Fault::default();
        let disk = Folder { disk: FsDisk::new(folder).unwrap(), fault: fault.clone() };
        let disk = SessionDisk::lock_disk(Box::new(disk)).unwrap();
        let store = JournalStore::create(Box::new(disk)).unwrap();
        let mut layer = CommandLayer::new(
            kernel(),
            Table::h08().with_drafts(),
            secret(),
            store,
            session,
            kernel().solved(),
            kernel().protected_set(&[]).unwrap(),
        );
        layer.pin_menu(ctx(), menu()).unwrap();
        layer.set_provenance(Box::new(Reader));
        layer.set_recorder(Box::new(layer.store().recorder())).unwrap();
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        Self {
            layer,
            shell: Shell::new(secret(), "test"),
            menu: menu(),
            folder: folder.into(),
            fault,
            versions: BTreeMap::new(),
            tape: None,
        }
    }

    /// The commands of the host that makes a practice copy.
    pub fn starting(mut self) -> Self {
        self.shell = Shell::new(secret(), "start");
        self
    }

    /// The host's opening of a solve.
    pub fn resume(&mut self) {
        let args = object([("session", text("proof-a"))]);
        let receipt = self.shell.invoke(&mut self.layer, "session.resume", args).unwrap();
        assert!(matches!(receipt.status, Status::Accepted), "{:?}", receipt.status);
    }

    pub fn reopen(self) -> Self {
        let Self { layer, folder, fault, versions, .. } = self;
        drop(layer);
        Self { fault, versions, ..Self::open(&folder) }
    }

    pub fn open(folder: &Path) -> Self {
        let store = JournalStore::open(Box::new(SessionDisk::existing(folder).unwrap())).unwrap();
        let mut layer =
            CommandLayer::open_with_menu(kernel(), Table::h08().with_drafts(), secret(), store, ctx(), menu()).unwrap();
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        layer.set_provenance(Box::new(Reader));
        layer.set_recorder(Box::new(layer.store().recorder())).unwrap();
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        let (shell, fault) = (Shell::new(secret(), "test"), Fault::default());
        Self { layer, shell, menu: menu(), folder: folder.into(), fault, versions: BTreeMap::new(), tape: None }
    }

    pub fn send(&mut self, row: &str, args: Value) -> Receipt {
        let r = match &mut self.tape {
            Some((tape, _)) => tape.press(&mut self.layer, &mut self.shell, row, args),
            None => self.shell.invoke(&mut self.layer, row, args).unwrap(),
        };
        assert!(
            matches!(r.status, Status::Completed(_) | Status::Committed(_) | Status::Running(_)),
            "{row} {:?}",
            r.status
        );
        r
    }

    /// A practice copy of `solve` with all the solver's things, as its host makes it: nothing else has happened in it.
    pub fn practice_of(folder: &Path, solve: &Solve) -> Self {
        let mut copy = Self::new(folder).starting();
        let args = [("session", text("proof-a")), ("fixture", text("digest")), ("confirm", Value::Bool(true))];
        copy.send("session.practice", object(args));
        let all = c600_command::things::Kinds { macros: true, filters: true, keys: true, layouts: true, scripts: true };
        let brought = copy.shell.bring(&mut copy.layer, &solve.layer.things(all)).unwrap();
        assert!(brought.left.is_empty(), "{:?}", brought.left);
        copy.versions = solve.versions.clone();
        copy
    }

    /// A press that the program may refuse, and whether it did something.
    pub fn tried(&mut self, row: &str, args: Value) -> bool {
        match self.shell.invoke(&mut self.layer, row, args).unwrap().status {
            Status::Completed(_) | Status::Committed(_) => true,
            Status::Refused(_) => false,
            other => panic!("{row} {other:?}"),
        }
    }

    pub fn refused(&mut self, row: &str, args: Value) {
        let r = self.shell.invoke(&mut self.layer, row, args).unwrap();
        assert!(matches!(r.status, Status::Refused(_)), "{row} {:?}", r.status);
    }

    pub fn layout(&mut self) {
        self.layout_of(text("dawn"));
    }

    /// A step of the layout whose record holds `payload`.
    pub fn layout_of(&mut self, payload: Value) {
        let sent = self.send("theme.select", object([("family", text("dawn"))]));
        let job = sent.job.unwrap();
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let value = RecordValue { payload, provenance: "block".into() };
        let output =
            JobOutput { value: Value::Null, views: vec![], records: [("theme".into(), value)].into_iter().collect() };
        assert!(matches!(self.layer.finish_program_job_with(job, Ok(output)).unwrap().status, Status::Completed(_)));
        if let Some((_, took)) = &mut self.tape {
            took.insert(sent.command, (self.layer.position().order, Value::Null));
        }
    }

    /// The solver confirms a change of the theme to `after`. A log has nothing of a record that no row of its kind wrote,
    /// so this goes the program's own way.
    pub fn themed(&mut self, after: Value) {
        let digest = |of: &str| sha256_hex(of.as_bytes());
        let part = |value: Value| [("theme".to_owned(), value)].into_iter().collect();
        let run = Run {
            module: "customise".into(),
            entry: "studio".into(),
            closure: digest("program"),
            source: digest("text"),
            policy: None,
        };
        let (base, next) = (digest("before"), digest("after"));
        let (before, after) = (part(object([])), part(after));
        self.layer.set_overlay(Some(base.clone()), false);
        let change = Change { base, next, before, after, left_out: Vec::new(), origin: Origin::Run(run) };
        let staged = self
            .layer
            .stage_customisation(&[customisation::Operation::Density { preset: "compact".into() }], change)
            .unwrap();
        self.layer.approve_customisation(&staged.reference).unwrap();
        let receipt = self.shell.invoke(&mut self.layer, staged.row, staged.args.clone()).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }

    /// The next note's write reports a failure, after `landed` of its bytes, given their number, reached the file.
    pub fn fail_note(&self, landed: fn(usize) -> usize) {
        *self.fault.lock().unwrap() = Some(landed);
    }

    pub fn set(&mut self, record: &str, payload: &str) {
        let args = [("record", text(record)), ("payload", text(payload)), ("provenance", text("block"))];
        self.send("workspace.set", object(args));
    }

    pub fn reset(&mut self) {
        self.send("session.reset", object([("session", text("proof-a")), ("confirm", Value::Bool(true))]));
    }

    /// Saves `moves` as the macro `m`, puts it into the empty draft, plays it and empties the draft again.
    pub fn play(&mut self, moves: &[i64]) {
        self.save(
            "m",
            object([("recipe", Value::Array(vec![object([("kind", text("word")), ("moves", ints(moves))])]))]),
        );
        self.play_saved("m");
    }

    /// Saves a word as the next version of the macro `name`.
    pub fn save(&mut self, name: &str, word: Value) {
        self.send("macro.save", object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]));
        *self.versions.entry(name.into()).or_default() += 1;
    }

    /// Puts the last saved version of `name` into the empty draft, plays it and empties the draft again.
    pub fn play_saved(&mut self, name: &str) {
        let record = ("record", text(&format!("macro/{name}")));
        let revision = object([record, ("version", Value::Int(self.versions[name]))]);
        self.send("macro.add", object([("macro", revision), ("phase", text("Core"))]));
        self.play_draft(c600_command::solving::draft_ref());
        let empty = object([("text", text("word[]"))]);
        self.send("operation.phase.edit", object([("phase", text("Core")), ("word", empty)]));
    }

    pub fn play_draft(&mut self, record: Value) {
        let preview = self.preview(object([("draft", record)]));
        self.send("operation.execute", object([("preview", preview)]));
    }

    /// Stages a scramble in the empty draft, commits it and gives its turns.
    pub fn scramble(&mut self, seed: i64, length: i64) -> Vec<i64> {
        let args = [("seed", Value::Int(seed)), ("length", Value::Int(length)), ("phase", text("Core"))];
        self.send("session.scramble", object(args));
        let word = self.layer.current_draft().unwrap().concat();
        self.play_draft(c600_command::solving::draft_ref());
        word
    }

    /// Stages, previews, and commits a `jumble.scramble` with Jumble on.
    pub fn jumble_scramble(&mut self, seed: i64, length: i64) {
        let r = self.send("jumble.scramble", object([("seed", Value::Int(seed)), ("length", Value::Int(length))]));
        assert!(matches!(r.status, Status::Running(_)), "{r:?}");
        self.layer.run_jobs();
        let ended = self.layer.outcome(&r.command, &r.request).unwrap();
        assert!(matches!(ended.status, Status::Completed(_)), "{ended:?}");
        self.preview(object([("draft", object([("record", text("jumble/scramble"))]))]));
        let commit_args = self.layer.word_preview().unwrap().commit_args();
        self.send("jumble.word.commit", commit_args);
    }

    /// Records what `work` does under `name`, as the builds before OV-6 did.
    pub fn record(&mut self, name: &str, work: impl FnOnce(&mut Self)) {
        self.tape = Some((older::Tape::start(&self.layer, name), BTreeMap::new()));
        work(self);
        let (tape, took) = self.tape.take().unwrap();
        let recording = tape.stop(&self.layer, |command| took.get(command).cloned());
        assert_eq!(self.layer.store().recorder().save_recording(&recording), Fate::Durable);
        self.layer.set_recorder(Box::new(self.layer.store().recorder())).unwrap();
    }

    pub fn convert(&mut self, name: &str, target: &str) {
        self.send("recording.convert", object([("recording", text(name)), ("target", text(target))]));
    }

    /// Plays a recording of steps that need no press.
    pub fn replay(&mut self, name: &str) {
        self.send("recording.play", object([("recording", text(name))]));
        self.layer.run_jobs();
        assert_eq!(self.layer.playback(name).unwrap().status, c600_command::PlayStatus::Finished);
    }

    fn preview(&mut self, args: Value) -> Value {
        let id = self.send("operation.preview", args).job.unwrap();
        assert_eq!(self.layer.run_jobs(), 1);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        Value::Int(id as i64)
    }

    /// Takes the moves of a checked log over in one step. They lead from `start` to `state`.
    pub fn import(&mut self, checked: CheckedFile, start: String, line: Value, state: &str) {
        let args = object([("checked", checked.to_json()), ("confirm", Value::Bool(true))]);
        let model = kernel().identity().model_id;
        let plan = ImportPlan { checked, model, start, line, state: state.into(), preferences: None, left_out: Default::default() };
        self.layer.set_documents(Box::new(Checked(plan)));
        self.send("file.log.import", args);
    }

    pub fn word(&mut self, moves: &[i64]) {
        let recipe = Value::Array(vec![object([("kind", text("word")), ("moves", ints(moves))])]);
        let preview = self.preview(draft_args(&recipe));
        self.send("operation.execute", object([("preview", preview)]));
    }

    pub fn step(&mut self, row: &str) {
        let direction = if row.ends_with("undo") { Direction::Undo } else { Direction::Redo };
        let hint = match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction),
            Some("desk") => self.layer.desk_hint(direction),
            _ => self.layer.undo_hint(direction),
        };
        self.send(row, object([("hint", hint.unwrap().to_json())]));
    }

    /// The same solve, opened again, as a build before the history of the desk wrote it: no action says where it stands,
    /// and the steps of the desk are steps among the moves.
    pub fn older(self) -> Self {
        let Self { layer, folder, fault, versions, .. } = self;
        drop(layer);
        let (path, notes) = (folder.join("journal"), folder.join("notes"));
        let mut told = fs::read_to_string(&notes).unwrap_or_default();
        let mut frames = Vec::new();
        for payload in c600_session::journal::scan(&fs::read(&path).unwrap()).payloads {
            let mut record = json::parse(&payload).unwrap();
            if record.get("transaction").is_some() {
                let Value::Object(action) = change(&mut record, "transaction") else { panic!() };
                action.remove("history");
                let row = action["row"].as_str().unwrap().replace("desk.", "session.");
                action.insert("row".into(), text(&row));
                told = told.replace(&sha256_hex(&payload), &sha256_hex(record.canonical().as_bytes()));
            }
            frames.extend(c600_session::journal::frame(record.canonical().as_bytes()));
        }
        fs::write(path, frames).unwrap();
        if notes.exists() {
            fs::write(notes, told).unwrap();
        }
        Self { fault, versions, ..Self::open(&folder) }
    }

    pub fn rollback(&mut self, to: u64, interrupt: bool) {
        let hint = self.layer.rollback_hint(to).unwrap();
        if interrupt {
            c600_session::command_store::fail_journal_sync(3, false);
        }
        let receipt =
            self.shell.invoke(&mut self.layer, "session.rollback", object([("hint", hint.to_json())])).unwrap();
        c600_session::command_store::fail_journal_sync(0, false);
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        let gesture = self.layer.rollback().unwrap();
        assert_eq!(gesture.stop.is_some(), interrupt);
        assert_eq!(gesture.landed, if interrupt { 2 } else { gesture.of });
    }

    pub fn cross(&mut self, row: &str) {
        self.send(row, object([("revision", self.layer.revision().to_json())]));
    }

    fn binding(&self, cap: usize, item: usize) -> (Value, Value) {
        let pin = MenuPin { set: self.menu.identity.clone(), order: self.menu.order.clone() };
        let binding = Binding {
            request: menu_request(&pin.set, &pin.order, item as u64),
            cap: cap as u32,
            operation: Operation::MenuDirect,
            menu: Some(pin),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!() };
        (fields.remove("cap").unwrap(), Value::Object(fields))
    }

    fn item(&self, m: i64) -> (Value, Value) {
        let c = (m.unsigned_abs() as usize - 1) / 2;
        let exact = ctx();
        let item = self
            .menu
            .for_cap(&exact, c)
            .unwrap()
            .iter()
            .position(|t| t.kidx.and_then(|k| exact.kplus.a4_word(c, k)) == Some(vec![m]))
            .unwrap();
        self.binding(c, item)
    }

    pub fn turn(&mut self, m: i64) {
        let (cap, rotation) = self.item(m);
        let r = self.send("twist.apply", object([("cap", cap), ("rotation", rotation)]));
        if let Some((_, took)) = &mut self.tape {
            let word = object([("kind", text("word")), ("moves", ints(&[m]))]);
            took.insert(r.command, (self.layer.position().order, Value::Array(vec![word])));
        }
    }

    /// The same turn with Jumble on.
    pub fn pose(&mut self, m: i64) {
        self.send("jumble.twist.menu", self.pose_args(m));
    }
    pub fn pose_args(&self, m: i64) -> Value {
        let (cap, letter) = self.item(m);
        object([("cap", cap), ("letter", letter), ("revision", self.layer.revision().to_json())])
    }

    /// One stretch of a long solve, 17 actions: a macro, a typed word, turns, a note and steps of both histories.
    pub fn stretch(&mut self, i: i64) {
        let letter = |j: i64| 1 + (i * 97 + j) * 179 % 1200;
        self.play(&(0..40).map(letter).collect::<Vec<_>>());
        self.word(&(40..70).map(|j| -letter(j)).collect::<Vec<_>>());
        (70..75).for_each(|j| self.turn(letter(j)));
        self.set("sample", &format!("stretch {i}"));
        self.layout();
        for row in ["layout.undo", "session.undo", "session.undo", "session.redo", "layout.redo", "session.redo"] {
            self.step(row);
        }
    }

    /// One episode of Jumble, 12 actions or, with the repair, 14: turns and a word that stay, and exact turns off the
    /// lattice that go. The program's search for a repair takes longer the further the solve is.
    pub fn episode(&mut self, i: i64, repair: bool) {
        let letter = |j: i64| 1 + (i * 97 + j) * 179 % 1200;
        self.cross("jumble.on");
        (75..80).for_each(|j| self.pose(letter(j)));
        let word = (80..92).map(|j| self.item(letter(j))).collect();
        self.jumble_word(word);
        let turns = if repair { self.repair() } else { self.off_lattice() };
        for _ in 0..turns {
            self.step("session.undo");
        }
        self.cross("jumble.off");
    }

    // M8's two real menu letters.
    pub fn off_lattice(&mut self) -> usize {
        for record in &v(v(fixture(), "journal"), "records").as_array().unwrap()[..2] {
            let t = Twist::from_record(&ctx(), record).unwrap();
            let item = self.menu.for_cap(&ctx(), t.grip).unwrap().iter().position(|i| i.matrix == t.matrix).unwrap();
            let (cap, letter) = self.binding(t.grip, item);
            self.send(
                "jumble.twist.menu",
                object([("cap", cap), ("letter", letter), ("revision", self.layer.revision().to_json())]),
            );
        }
        2
    }

    /// A place that no piece stands whole on, with Jumble on and a part turned off the lattice.
    pub fn empty_place(&self) -> u64 {
        let (state, tables) = (self.layer.jumbled().unwrap().state(), c600_jumble::levels::tables(&ctx()).unwrap());
        let mut whole = [false; c600_kernel::PIECES];
        for piece in 0..c600_kernel::PIECES {
            state.pose_of(piece).kidx().into_iter().for_each(|k| whole[tables.image(&ctx(), piece, k) as usize] = true);
        }
        let empty = |place: &usize| ctx().model.orbit_id[*place] >= 0 && !whole[*place];
        (0..c600_kernel::PIECES).find(empty).unwrap() as u64
    }

    // These two followed by the first actual repair at 57: three actions.
    pub fn repair(&mut self) -> usize {
        self.off_lattice();
        let job = self
            .send(
                "jumble.repair.list",
                object([
                    ("snapshot", self.layer.revision().to_json()),
                    ("cap", Value::Int(57)),
                    ("max_chunk", Value::Int(8)),
                ]),
            )
            .job
            .unwrap();
        assert_eq!(self.layer.run_jobs(), 1);
        let list = self.layer.repair_list(job).unwrap();
        let row = v(list, "rows").as_array().unwrap()[0].as_array().unwrap();
        let n = |i: usize| row[i].as_i64().unwrap() as usize;
        self.jumble_word([(57, n(0)), (n(1), n(2)), (57, n(3))].map(|(c, i)| self.binding(c, i)).to_vec());
        3
    }

    pub fn jumble_word(&mut self, word: Vec<(Value, Value)>) {
        let letters = word.into_iter().map(|(cap, letter)| object([("cap", cap), ("letter", letter)]));
        let letters = Value::Array(letters.collect());
        let preview = self.preview(object([("draft", object([("letters", letters.clone())]))]));
        self.send(
            "jumble.word.commit",
            object([
                ("letters", letters),
                ("preview", preview),
                ("orbits", Value::Array(vec![])),
                ("post", text(&self.layer.word_preview().unwrap().post)),
                ("revision", self.layer.revision().to_json()),
            ]),
        );
    }

    pub fn jumble_binding(&self, cap: usize, item: usize) -> (Value, Value) {
        self.binding(cap, item)
    }

    pub fn jumble_item(&self, m: i64) -> (Value, Value) {
        self.item(m)
    }

    // Seal from the live producer, before any test damages the closed copy.
    pub fn close(self) -> Value {
        let position = self.layer.position();
        drop(self.layer);
        let journal = fs::read(self.folder.join("journal")).unwrap();
        let scan = c600_session::journal::scan(&journal);
        object([
            ("session", text(&position.revision.session)),
            ("kernel", text(&c600_kernel::build())),
            ("identity", identity_json(&kernel().identity())),
            ("jumble", identity_json(&ctx().identity(Some(&self.menu)))),
            ("genesis", text(&sha256_hex(&scan.payloads[0]))),
            ("length", Value::Int(position.order as i64)),
            ("frames", Value::Int(scan.payloads.len() as i64)),
            ("last", text(&position.revision.digest)),
            ("journal", text(&sha256_hex(&journal))),
        ])
    }
}
