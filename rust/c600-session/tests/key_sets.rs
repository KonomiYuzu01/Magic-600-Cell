//! The two rows of a set of keys that read and write a file (ADR-D01.74): `file.keymap.export` and `file.keymap.check`,
//! over the document service. What must never happen: a row that says "done" and wrote or read nothing, a file of keys
//! that are no longer in force, or a check that changes something.

mod common;

use std::sync::{Arc, Mutex};

use c600_command::customisation::KeysInForce;
use c600_command::documents::{CheckedFile, Documents, JobEnd, Made};
use c600_command::{
    code, Caller, CommandLayer, Completion, CompletionKind, Error, Invocation, Kind, Overlay, Receipt, Secret, Shell,
    Status, Table,
};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, object, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, FsFiles, MemFiles, SharedDocuments};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];
const EXPORT: &str = "file.keymap.export";
const CHECK: &str = "file.keymap.check";
const LIMIT: usize = 1 << 20;
const FILE: &str = "keys/mine.c600keys";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

type Kept = Arc<Mutex<Vec<(CheckedFile, Vec<u8>)>>>;

/// Keys that the test gives a name. Their file says the name and its destination, and a check says both sides.
struct Keys {
    name: &'static str,
    kept: Kept,
}

impl KeysInForce for Keys {
    fn own(&self) -> Value {
        Value::Array(vec![text(self.name)])
    }

    fn file(&self, destination: &str) -> Made {
        let bytes = format!("{} for {destination}\n", self.name).into_bytes();
        Made { format: "600-cell-keys-1", bytes, holds: ("bindings", 3) }
    }

    fn limit(&self) -> usize {
        LIMIT
    }

    fn check(&self, bytes: &[u8]) -> Result<Value, Error> {
        match std::str::from_utf8(bytes) {
            Ok(set) => Ok(object([("over", text(self.name)), ("set", text(set))])),
            Err(_) => Err(Error::new("PS1:input.persistence_format", "not a set of keys")),
        }
    }

    fn keep(&self, file: &CheckedFile, bytes: &[u8]) {
        self.kept.lock().unwrap().push((file.clone(), bytes.to_vec()));
    }
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    files: MemFiles,
    kept: Kept,
}

fn fixture() -> Fixture {
    let (k, files) = (common::kernel(), MemFiles::new());
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let (history, secret) = (store.history_reader(), Secret::fixed(SECRET));
    let (table, none) = (Table::h08().with_drafts(), ProtectedSet::none());
    let mut layer = CommandLayer::new(k.clone(), table.clone(), secret, store, "solve", k.solved(), none);
    let service = DocumentStore::new(k, table, history, Box::new(files.clone()), "solve.c600log");
    layer.set_documents(Box::new(SharedDocuments::new(service)));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), files, kept: Kept::default() }
}

