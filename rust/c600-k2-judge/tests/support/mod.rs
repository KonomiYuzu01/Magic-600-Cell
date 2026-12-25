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
use c600_session::{command_store::SessionDisk, disk::FsDisk, JournalStore};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub fn text(s: &str) -> Value {
    Value::String(s.into())
}
pub fn v<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap()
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
}

pub struct Solve {
    pub layer: CommandLayer<JournalStore>,
    shell: Shell,
    menu: Menu,
    folder: PathBuf,
}

impl Solve {
    pub fn new(folder: &Path) -> Self {
        let disk = SessionDisk::lock_disk(Box::new(FsDisk::new(folder).unwrap())).unwrap();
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
        Self { layer, shell: Shell::new(secret(), "test"), menu: menu(), folder: folder.into() }
    }

    pub fn reopen(self) -> Self {
        let Self { layer, folder, shell, menu: pin } = self;
        drop(layer);
        let store = JournalStore::open(Box::new(SessionDisk::existing(&folder).unwrap())).unwrap();
        let layer =
            CommandLayer::open_with_menu(kernel(), Table::h08().with_drafts(), secret(), store, ctx(), menu()).unwrap();
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        Self { layer, folder, shell, menu: pin }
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

    fn preview(&mut self, args: Value) -> Value {
        let id = self.send("operation.preview", args).job.unwrap();
        assert_eq!(self.layer.run_jobs(), 1);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        Value::Int(id as i64)
    }

    pub fn word(&mut self, moves: &[i64]) {
        let recipe = Value::Array(vec![object([
            ("kind", text("word")),
            ("moves", Value::Array(moves.iter().copied().map(Value::Int).collect())),
        ])]);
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

    pub fn turn(&mut self, m: i64) {
        let c = (m.unsigned_abs() as usize - 1) / 2;
        let exact = ctx();
        let item = self
            .menu
            .for_cap(&exact, c)
            .unwrap()
            .iter()
            .position(|t| t.kidx.and_then(|k| exact.kplus.a4_word(c, k)) == Some(vec![m]))
            .unwrap();
        let (cap, rotation) = self.binding(c, item);
        self.send("twist.apply", object([("cap", cap), ("rotation", rotation)]));
    }

    // M8's two real menu letters followed by the first actual repair at 57.
    pub fn repair(&mut self) {
        for record in &v(v(fixture(), "journal"), "records").as_array().unwrap()[..2] {
            let t = Twist::from_record(&ctx(), record).unwrap();
            let item = self.menu.for_cap(&ctx(), t.grip).unwrap().iter().position(|i| i.matrix == t.matrix).unwrap();
            let (cap, letter) = self.binding(t.grip, item);
            self.send(
                "jumble.twist.menu",
                object([("cap", cap), ("letter", letter), ("revision", self.layer.revision().to_json())]),
            );
        }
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
        let letters = Value::Array(
            [(57, n(0)), (n(1), n(2)), (57, n(3))]
                .map(|(c, i)| {
                    let (cap, letter) = self.binding(c, i);
                    object([("cap", cap), ("letter", letter)])
                })
                .to_vec(),
        );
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
