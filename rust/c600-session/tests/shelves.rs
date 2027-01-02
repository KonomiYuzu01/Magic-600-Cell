//! The box of a solve's files over real folders (ADR-D01.79; package P7-H1). What must never happen:
//!
//! 1. A file that leaves the box because it was closed, because the program ended, or because its folder was opened after
//!    another one of the same name; and a shelf or a pin that turns up at another file for that reason.
//! 2. A look at the disk that the frame waits for, or that is taken when nobody asked.
//! 3. A file of the solver's that this package writes, moves or deletes.
//! 4. The path of a folder in a record, in an answer or in a log, and the name of a file of the box in an exported log.
//! 5. A folder that is opened because a damaged or a strange `places.json` names it: the solve's own, another solve's, or
//!    one that a link leads to.
//! 6. A script that a practice copy took along is the solve's file by any name, or the files of a copy are documents of
//!    another session.
//! 7. A solve that does not read back what the box wrote: a file is taken out, and every later turn is lost with the record.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use c600_command::{
    code, draft_args, CommandLayer, Direction, Documents, Error, HeadlessFrames, LogFormat, Receipt, Secret, Shell,
    Status, Table, Transaction, BOX_ROW, DOCUMENT_CLOSE_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW,
    DOCUMENT_SAVE_ROW, EXIT_ROW,
};
use c600_digest::sha256_hex;
use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::FsDisk;
use c600_session::documents::{DocumentStore, FilePlace, Files, Folders, FsFiles, Place, Places, SharedDocuments};
use c600_session::JournalStore;

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// A folder of the test's own: the solve is in `solve`, and what the solver keeps lies beside it.
struct Desk(PathBuf);

/// One sitting at the solve.
struct Sitting {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    docs: SharedDocuments,
    folders: Folders,
}