impl Fixture {
    fn keys(&mut self, name: &'static str) {
        self.layer.set_keys(Some(Arc::new(Keys { name, kept: self.kept.clone() })));
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// The end of the job that `started` began, with its answer.
    fn end(&mut self, started: &Receipt) -> (Receipt, Option<Value>) {
        assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
        assert_eq!(self.layer.run_jobs(), 1);
        let done = self.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        let answer = match &done.status {
            Status::Completed(Completion { result: Some(result), .. }) => {
                self.layer.document_result(&result.digest).cloned()
            }
            _ => None,
        };
        (done, answer)
    }

    fn export(&mut self, to: &str) -> Value {
        object([("destination", text(to)), ("keymap", self.layer.keymap_reference().unwrap())])
    }
}

fn check(file: &str) -> Value {
    object([("file", text(file))])
}

fn completed(receipt: &Receipt, kind: CompletionKind) -> bool {
    matches!(&receipt.status, Status::Completed(done) if done.kind == kind)
}

/// The file has the very bytes of the keys that were in force at the press, and the answer names it. The check gives the
/// host the very bytes that it answered for. Neither writes the journal.
#[test]
fn keys_go_out_to_a_file_and_a_file_is_checked() {
    let mut f = fixture();
    f.keys("first");
    let args = f.export(FILE);
    let started = f.press(EXPORT, args);
    // The keys change while the job waits: the file has those that the solver saw.
    f.keys("second");
    let (done, answer) = f.end(&started);
    assert!(completed(&done, CompletionKind::File), "{:?}", done.status);
    let bytes = format!("first for {FILE}\n").into_bytes();
    assert_eq!(f.files.get(FILE), Some(bytes.clone()));
    let answer = answer.unwrap();
    for (field, value) in
        [("format", text("600-cell-keys-1")), ("bindings", Value::Int(3)), ("sha256", text(&sha256_hex(&bytes)))]
    {
        assert_eq!(answer.get(field), Some(&value), "{}", answer.canonical());
    }

    let started = f.press(CHECK, check(FILE));
    assert!(f.kept.lock().unwrap().is_empty(), "nothing is kept before the job ends");
    f.keys("third");
    let (done, answer) = f.end(&started);
    assert!(completed(&done, CompletionKind::Query), "{:?}", done.status);
    let expected = [
        ("file", text(FILE)),
        ("over", text("second")),
        ("set", text(std::str::from_utf8(&bytes).unwrap())),
        ("sha256", text(&sha256_hex(&bytes))),
    ];
    assert_eq!(answer, Some(object(expected)));
    let checked = CheckedFile { file: FILE.into(), sha256: sha256_hex(&bytes) };
    assert_eq!(*f.kept.lock().unwrap(), [(checked, bytes)]);
    assert_eq!(f.layer.position().order, 0, "neither is an action of the solve");
}

/// Never: a file of keys that are not those the solver saw, or a row that says "done" where there are no keys.
#[test]
fn a_press_for_other_keys_is_refused() {
    let mut f = fixture();
    let refused = |f: &mut Fixture, row: &str, args: Value| {
        let status = f.press(row, args).status;
        assert!(matches!(status, Status::Refused(_)), "{row}: {status:?}");
        assert_eq!(f.layer.run_jobs(), 0);
        status.code().unwrap()
    };
    let digest = |name: &str| object([("digest", text(&sha256_hex(name.as_bytes()))), ("revision", Value::Int(0))]);
    let some = object([("destination", text(FILE)), ("keymap", digest("x"))]);
    assert_eq!(f.layer.keymap_reference(), None);
    for (row, args) in [(EXPORT, some.clone()), (CHECK, check(FILE))] {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::ROW_NOT_BUILT);
        assert_eq!(refused(&mut f, row, args), code::ROW_NOT_BUILT);
    }
    f.keys("first");
    assert_eq!(refused(&mut f, EXPORT, some), code::REVISION_CHANGED);
    let old = f.export(FILE);
    f.keys("second");
    assert_eq!(refused(&mut f, EXPORT, old), code::REVISION_CHANGED);
    let mut later = f.export(FILE).as_object().unwrap().clone();
    let Some(Value::Object(keymap)) = later.get_mut("keymap") else { panic!("no reference") };
    keymap.insert("revision".into(), Value::Int(1));
    assert_eq!(refused(&mut f, EXPORT, Value::Object(later)), code::REVISION_CHANGED);
    assert!(f.files.get(FILE).is_none() && f.kept.lock().unwrap().is_empty());
    // Safe mode, or an overlay that does not read, takes them away again.
    f.layer.set_keys(None);
    assert_eq!(refused(&mut f, CHECK, check(FILE)), code::ROW_NOT_BUILT);
}

