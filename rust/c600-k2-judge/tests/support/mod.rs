use c600_command::{
    draft_args, identity_json, CommandLayer, Direction, Error, HeadlessFrames, JobOutput, Overlay, Provenance, Receipt,
    RecordValue, Secret, Shell, Status, Table,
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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::{fs, io};

pub fn text(s: &str) -> Value {
    Value::String(s.into())
}
pub fn v<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap()
}

fn ints(list: &[i64]) -> Value {
    Value::Array(list.iter().copied().map(Value::Int).collect())
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn kernel() -> Arc<Kernel> {
    static K: OnceLock<Arc<Kernel>> = OnceLock::new();
    K.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}
fn ctx() -> Arc<Context> {
    static C: OnceLock<Arc<Context>> = OnceLock::new();
    C.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}
fn fixture() -> &'static Value {
    static F: OnceLock<Value> = OnceLock::new();
    F.get_or_init(|| {
        json::parse(&fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap()
    })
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
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("block".into())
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

pub struct Solve {
    pub layer: CommandLayer<JournalStore>,
    shell: Shell,
    menu: Menu,
    folder: PathBuf,
    fault: Fault,
    versions: i64,
}

impl Solve {
    pub fn new(folder: &Path) -> Self {
        let fault = Fault::default();
        let disk = Folder { disk: FsDisk::new(folder).unwrap(), fault: fault.clone() };
        let disk = SessionDisk::lock_disk(Box::new(disk)).unwrap();
        let store = JournalStore::create(Box::new(disk)).unwrap();
        let mut layer = CommandLayer::new(
            kernel(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "proof-a",
            kernel().solved(),
            kernel().protected_set(&[]).unwrap(),
        );
        layer.pin_menu(ctx(), menu()).unwrap();
        layer.set_provenance(Box::new(Reader));
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        Self { layer, shell: Shell::new(secret(), "test"), menu: menu(), folder: folder.into(), fault, versions: 0 }
    }

    pub fn reopen(self) -> Self {
        let Self { layer, folder, shell, menu: pin, fault, versions } = self;
        drop(layer);
        let store = JournalStore::open(Box::new(SessionDisk::existing(&folder).unwrap())).unwrap();
        let mut layer =
            CommandLayer::open_with_menu(kernel(), Table::h08().with_drafts(), secret(), store, ctx(), menu()).unwrap();
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        layer.set_provenance(Box::new(Reader));
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        Self { layer, folder, shell, menu: pin, fault, versions }
    }

    pub fn send(&mut self, row: &str, args: Value) -> Receipt {
        let r = self.shell.invoke(&mut self.layer, row, args).unwrap();
        assert!(
            matches!(r.status, Status::Completed(_) | Status::Committed(_) | Status::Running(_)),
            "{row} {:?}",
            r.status
        );
        r
    }

    pub fn layout(&mut self) {
        let job = self.send("theme.select", object([("family", text("dawn"))])).job.unwrap();
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let value = RecordValue { payload: text("dawn"), provenance: "block".into() };
        let output =
            JobOutput { value: Value::Null, views: vec![], records: [("theme".into(), value)].into_iter().collect() };
        assert!(matches!(self.layer.finish_program_job_with(job, Ok(output)).unwrap().status, Status::Completed(_)));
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
        let recipe = Value::Array(vec![object([("kind", text("word")), ("moves", ints(moves))])]);
        let word = object([("recipe", recipe)]);
        self.send("macro.save", object([("confirm", Value::Bool(true)), ("name", text("m")), ("word", word)]));
        self.versions += 1;
        let revision = object([("record", text("macro/m")), ("version", Value::Int(self.versions))]);
        self.send("macro.add", object([("macro", revision), ("phase", text("Core"))]));
        let preview = self.preview(object([("draft", c600_command::solving::draft_ref())]));
        self.send("operation.execute", object([("preview", preview)]));
        let empty = object([("text", text("word[]"))]);
        self.send("operation.phase.edit", object([("phase", text("Core")), ("word", empty)]));
    }

    fn preview(&mut self, args: Value) -> Value {
        let id = self.send("operation.preview", args).job.unwrap();
        assert_eq!(self.layer.run_jobs(), 1);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        Value::Int(id as i64)
    }

    pub fn word(&mut self, moves: &[i64]) {
        let recipe = Value::Array(vec![object([("kind", text("word")), ("moves", ints(moves))])]);
        let preview = self.preview(draft_args(&recipe));
        self.send("operation.execute", object([("preview", preview)]));
    }

    pub fn step(&mut self, row: &str) {
        let direction = if row.ends_with("undo") { Direction::Undo } else { Direction::Redo };
        let hint =
            if row.starts_with("layout") { self.layer.layout_hint(direction) } else { self.layer.undo_hint(direction) };
        self.send(row, object([("hint", hint.unwrap().to_json())]));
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
        self.send("twist.apply", object([("cap", cap), ("rotation", rotation)]));
    }

    /// The same turn with Jumble on.
    pub fn pose(&mut self, m: i64) {
        let (cap, letter) = self.item(m);
        let revision = self.layer.revision().to_json();
        self.send("jumble.twist.menu", object([("cap", cap), ("letter", letter), ("revision", revision)]));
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
    fn off_lattice(&mut self) -> usize {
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

    fn jumble_word(&mut self, word: Vec<(Value, Value)>) {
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

    // Seal from the live producer, before any test damages the closed copy.
    pub fn close(self) -> Value {
        let position = self.layer.position();
        drop(self.layer);
        let scan = c600_session::journal::scan(&fs::read(self.folder.join("journal")).unwrap());
        object([
            ("session", text(&position.revision.session)),
            ("kernel", text(&c600_kernel::build())),
            ("identity", identity_json(&kernel().identity())),
            ("jumble", identity_json(&ctx().identity(Some(&self.menu)))),
            ("genesis", text(&sha256_hex(&scan.payloads[0]))),
            ("length", Value::Int(position.order as i64)),
            ("frames", Value::Int(scan.payloads.len() as i64)),
            ("last", text(&position.revision.digest)),
        ])
    }
}