impl Desk {
    fn new() -> Desk {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("shelves-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a test folder");
        Desk(root)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn put(&self, file: &str, bytes: &[u8]) {
        let at = self.at(file);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }

    fn sit(&self) -> Sitting {
        self.sit_with(|folders| Box::new(folders))
    }

    /// The solve opened as the host opens it, with its files reached through what `over` makes of the folders.
    fn sit_with(&self, over: impl FnOnce(Folders) -> Box<dyn Files>) -> Sitting {
        self.sit_in("solve", Folders::new, over)
    }

    /// The practice copy in the folder `name`, as the host opens it.
    fn sit_in_copy(&self, name: &str) -> Sitting {
        self.sit_in(name, Folders::of_copy, |folders| Box::new(folders))
    }

    fn sit_in(
        &self,
        name: &str,
        of: fn(&Path) -> std::io::Result<Folders>,
        over: impl FnOnce(Folders) -> Box<dyn Files>,
    ) -> Sitting {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let (solve, secret) = (self.at(name), Secret::fixed([7; 32]));
        let k = common::kernel();
        let mut layer = if solve.exists() {
            let store = JournalStore::open(Box::new(FsDisk::new(&solve).unwrap())).unwrap();
            CommandLayer::open(k.clone(), Table::h08(), secret, store).unwrap()
        } else {
            let store = JournalStore::create(Box::new(FsDisk::new(&solve).unwrap())).unwrap();
            CommandLayer::new(k.clone(), Table::h08(), secret, store, "s1", k.solved(), ProtectedSet::none())
        };
        let folders = of(&solve).unwrap();
        let history = layer.store().history_reader();
        let mut store = DocumentStore::new(k, Table::h08(), history, over(folders.clone()), "session.c600log");
        store.set_session_files(Box::new(FsFiles::inside(&solve, "saves").unwrap()));
        store.set_places(Places::default());
        store.exit_by_journal();
        let docs = SharedDocuments::new(store);
        layer.set_documents(Box::new(docs.clone()));
        docs.restore().unwrap();
        let sitting = format!("sitting-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let shell = Shell::new(Secret::fixed([7; 32]), &sitting);
        Sitting { layer, shell, frames: HeadlessFrames::new(), docs, folders }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Sitting {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: &[(&str, &str)]) -> Value {
        let args = args.iter().map(|(name, value)| ((*name).to_owned(), text(value))).collect();
        let receipt = self.press(row, Value::Object(args));
        let Status::Completed(completion) = &receipt.status else { panic!("{row}: {:?}", receipt.status) };
        self.layer.document_result(&completion.result.as_ref().unwrap().digest).cloned().unwrap_or(Value::Null)
    }

    fn open(&mut self, file: &str) -> Value {
        self.done(DOCUMENT_OPEN_ROW, &[("file", file)])
    }

    fn set(&mut self, file: &str, members: &str) {
        let Value::Object(mut args) = json::parse(members.as_bytes()).unwrap() else { panic!("{members}") };
        args.insert("document".to_owned(), text(file));
        let receipt = self.press(BOX_ROW, Value::Object(args));
        assert!(matches!(receipt.status, Status::Completed(_)), "{file} {members}: {:?}", receipt.status);
    }

    fn exit(mut self) {
        self.done(EXIT_ROW, &[]);
    }

    /// The solver's turn with the twist `letter`.
    fn turn(&mut self, letter: i64) {
        let word = json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(letter)]))]);
        let args = draft_args(&Value::Array(vec![word]));
        let Status::Running(id) = self.press("operation.preview", args).status else { panic!("no preview") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let done = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))])).status;
        assert!(matches!(done, Status::Committed(_)), "{done:?}");
    }

    /// One step of the move history.
    fn step(&mut self, row: &str) {
        let direction = if row == "session.undo" { Direction::Undo } else { Direction::Redo };
        let hint = self.layer.undo_hint(direction).unwrap();
        let done = self.press(row, json::object([("hint", hint.to_json())])).status;
        assert!(matches!(done, Status::Committed(_)), "{row}: {done:?}");
    }

    fn in_the_box(&self) -> Vec<&str> {
        self.layer.in_the_box().map(|(file, _)| file).collect()
    }

    /// Every action of the solve as its store has it, and where the puzzle stands.
    fn stands(&self) -> (Vec<Transaction>, String) {
        let history = self.layer.store().history_reader().history().unwrap();
        assert_eq!(history.damaged, None);
        (history.transactions, self.layer.revision().digest.clone())
    }

    /// The box as the window has it, by the files' names.
    fn all(&self) -> BTreeMap<String, Value> {
        let all = self.docs.with(|store| store.in_the_box(self.layer.in_the_box()));
        let all = all.as_array().expect("a list").to_vec();
        all.into_iter().map(|one| (word(&one, "file"), one)).collect()
    }

    fn files(&self) -> Vec<String> {
        self.all().into_keys().collect()
    }

    /// `file` in the box: its kind, its shelf, whether it is pinned, and the document that has it.
    fn has(&self, file: &str) -> (String, String, bool, Option<String>) {
        let one = self.all().remove(file).unwrap_or_else(|| panic!("`{file}` is not in the box: {:?}", self.files()));
        let document = one.get("document").and_then(Value::as_str).map(str::to_owned);
        (word(&one, "kind"), word(&one, "shelf"), one.get("pinned") == Some(&Value::Bool(true)), document)
    }

    /// What the last look found of `file`: null for what is not known.
    fn there(&self, file: &str) -> Value {
        self.all()[file].get("there").unwrap().clone()
    }

    /// Asks for a look and waits until it is done.
    fn look(&self) {
        self.docs.look_at(self.layer.in_the_box().map(|(file, _)| file.to_owned()).collect());
        self.seen();
    }

    fn seen(&self) {
        let begun = Instant::now();
        while self.docs.looking() {
            assert!(begun.elapsed() < Duration::from_secs(20), "the look does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn picture_cells(&self, file: &str) -> String {
        self.all()[file].get("pictures").unwrap().canonical()
    }
}

fn word(of: &Value, name: &str) -> String {
    of.get(name).and_then(Value::as_str).unwrap_or_else(|| panic!("no text `{name}`: {}", of.canonical())).to_owned()
}

fn place(kind: &str, shelf: &str, pinned: bool, document: Option<&str>) -> (String, String, bool, Option<String>) {
    (kind.to_owned(), shelf.to_owned(), pinned, document.map(str::to_owned))
}

/// A notebook's file with a text cell and a cell for each of `pictures`, whose bytes are not looked at here.
fn book(pictures: &[(&str, u64)]) -> Vec<u8> {
    let mut book = Notebook::new("Rings").unwrap();
    let first = Cell { id: "t".into(), body: Body::Text { text: "What I try".into() }, extra: Vec::new() };
    let pictures = pictures.iter().enumerate().map(|(n, (name, bytes))| Cell {
        id: format!("p{n}"),
        body: Body::Picture { name: (*name).into(), sha256: sha256_hex(b"x"), bytes: *bytes, caption: String::new() },
        extra: Vec::new(),
    });
    for (at, cell) in std::iter::once(first).chain(pictures).enumerate() {
        notebook::apply(&mut book, Edit::Insert { at, cell }).unwrap();
    }
    notebook::write(&book)
}

/// Every file below `folder` with its bytes.
fn everything(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
        match entry.path().is_dir() {
            true => all.extend(everything(&entry.path())),
            false => _ = all.insert(entry.path(), fs::read(entry.path()).unwrap()),
        }
    }
    all
}