/// No run writes, checks or reads in a set of keys: they are the solver's.
#[test]
fn no_run_reaches_the_keys() {
    let mut f = fixture();
    f.keys("first");
    f.layer.set_program_capacity(1);
    let entry = Overlay { module: "tools/m".into(), entry: "run".into() };
    f.layer.register_overlay("tool.m.run", Kind::Query, &[], entry).unwrap();
    assert!(matches!(f.press("tool.m.run", object([])).status, Status::Running(_)));
    let run = Caller::Runtime { run: f.layer.take_program_job().unwrap().run() };
    let checked = object([("file", text(FILE)), ("sha256", text(&sha256_hex(b"x")))]);
    let apply = object([("checked", checked), ("confirm", Value::Bool(true))]);
    for (n, (row, args)) in
        [(EXPORT, f.export(FILE)), (CHECK, check(FILE)), ("file.keymap.apply", apply)].into_iter().enumerate()
    {
        let epoch = f.layer.revision().epoch;
        let command = format!("run/{n}");
        let asked = Invocation { command, row: row.into(), args, token: None, epoch, budget: None };
        assert_eq!(f.layer.invoke(&run, asked).status.code(), Some(code::NOT_GRANTED), "{row}");
    }
    assert!(f.files.get(FILE).is_none() && f.kept.lock().unwrap().is_empty());
}

/// A file that is not there, is no set of keys or is too large fails the check, and the host keeps nothing of it. A file
/// of 100 MB is refused by its size before it is read.
#[test]
fn a_file_that_does_not_read_is_kept_nowhere() {
    let mut f = fixture();
    f.keys("first");
    f.files.put("keys/foreign", b"\xff\xfe");
    f.files.put("keys/large", &vec![b' '; 2 << 20]);
    f.files.put("keys/just", &vec![b' '; LIMIT]);
    let size = "PS1:resource_limit.persistence_size";
    for (file, why) in
        [("keys/none", code::ARGUMENT_FORM), ("keys/foreign", "PS1:input.persistence_format"), ("keys/large", size)]
    {
        let started = f.press(CHECK, check(file));
        let (done, answer) = f.end(&started);
        assert!(matches!(done.status, Status::Failed(_)), "{file}: {:?}", done.status);
        assert_eq!((done.status.code(), answer), (Some(why), None), "{file}");
    }
    assert!(f.kept.lock().unwrap().is_empty());
    let started = f.press(CHECK, check("keys/just"));
    assert!(completed(&f.end(&started).0, CompletionKind::Query), "a file of the limit is read");

    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("key-sets-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::File::create(folder.join("huge")).unwrap().set_len(100 << 20).unwrap();
    let store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        f.layer.store().history_reader(),
        Box::new(FsFiles::new(&folder).unwrap()),
        "solve.c600log",
    );
    let keys = Keys { name: "first", kept: f.kept.clone() };
    let refused = SharedDocuments::new(store).check_keys("huge", &keys).unwrap_err();
    assert_eq!((refused.code, f.kept.lock().unwrap().len()), (size, 1));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A check that the solver stopped is not one that can be read in, although its bytes were read.
#[test]
fn a_stopped_check_is_kept_nowhere() {
    let f = fixture();
    f.files.put(FILE, b"a set");
    let reader = f.layer.store().history_reader();
    let store = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(f.files.clone()), "solve.c600log");
    let keys = Keys { name: "first", kept: f.kept.clone() };
    let shared = SharedDocuments::new(store);
    let end = Arc::new(JobEnd::default());
    assert!(end.decide(), "the stop comes first");
    assert_eq!(shared.worker(end).check_keys(FILE, &keys).unwrap_err().code, code::BY_USER);
    assert!(f.kept.lock().unwrap().is_empty());
    let answer = shared.worker(Arc::default()).check_keys(FILE, &keys).unwrap();
    assert_eq!(answer.get("sha256"), Some(&text(&sha256_hex(b"a set"))));
    assert_eq!(f.kept.lock().unwrap().len(), 1);
    assert!(json::parse(answer.canonical().as_bytes()).is_ok());
}