/// Never 1 and 3: a closed file is in the box when the solve is opened again, where the solver put it, and opens from there
/// without its folder being chosen anew. No file of the solver's was touched.
#[test]
fn a_closed_file_is_in_the_box_at_the_next_sitting() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("home/sub/b.6nb", &book(&[]));
    desk.put("home/c.c600log", b"no log");
    let before = everything(&desk.at("home"));
    let mut s = desk.sit();
    assert_eq!(s.folders.grant(&desk.at("home")).unwrap(), "home");
    for file in ["home/a.6cs", "home/sub/b.6nb", "home/c.c600log"] {
        s.open(file);
    }
    assert_eq!(s.has("home/a.6cs"), place("script", "tools", false, Some("home/a.6cs")));
    s.set("home/a.6cs", r#"{"pinned": true, "shelf": "trials"}"#);
    s.set("home/sub/b.6nb", r#"{"shelf": "results"}"#);
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/a.6cs")]);
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/c.c600log")]);
    assert_eq!(s.has("home/a.6cs"), place("script", "trials", true, None));
    s.exit();

    for _ in 0..2 {
        let mut s = desk.sit();
        assert_eq!(s.files(), ["home/a.6cs", "home/c.c600log", "home/sub/b.6nb"]);
        assert_eq!(s.has("home/a.6cs"), place("script", "trials", true, None));
        assert_eq!(s.has("home/c.c600log"), place("log", "results", false, None));
        // The document that stayed open has its file under the name that it had, also in a folder of the folder.
        assert_eq!(s.has("home/sub/b.6nb"), place("notebook", "results", false, Some("b.6nb")));
        let opened = s.open("home/a.6cs");
        assert_eq!(word(&opened, "file"), "home/a.6cs");
        assert_eq!(s.has("home/a.6cs"), place("script", "trials", true, Some("home/a.6cs")));
        s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/a.6cs")]);
        s.exit();
    }
    assert_eq!(everything(&desk.at("home")), before);
}

/// Never 1: two folders of one name have two names in the solve, and each keeps its own whichever is opened first, so that
/// no shelf comes to be another file's. A third one takes neither name.
#[test]
fn a_folder_keeps_its_name() {
    let desk = Desk::new();
    for (file, body) in [("x/home/a.6cs", "x"), ("y/home/a.6cs", "y"), ("z/home/a.6cs", "z")] {
        desk.put(file, body.as_bytes());
    }
    let mut s = desk.sit();
    assert_eq!(s.folders.grant(&desk.at("x/home")).unwrap(), "home");
    assert_eq!(s.folders.grant(&desk.at("y/home")).unwrap(), "home-2");
    s.open("home/a.6cs");
    s.open("home-2/a.6cs");
    s.set("home-2/a.6cs", r#"{"shelf": "trials"}"#);
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/a.6cs")]);
    s.exit();

    let mut s = desk.sit();
    assert_eq!(s.has("home-2/a.6cs"), place("script", "trials", false, Some("a.6cs")), "the document that came back");
    assert_eq!(s.folders.grant(&desk.at("z/home")).unwrap(), "home-3");
    assert_eq!(s.folders.grant(&desk.at("y/home")).unwrap(), "home-2");
    assert_eq!(s.folders.grant(&desk.at("x/home")).unwrap(), "home");
    s.open("home/a.6cs");
    let contents = |s: &Sitting, id: &str| word(&s.docs.with(|store| store.document(id)).unwrap(), "contents");
    assert_eq!((contents(&s, "home/a.6cs"), contents(&s, "a.6cs")), ("x".to_owned(), "y".to_owned()));
    s.exit();

    // A folder that is not there now keeps its name for the day when it is.
    fs::rename(desk.at("x"), desk.at("away")).unwrap();
    let mut s = desk.sit();
    desk.put("w/home/a.6cs", b"w");
    assert_eq!(s.folders.grant(&desk.at("w/home")).unwrap(), "home-4");
    s.done(EXIT_ROW, &[]);
    drop(s);
    fs::rename(desk.at("away"), desk.at("x")).unwrap();
    let mut s = desk.sit();
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "a.6cs")]);
    assert_eq!(word(&s.open("home/a.6cs"), "file"), "home/a.6cs");
}

/// Never 1: a stop at any moment, without an exit, takes neither a file from the box nor a folder's name, also where every
/// document was closed before.
#[test]
fn a_stop_loses_no_file_of_the_box() {
    let desk = Desk::new();
    for (file, body) in [("x/home/a.6cs", "x"), ("y/home/a.6cs", "y"), ("y/home/b.6cs", "b")] {
        desk.put(file, body.as_bytes());
    }
    let contents = |s: &Sitting, id: &str| word(&s.docs.with(|store| store.document(id)).unwrap(), "contents");
    let mut s = desk.sit();
    s.folders.grant(&desk.at("x/home")).unwrap();
    assert_eq!(s.folders.grant(&desk.at("y/home")).unwrap(), "home-2");
    s.open("home/a.6cs");
    s.open("home-2/a.6cs");
    s.set("home-2/a.6cs", r#"{"shelf": "trials"}"#);
    drop(s);

    // Only the second one is opened now, and it is the second one still.
    let mut s = desk.sit();
    assert_eq!(s.files(), ["home-2/a.6cs", "home/a.6cs"]);
    assert_eq!(s.has("home-2/a.6cs"), place("script", "trials", false, None));
    s.open("home-2/a.6cs");
    assert_eq!(contents(&s, "home-2/a.6cs"), "y");
    s.done(DOCUMENT_SAVE_AS_ROW, &[("document", "home-2/a.6cs"), ("destination", "home-2/c.6cs")]);
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home-2/a.6cs")]);
    drop(s);

    for ends in [EXIT_ROW, ""] {
        let mut s = desk.sit();
        assert_eq!(s.files(), ["home-2/a.6cs", "home-2/c.6cs", "home/a.6cs"]);
        assert_eq!(s.has("home-2/c.6cs"), place("script", "trials", false, None));
        s.look();
        assert_eq!(s.there("home-2/c.6cs"), Value::Bool(true));
        s.open("home/a.6cs");
        assert_eq!(contents(&s, "home/a.6cs"), "x");
        s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/a.6cs")]);
        if !ends.is_empty() {
            s.done(ends, &[]);
        }
    }
}

/// Never 7: what the box writes reads back from the journal as it was written, and everything after it too: a file is taken
/// out, one is saved under another name, which writes two records, and the turns go on, back and on again. No step of a
/// history brings a file back into the box or takes one out.
#[test]
fn a_solve_goes_on_after_a_file_left_the_box() {
    for ends in [EXIT_ROW, ""] {
        let desk = Desk::new();
        for file in ["home/a.6nb", "home/b.6nb", "home/c.6nb"] {
            desk.put(file, &book(&[]));
        }
        let mut s = desk.sit();
        s.folders.grant(&desk.at("home")).unwrap();
        s.turn(1);
        for file in ["home/a.6nb", "home/b.6nb", "home/c.6nb"] {
            s.open(file);
        }
        s.set("home/a.6nb", r#"{"shelf": ""}"#);
        s.turn(5);
        s.set("home/b.6nb", r#"{"pinned": true}"#);
        s.done(DOCUMENT_SAVE_AS_ROW, &[("document", "home/b.6nb"), ("destination", "home/d.6nb")]);
        let box_now = ["home/b.6nb", "home/c.6nb", "home/d.6nb"];
        assert_eq!(s.in_the_box(), box_now);
        for row in ["session.undo", "session.redo", "session.undo"] {
            s.step(row);
            assert_eq!(s.in_the_box(), box_now, "{row}");
        }
        s.turn(9);
        s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/c.6nb")]);
        s.set("home/c.6nb", r#"{"shelf": ""}"#);
        s.turn(7);
        let stood = s.stands();
        if !ends.is_empty() {
            s.done(ends, &[]);
        }
        drop(s);

        let mut s = desk.sit();
        assert_eq!(s.layer.recovery(), None);
        assert_eq!(s.in_the_box(), ["home/b.6nb", "home/d.6nb"]);
        assert!(s.stands() == stood, "the solve is another one after it was opened again");
        s.step("session.undo");
        s.turn(3);
    }
}

/// A document that came back without its file still stands where its file stood, and takes its place along when it is saved
/// under another name.
#[test]
fn a_document_whose_folder_is_gone_keeps_its_place() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("other/x.6cs", b"x");
    let mut s = desk.sit();
    s.folders.grant(&desk.at("home")).unwrap();
    s.open("home/a.6cs");
    s.set("home/a.6cs", r#"{"pinned": true, "shelf": "trials"}"#);
    s.exit();
    fs::rename(desk.at("home"), desk.at("away")).unwrap();

    let mut s = desk.sit();
    assert_eq!(s.has("home/a.6cs"), place("script", "trials", true, Some("a.6cs")));
    let listed = s.docs.with(|store| store.listed("a.6cs")).unwrap();
    assert_eq!(listed.get("file"), Some(&Value::Null), "it has no file now");
    s.set("a.6cs", r#"{"shelf": "results"}"#);
    s.folders.grant(&desk.at("other")).unwrap();
    s.done(DOCUMENT_SAVE_AS_ROW, &[("document", "a.6cs"), ("destination", "other/b.6cs")]);
    assert_eq!(s.has("other/b.6cs"), place("script", "results", true, Some("a.6cs")));
    assert_eq!(s.has("home/a.6cs"), place("script", "results", false, None));
}

/// A look says which files are on the disk, and gives the pictures of the notebooks by notebook and cell. Before one, and
/// where nobody can look, it is not known. A file that is gone stays in the box, and one that is taken out stays on the disk.
#[test]
fn a_look_says_what_is_on_the_disk() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("home/b.6nb", &book(&[("ring.png", 48211), ("ring-2.png", 7)]));
    desk.put("home/c.6nb", b"{\"format\":");
    desk.put("home/d.6nb", &book(&[]));
    let mut s = desk.sit();
    s.folders.grant(&desk.at("home")).unwrap();
    for file in ["home/a.6cs", "home/b.6nb", "home/c.6nb", "home/d.6nb"] {
        s.open(file);
    }
    assert_eq!((s.there("home/a.6cs"), s.there("home/b.6nb")), (Value::Null, Value::Null));
    assert_eq!(s.picture_cells("home/b.6nb"), "null");
    assert_eq!(s.all()["home/a.6cs"].get("pictures"), None, "only a notebook has pictures");
    s.look();
    let yes = Value::Bool(true);
    assert_eq!((s.there("home/a.6cs"), s.there("home/b.6nb")), (yes.clone(), yes.clone()));
    let two = r#"[{"bytes":48211,"cell":"p0","name":"ring.png"},{"bytes":7,"cell":"p1","name":"ring-2.png"}]"#;
    assert_eq!(s.picture_cells("home/b.6nb"), two);
    assert_eq!((s.there("home/c.6nb"), s.picture_cells("home/c.6nb").as_str()), (yes, "null"), "it does not read");
    assert_eq!(s.picture_cells("home/d.6nb"), "[]");

    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/b.6nb")]);
    fs::remove_file(desk.at("home/b.6nb")).unwrap();
    assert_eq!(s.there("home/b.6nb"), Value::Bool(true), "nobody looked since");
    s.look();
    assert_eq!((s.there("home/b.6nb"), s.picture_cells("home/b.6nb").as_str()), (Value::Bool(false), "null"));
    s.set("home/d.6nb", r#"{"shelf": ""}"#);
    assert_eq!(s.files(), ["home/a.6cs", "home/b.6nb", "home/c.6nb"]);
    assert!(desk.at("home/d.6nb").exists());
    s.exit();

    // Nothing is known at the next sitting before a look, and that one needs no folder to be chosen.
    let s = desk.sit();
    assert_eq!(s.there("home/a.6cs"), Value::Null);
    s.look();
    assert_eq!((s.there("home/a.6cs"), s.there("home/b.6nb")), (Value::Bool(true), Value::Bool(false)));
    drop(s);
    fs::rename(desk.at("home"), desk.at("away")).unwrap();
    let s = desk.sit();
    s.look();
    assert_eq!(s.there("home/a.6cs"), Value::Null, "a folder that does not open says nothing of its files");
}

/// Folders whose reading waits for a word from the test, and that say which file they were asked for.
struct Slow {
    files: Folders,
    asked: Mutex<Sender<String>>,
    go: Mutex<Receiver<()>>,
}

impl Files for Slow {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.asked.lock().unwrap().send(file.to_owned()).unwrap();
        let _ = self.go.lock().unwrap().recv_timeout(Duration::from_secs(20));
        self.files.exists(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        self.files.place(file, make)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.files.write_at(place, bytes, published)
    }
}

/// Never 2: while a look waits for a slow disk, the documents and the box answer at once. A second wish while it runs is
/// done after it, by the same thread. Without a wish nobody looks.
#[test]
fn nobody_waits_for_a_look() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("home/b.6cs", b"two");
    let ((asked, hears), (word, go)) = (channel(), channel());
    let mut s =
        desk.sit_with(|folders| Box::new(Slow { files: folders, asked: Mutex::new(asked), go: Mutex::new(go) }));
    s.folders.grant(&desk.at("home")).unwrap();
    s.open("home/a.6cs");
    s.all();
    assert!(hears.try_recv().is_err(), "neither an opening nor an answer looks at the disk for the box");
    let wish = |s: &Sitting| s.docs.look_at(s.layer.in_the_box().map(|(file, _)| file.to_owned()).collect());
    wish(&s);
    assert_eq!(hears.recv_timeout(Duration::from_secs(20)).unwrap(), "home/a.6cs");
    let begun = Instant::now();
    assert!(s.docs.looking());
    s.open("home/b.6cs");
    s.docs.with(|store| store.edit("home/b.6cs", b"three")).unwrap();
    assert_eq!((s.there("home/a.6cs"), s.there("home/b.6cs")), (Value::Null, Value::Null));
    for _ in 0..3 {
        wish(&s);
    }
    assert!(begun.elapsed() < Duration::from_secs(10), "somebody waited for the look");
    for file in ["home/a.6cs", "home/b.6cs"] {
        word.send(()).unwrap();
        assert_eq!(hears.recv_timeout(Duration::from_secs(20)).unwrap(), file, "the wishes meanwhile are one look");
    }
    word.send(()).unwrap();
    s.seen();
    assert!(hears.try_recv().is_err());
    assert_eq!((s.there("home/a.6cs"), s.there("home/b.6cs")), (Value::Bool(true), Value::Bool(true)));

    // A look that is at work when the session goes ends with it.
    wish(&s);
    assert_eq!(hears.recv_timeout(Duration::from_secs(20)).unwrap(), "home/a.6cs");
    drop(s);
    word.send(()).unwrap();
    assert!(hears.recv_timeout(Duration::from_secs(20)).is_err(), "nobody looks for a session that is gone");
}

/// Never 4: the path of a folder is in `saves/places.json` alone, and a log that goes out says nothing of the box.
#[test]
fn the_box_tells_no_path_and_goes_into_no_log() {
    let desk = Desk::new();
    desk.put("secret-way/home/ring-tools.6cs", b"one");
    let mut s = desk.sit();
    s.folders.grant(&desk.at("secret-way/home")).unwrap();
    s.open("home/ring-tools.6cs");
    s.set("home/ring-tools.6cs", r#"{"pinned": true}"#);
    s.look();
    let told = json::object([("box", Value::Array(s.all().into_values().collect()))]).canonical();
    assert!(told.contains("home/ring-tools.6cs") && !told.contains("secret-way"), "{told}");
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/ring-tools.6cs")]);
    s.docs.export(LogFormat::Log, "home/out.c600log").unwrap();
    let out = String::from_utf8(fs::read(desk.at("secret-way/home/out.c600log")).unwrap()).unwrap();
    assert!(!out.contains("ring-tools") && !out.contains(BOX_ROW), "{out}");
    s.exit();
    let naming = |word: &str| -> Vec<String> {
        let all = everything(&desk.at("solve"))
            .into_iter()
            .filter(|(_, bytes)| bytes.windows(word.len()).any(|part| part == word.as_bytes()));
        all.map(|(file, _)| file.file_name().unwrap().to_str().unwrap().to_owned()).collect()
    };
    assert_eq!(naming("secret-way"), ["places.json"]);
}

/// Never 5: what `places.json` says of the folders is a hint. A strange name or path opens nothing, and costs no text its
/// file and no file its place in the box.
#[test]
fn a_strange_folder_in_the_places_opens_nothing() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("home/b.6cs", b"two");
    let mut s = desk.sit();
    s.folders.grant(&desk.at("home")).unwrap();
    s.open("home/a.6cs");
    s.open("home/b.6cs");
    s.done(DOCUMENT_CLOSE_ROW, &[("document", "home/b.6cs")]);
    s.exit();
    let places = desk.at("solve/saves/places.json");
    let kept = json::parse(&fs::read(&places).unwrap()).unwrap();
    let home = kept.get("folders").and_then(|all| all.get("home")).expect("the folder is kept").clone();
    let other = Desk::new();
    other.sit().exit();
    #[cfg(unix)]
    std::os::unix::fs::symlink(desk.at("home"), desk.at("link")).unwrap();
    let path = |at: PathBuf| at.to_str().unwrap().to_owned();
    let solve = path(desk.at("solve"));
    let mut strange = vec![
        ("the solve's own", solve.clone()),
        ("a folder in it", format!("{solve}/saves")),
        ("a folder that holds it", path(desk.0.clone())),
        ("another solve's", path(other.at("solve"))),
        ("no whole path", "home".to_owned()),
        ("a way back", format!("{solve}/../home")),
        ("nothing", String::new()),
        ("a file", path(desk.at("home/a.6cs"))),
    ];
    if cfg!(unix) {
        strange.push(("a link", path(desk.at("link"))));
    }
    for (what, at) in strange {
        let Value::Object(mut fields) = kept.clone() else { panic!("no object") };
        let folders =
            json::object([("home", home.clone()), ("way", text(&at)), ("a/b", home.clone()), ("", text(&at))]);
        fields.insert("folders".to_owned(), folders);
        fs::write(&places, Value::Object(fields).canonical()).unwrap();
        let mut s = desk.sit();
        let open = s.press(DOCUMENT_OPEN_ROW, json::object([("file", text("way/a.6cs"))]));
        assert_eq!(open.status.code(), Some(code::NOT_GRANTED), "{what}");
        assert_eq!(s.has("home/a.6cs"), place("script", "tools", false, Some("a.6cs")), "{what}");
        assert_eq!(word(&s.open("home/b.6cs"), "file"), "home/b.6cs", "{what}");
        assert_eq!(s.folders.names(), ["home"], "{what}");
    }
    for folders in
        [Value::Null, text("home"), Value::Array(vec![home.clone()]), json::object([("home", Value::Int(1))])]
    {
        let Value::Object(mut fields) = kept.clone() else { panic!("no object") };
        fields.insert("folders".to_owned(), folders);
        fs::write(&places, Value::Object(fields).canonical()).unwrap();
        let s = desk.sit();
        assert_eq!(s.files(), ["home/a.6cs", "home/b.6cs"]);
        let listed = s.docs.with(|store| store.listed("a.6cs")).unwrap();
        assert_eq!(listed.get("file"), Some(&text("home/a.6cs")), "the document has its file by its own path");
    }
}

// ----- 6 -----

/// Its own files are the copy's under the names that they have in the solve, also when `places.json` has another path for
/// that name, and after the copy was moved. What is saved there is not in the solve's file.
#[test]
fn a_copy_has_its_own_files_under_the_solves_names() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.put("home/sub/b.6cs", b"two");
    let mut solve = desk.sit();
    solve.folders.grant(&desk.at("home")).unwrap();
    solve.open("home/a.6cs");
    solve.exit();
    desk.sit_in_copy("copy").exit();
    desk.put("copy/files/home/a.6cs", b"one");
    desk.put("copy/files/home/sub/b.6cs", b"two");
    let before = everything(&desk.at("home"));
    for (folder, sitting) in [("copy", 1), ("moved", 2), ("moved", 3)] {
        if sitting == 2 {
            // It knows the solver's folder too, as an earlier sitting could have left it.
            let places = json::object([("folders", json::object([("home", text(desk.at("home").to_str().unwrap()))]))]);
            desk.put("copy/saves/places.json", places.canonical().as_bytes());
            fs::rename(desk.at("copy"), desk.at("moved")).unwrap();
        }
        let mut s = desk.sit_in_copy(folder);
        for (file, name) in [("home/a.6cs", "a"), ("home/sub/b.6cs", "b")] {
            let id = word(&s.open(file), "document");
            let now = format!("{name} {sitting}");
            s.docs.with(|store| store.edit(&id, now.as_bytes())).unwrap();
            s.done(DOCUMENT_SAVE_ROW, &[("document", &id)]);
            assert_eq!(fs::read(desk.at(folder).join("files").join(file)).unwrap(), now.as_bytes());
            s.done(DOCUMENT_CLOSE_ROW, &[("document", &id)]);
        }
        // The solver's own folder has another name there, and both keep theirs.
        let theirs = s.folders.grant(&desk.at("home")).unwrap();
        assert_ne!(theirs, "home");
        assert_eq!(s.folders.read(&format!("{theirs}/a.6cs")).unwrap(), b"one");
        assert_eq!(s.folders.read("home/a.6cs").unwrap(), format!("a {sitting}").as_bytes());
        s.exit();
        assert_eq!(everything(&desk.at("home")), before);
    }
}

/// The exception holds for the files of the copy alone, and for the copy alone.
#[test]
fn the_files_of_a_copy_are_documents_of_no_other_session() {
    let desk = Desk::new();
    desk.sit_in_copy("copy").exit();
    desk.put("copy/files/home/a.6cs", b"one");
    desk.put("copy/files/loose.6cs", b"loose");
    let inner = desk.at("copy/files/home/inner");
    drop(JournalStore::create(Box::new(FsDisk::new(&inner).unwrap())).unwrap());
    fs::write(inner.join("x.6cs"), "x").unwrap();
    let at = |name: &str| desk.at(&format!("copy/{name}"));
    let own = Folders::of_copy(&desk.at("copy")).unwrap();
    for refused in ["", "files", "saves", "objects", "files/home/inner"] {
        assert!(own.grant(&at(refused)).is_err(), "`{refused}` of the copy");
    }
    assert!(own.read("home/inner/x.6cs").is_err(), "a session's folder among them");
    assert_eq!(own.grant(&at("files/home")).unwrap(), "home", "the folder has its name already");
    // Another session, and the copy itself where nobody says that it is one.
    let solve = desk.sit();
    for other in [&solve.folders, &Folders::new(&desk.at("copy")).unwrap()] {
        assert_eq!(other.read("home/a.6cs").unwrap_err().code, code::NOT_GRANTED);
        assert!(other.grant(&at("files/home")).is_err());
    }
}

/// A link among them leads out of the copy, so its name is none.
#[cfg(unix)]
#[test]
fn a_link_is_no_folder_of_the_copy() {
    let desk = Desk::new();
    desk.put("home/a.6cs", b"one");
    desk.sit_in_copy("copy").exit();
    fs::create_dir(desk.at("copy/files")).unwrap();
    std::os::unix::fs::symlink(desk.at("home"), desk.at("copy/files/home")).unwrap();
    let own = Folders::of_copy(&desk.at("copy")).unwrap();
    assert_eq!(own.read("home/a.6cs").unwrap_err().code, code::NOT_GRANTED);
    fs::remove_file(desk.at("copy/files/home")).unwrap();
    fs::remove_dir(desk.at("copy/files")).unwrap();
    std::os::unix::fs::symlink(desk.at("home"), desk.at("copy/files")).unwrap();
    fs::create_dir(desk.at("home/home")).unwrap();
    desk.put("home/home/a.6cs", b"two");
    let own = Folders::of_copy(&desk.at("copy")).unwrap();
    assert_eq!(own.read("home/a.6cs").unwrap_err().code, code::NOT_GRANTED);
}
