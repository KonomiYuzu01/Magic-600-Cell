//! The notebook as a document (ADR-D01.59, .79; package P7-H1). What must never happen:
//!
//! 1. A notebook's file without its pictures beside it, or an old notebook one of whose pictures is gone or changed, after a
//!    stop at any step of a save, of a Save As or of the first save, after a full disk and after a folder that does not sync.
//! 2. A text or a picture of the solver lost by a stop, a full disk, a change on the disk, an exit or a folder that is gone,
//!    where a script keeps its text.
//! 3. A file in the solver's folder written over or deleted because a picture of a notebook has its name.
//! 4. A picture read from outside the notebook's own folder, through a name or a link, or one that no cell names.
//! 5. The session's copy of a picture taken away while a text of the session names it.
//! 6. A `.6cs` changed by opening, checking or closing it, and a script that runs because its notebook is opened or checked.
//! 7. A backup of the solve that lacks a picture which one of its texts names and does not say so.
//! 8. A log of the solve that lacks a notebook or a picture of the box, or has another one than the solver sees, and does not
//!    say so; one that was damaged and is taken in; and an import that writes over anything or forgets to say what it left.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use c600_command::documents::{Along, CheckedFile, BOX_ROW};
use c600_command::{
    code, CommandLayer, DocumentKind, Documents, Error, LogFormat, Secret, Shell, Status, Table, DOCUMENT_COMPILE_ROW,
    DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW, SESSION_DOCUMENT,
};
use c600_digest::sha256_hex;
use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_log::notebooks;
use c600_session::code::DISK_FULL;
use c600_session::disk::FsDisk;
use c600_session::documents::{
    on_durable_step, on_hard_link, on_points, DocumentStore, Files, Folders, FsFiles, MemFiles, NewPicture,
    PictureState, Place, Places, Point, SharedDocuments, Version,
};
use c600_session::fresh::{one_name, Fresh, Rules};
use c600_session::persist::backup::{Backup, Capacity, Fs, Meter};
use c600_session::persist::codec::{self, Json};
use c600_session::{admission, JournalStore};

const SESSION_FILE: &str = "session.c600log";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn id(answer: &Value) -> String {
    answer.get("document").and_then(Value::as_str).expect("a document").to_owned()
}

fn refusal<T: std::fmt::Debug>(answer: Result<T, Error>) -> &'static str {
    answer.expect_err("a refusal").code
}

/// A picture's bytes: nothing here looks into them.
fn picture(n: u8) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), &[n; 40]].concat()
}

fn picture_cell(id: &str, name: &str, bytes: &[u8]) -> Cell {
    let (name, sha256) = (name.to_owned(), sha256_hex(bytes));
    let body = Body::Picture { name, sha256, bytes: bytes.len() as u64, caption: String::new() };
    Cell { id: id.to_owned(), body, extra: Vec::new() }
}

/// A notebook's file with a text cell that says `says` and a cell for each of `pictures`.
fn notebook(says: &str, pictures: &[(&str, &[u8])]) -> Vec<u8> {
    let mut book = Notebook::new("Rings").unwrap();
    let first = Cell { id: "t".into(), body: Body::Text { text: says.into() }, extra: Vec::new() };
    let pictures = pictures.iter().enumerate().map(|(n, (name, bytes))| picture_cell(&format!("p{n}"), name, bytes));
    for (at, cell) in std::iter::once(first).chain(pictures).enumerate() {
        notebook::apply(&mut book, Edit::Insert { at, cell }).unwrap();
    }
    notebook::write(&book)
}

/// A folder of the test's own with a session's folder `solve` and the solver's folder `home`, which the session opens.
struct Desk {
    layer: CommandLayer<JournalStore>,
    /// The solver's hand on the rows.
    hand: Shell,
    /// The last of the fields: Windows removes no folder whose journal is open.
    root: Room,
}

/// A test's folder, which goes with its owner.
struct Room(PathBuf);

impl std::ops::Deref for Room {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

/// The documents of the session in `solve` before anything of it is read.
fn unread(solve: &Path, store: &JournalStore) -> (SharedDocuments, Folders) {
    let folders = Folders::new(solve).unwrap();
    let history = store.history_reader();
    let mut docs = DocumentStore::new(common::kernel(), Table::h08(), history, Box::new(folders.clone()), SESSION_FILE);
    docs.set_session_files(Box::new(FsFiles::inside(solve, "saves").unwrap()));
    docs.set_places(Places::default());
    (SharedDocuments::new(docs), folders)
}

fn opened(solve: &Path, store: &JournalStore) -> (SharedDocuments, Folders) {
    let (docs, folders) = unread(solve, store);
    docs.restore().unwrap();
    (docs, folders)
}

impl Desk {
    fn new() -> Desk {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("notebooks-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home")).expect("a test folder");
        let journal = JournalStore::create(Box::new(FsDisk::new(&root.join("solve")).unwrap())).unwrap();
        let (k, none) = (common::kernel(), ProtectedSet::none());
        let layer = CommandLayer::new(k.clone(), Table::h08(), Secret::fixed([7; 32]), journal, "s1", k.solved(), none);
        Desk { layer, hand: Shell::new(Secret::fixed([7; 32]), "hand"), root: Room(root) }
    }

    /// The session's documents as a start of the program finds them, with the solver's folder open.
    fn start(&self) -> SharedDocuments {
        let (docs, folders) = opened(&self.root.join("solve"), self.layer.store());
        assert_eq!(folders.grant(&self.root.join("home")).unwrap(), "home");
        docs
    }

    fn put(&self, file: &str, bytes: &[u8]) {
        let at = self.root.join(file);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }

    fn get(&self, file: &str) -> Vec<u8> {
        fs::read(self.root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// Closes the session and leaves its folder to the caller.
    fn leave(mut self) -> PathBuf {
        let root = std::mem::take(&mut self.root.0);
        drop(self);
        root
    }

    fn kept(&self) -> Vec<String> {
        files(&self.root.join("solve/saves/pictures")).into_keys().collect()
    }
}

/// The documents and the layer that knows them hold each other; without this the journal stays open.
impl Drop for Desk {
    fn drop(&mut self) {
        self.layer.refuse_documents(Error::new(code::ROW_NOT_BUILT, "the test is over"));
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
        let gone = fs::remove_dir_all(&self.0);
        assert!(gone.is_ok() || std::thread::panicking(), "{gone:?}");
    }
}

/// The files under `folder` by their names in it.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let Ok(entries) = fs::read_dir(folder) else { return found };
    for entry in entries.map(Result::unwrap) {
        let name = entry.file_name().into_string().unwrap();
        match entry.path().is_dir() {
            true => found.extend(files(&entry.path()).into_iter().map(|(at, bytes)| (format!("{name}/{at}"), bytes))),
            false => _ = found.insert(name, common::bytes_beside_an_open_solve(&entry.path())),
        }
    }
    found
}

/// The names that a file system shows, without what a stopped write left beside its target.
fn names(folder: &Path) -> Vec<String> {
    files(folder).into_keys().filter(|name| !name.contains("c600-")).collect()
}

/// The text of the notebook at `file`, once each of its pictures is seen to lie whole beside it.
fn whole(file: &Path) -> Vec<u8> {
    let bytes = fs::read(file).unwrap();
    let book = notebook::read(&bytes).unwrap();
    let folder = file.with_file_name(notebook::pictures_folder(file.file_name().unwrap().to_str().unwrap()).unwrap());
    for cell in book.cells() {
        if let Body::Picture { name, sha256, .. } = &cell.body {
            let there = fs::read(folder.join(name)).unwrap_or_else(|e| panic!("{name} of {}: {e}", file.display()));
            assert_eq!(sha256_hex(&there), *sha256, "{name} of {}", file.display());
        }
    }
    bytes
}

fn create(docs: &mut SharedDocuments, contents: &[u8]) -> String {
    let id = id(&docs.create(DocumentKind::Notebook).unwrap());
    docs.with(|s| s.edit(&id, contents)).unwrap();
    id
}

fn field(docs: &SharedDocuments, id: &str, name: &str) -> Value {
    docs.with(|s| s.document(id)).unwrap().get(name).cloned().unwrap_or(Value::Null)
}

fn contents(docs: &SharedDocuments, id: &str) -> Vec<u8> {
    field(docs, id, "contents").as_str().unwrap().as_bytes().to_vec()
}

fn dirty(docs: &SharedDocuments, id: &str) -> bool {
    field(docs, id, "dirty") == Value::Bool(true)
}

/// The picture is whole and has the bytes that its cell names.
fn shows(docs: &SharedDocuments, id: &str, name: &str, bytes: &[u8]) {
    assert_eq!(docs.picture(id, name).unwrap(), (PictureState::Whole, bytes.to_vec()), "{name}");
}

fn told(answer: &Value) -> String {
    answer.get("pictures").expect("a notebook's save says so").canonical()
}

// ----- the kind -----

/// `file.document.new` makes a notebook without cells, its file is a `.6nb`, and no document changes its kind by a save.
#[test]
fn a_notebook_is_a_third_kind_of_document() {
    let mut desk = Desk::new();
    let mut docs = desk.start();
    desk.layer.set_documents(Box::new(docs.clone()));
    let mut shell = Shell::new(Secret::fixed([7; 32]), "shell");
    let new = |kind: &str| json::object([("kind", text(kind))]);
    let made = shell.invoke(&mut desk.layer, DOCUMENT_NEW_ROW, new("notebook")).unwrap();
    let Status::Completed(done) = &made.status else { panic!("{:?}", made.status) };
    let answer = desk.layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().clone();
    assert_eq!(answer.get("kind"), Some(&text("notebook")));
    let book = id(&answer);
    assert_eq!(contents(&docs, &book), notebook::write(&Notebook::new("").unwrap()));
    let other = shell.invoke(&mut desk.layer, DOCUMENT_NEW_ROW, new("sheet")).unwrap();
    assert_eq!(other.status.code(), Some(code::ARGUMENT_FORM));

    for wrong in ["home/a.6cs", "home/a.c600log", "home/a", "home/.6nb", "home/a.6nb "] {
        assert_eq!(refusal(docs.save_as(&book, wrong)), code::ARGUMENT_FORM, "{wrong}");
    }
    docs.save_as(&book, "home/a.6nb").unwrap();
    assert_eq!(names(&desk.root.join("home")), ["a.6nb"], "no folder for no pictures");
    let script = id(&docs.create(DocumentKind::Script).unwrap());
    assert_eq!(refusal(docs.save_as(&script, "home/b.6nb")), code::ARGUMENT_FORM);
    docs.close(&book, false).unwrap();
    let opened = docs.open("home/a.6nb").unwrap();
    assert_eq!((opened.get("kind"), opened.get("dirty")), (Some(&text("notebook")), Some(&Value::Bool(false))));
}

/// A check of a notebook reads its text and diagnoses its scripts, each problem with its cell. It runs none: the script that
/// would never end gives an answer.
#[test]
fn a_check_of_a_notebook_names_the_cell_and_runs_nothing() {
    let mut desk = Desk::new();
    let mut docs = desk.start();
    let script = |id: &str, text: &str| {
        let body = Body::Script { module: format!("m-{id}"), text: text.into(), result: None };
        Cell { id: id.into(), body, extra: Vec::new() }
    };
    let mut book = Notebook::new("t").unwrap();
    // The last one is whole, with the line ends of Windows.
    let whole = "edition \"6cs-1\";\nmodule m requires [];\n\nexport fn f() -> Nat effects [] {\n    return 1;\n}\n";
    let cells = [script("a", ""), script("b", "query {"), script("c", "%"), script("d", &whole.replace('\n', "\r\n"))];
    for (at, cell) in cells.into_iter().enumerate() {
        notebook::apply(&mut book, Edit::Insert { at, cell }).unwrap();
    }
    let made = create(&mut docs, &notebook::write(&book));
    let before = files(&desk.root);
    let answer = docs.compile(&made).unwrap();
    assert_eq!(answer.get("kind"), Some(&text("notebook")));
    assert_eq!((answer.get("passed"), answer.get("state")), (Some(&Value::Bool(false)), Some(&Value::Null)));
    let problems = answer.get("problems").and_then(Value::as_array).unwrap();
    // Each script says what the same text says as a document of its own.
    let mut expected = Vec::new();
    for (cell, source) in [(1, ""), (2, "query {"), (3, "%")] {
        let alone = id(&docs.create(DocumentKind::Script).unwrap());
        docs.with(|s| s.edit(&alone, source.as_bytes())).unwrap();
        for problem in docs.compile(&alone).unwrap().get("problems").and_then(Value::as_array).unwrap() {
            expected.push((Value::Int(cell), problem.get("code").unwrap().clone(), problem.get("message").cloned()));
        }
    }
    let found = problems
        .iter()
        .map(|p| (p.get("cell").unwrap().clone(), p.get("code").unwrap().clone(), p.get("message").cloned()));
    assert_eq!(found.collect::<Vec<_>>(), expected);
    assert!(expected.iter().any(|(cell, ..)| *cell == Value::Int(3)));
    assert!(problems.iter().all(|problem| problem.get("cell") != Some(&Value::Int(4))), "{answer:?}");
    assert_eq!(files(&desk.root), before);

    // A text that is no notebook has its line and its cell.
    let broken = String::from_utf8(notebook("one", &[]))
        .unwrap()
        .replace("\"kind\":\"text\",\"text\"", "\"kind\":\"text\",\"txt\"");
    docs.with(|s| s.edit(&made, broken.as_bytes())).unwrap();
    let answer = docs.compile(&made).unwrap();
    let problems = answer.get("problems").and_then(Value::as_array).unwrap();
    assert_eq!(problems.len(), 1, "{answer:?}");
    assert_eq!((problems[0].get("cell"), problems[0].get("line")), (Some(&Value::Int(1)), Some(&Value::Int(2))));

    // The row gives the same answer, as a job of the exclusive lane.
    desk.layer.set_documents(Box::new(docs.clone()));
    let mut shell = Shell::new(Secret::fixed([7; 32]), "shell");
    let args = json::object([("document", text(&made))]);
    let started = shell.invoke(&mut desk.layer, DOCUMENT_COMPILE_ROW, args).unwrap();
    assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
    assert_eq!(desk.layer.run_jobs(), 1);
    let done = desk.layer.kernel_outcome(&c600_command::Caller::Shell, &started.command, &started.request);
    let Status::Completed(done) = done.status else { panic!("{:?}", done.status) };
    assert_eq!(desk.layer.document_result(&done.result.unwrap().digest), Some(&answer));
}

/// Opening, checking, showing and closing a script, and saving it without a change, leave each of its bytes.
#[test]
fn a_script_keeps_its_bytes_whatever_they_are() {
    let desk = Desk::new();
    for (n, bytes) in [b"a\r\nb \r\n\t".as_slice(), b"\xef\xbb\xbfx", b"\xff\xfe\x00", b""].into_iter().enumerate() {
        let file = format!("home/{n}.6cs");
        desk.put(&file, bytes);
        let before = fs::metadata(desk.root.join(&file)).unwrap().modified().unwrap();
        let mut docs = desk.start();
        assert_eq!(docs.open(&file).unwrap().get("kind"), Some(&text("script")));
        let _ = docs.compile(&file);
        docs.with(|s| s.document(&file)).unwrap();
        assert_eq!(refusal(docs.picture(&file, "a.png")), code::ARGUMENT_FORM);
        assert_eq!(refusal(docs.add_picture(&file, "a.png", &picture(1))), code::ARGUMENT_FORM);
        docs.exit().unwrap();
        docs.close(&file, false).unwrap();
        assert_eq!(fs::metadata(desk.root.join(&file)).unwrap().modified().unwrap(), before, "nothing wrote it");
        docs.open(&file).unwrap();
        docs.save(&file).unwrap();
        assert_eq!(desk.get(&file), bytes);
        docs.close(&file, false).unwrap();
        docs.exit().unwrap();
    }
}

// ----- what a script's text has, a notebook's has too -----

/// The two kinds with a file's name and three texts of each.
fn kinds() -> [(DocumentKind, &'static str, [Vec<u8>; 3]); 2] {
    [
        (DocumentKind::Script, "a.6cs", ["one", "two", "three"].map(|text| text.as_bytes().to_vec())),
        (DocumentKind::Notebook, "a.6nb", ["one", "two", "three"].map(|text| notebook(text, &[]))),
    ]
}

#[test]
fn a_document_of_either_kind_is_saved_and_comes_back() {
    for (kind, name, [one, two, three]) in kinds() {
        let desk = Desk::new();
        let (mut docs, file) = (desk.start(), format!("home/{name}"));
        // An untitled one comes back untitled and unsaved.
        let made = id(&docs.create(kind).unwrap());
        docs.with(|s| s.edit(&made, &one)).unwrap();
        assert_eq!(refusal(docs.save(&made)), code::ARGUMENT_FORM, "an untitled one has no file");
        docs.exit().unwrap();
        drop(docs);
        let mut docs = desk.start();
        assert_eq!((contents(&docs, &made), dirty(&docs, &made)), (one.clone(), true));
        assert_eq!(field(&docs, &made, "kind"), text(kind.name()));
        // It is saved, and saved again.
        docs.save_as(&made, &file).unwrap();
        assert_eq!((desk.get(&file), dirty(&docs, &made)), (one.clone(), false));
        docs.with(|s| s.edit(&made, &two)).unwrap();
        docs.save(&made).unwrap();
        assert_eq!((desk.get(&file), dirty(&docs, &made)), (two.clone(), false));
        // The file has one document.
        assert_eq!(id(&docs.open(&file).unwrap()), made);
        let other = id(&docs.create(kind).unwrap());
        assert_eq!(refusal(docs.save_as(&other, &file)), code::ARGUMENT_FORM);
        assert_eq!(desk.get(&file), two);
        docs.close(&other, true).unwrap();
        // What is unsaved at an exit comes back with its file.
        docs.with(|s| s.edit(&made, &three)).unwrap();
        assert_eq!(refusal(docs.close(&made, false)), code::CONFIRMATION_REQUIRED);
        docs.exit().unwrap();
        drop(docs);
        let mut docs = desk.start();
        let back = docs.with(|s| s.open_documents().into_iter().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(back.len(), 1);
        assert_eq!((contents(&docs, &back[0]), field(&docs, &back[0], "file")), (three.clone(), text(&file)));
        assert!(dirty(&docs, &back[0]));
        assert_eq!(desk.get(&file), two);
        docs.save(&back[0]).unwrap();
        assert_eq!(desk.get(&file), three);
    }
}

#[test]
fn a_file_of_either_kind_that_changed_is_never_written_over() {
    for (_, name, [one, two, three]) in kinds() {
        for version in [Version::Text, Version::File] {
            let desk = Desk::new();
            let file = format!("home/{name}");
            desk.put(&file, &one);
            let mut docs = desk.start();
            docs.open(&file).unwrap();
            docs.with(|s| s.edit(&file, &two)).unwrap();
            desk.put(&file, &three);
            assert_eq!(refusal(docs.save(&file)), code::CONFIRMATION_REQUIRED);
            assert_eq!((desk.get(&file), contents(&docs, &file)), (three.clone(), two.clone()));
            let shown = docs.on_disk(&file).unwrap();
            let there = shown.get("disk").unwrap();
            assert_eq!(there.get("contents").and_then(Value::as_str).map(str::as_bytes), Some(&three[..]));
            let (mark, sha256) = (docs.with(|s| s.mark(&file)).unwrap(), sha256_hex(&three));
            docs.choose(&mark, &sha256, version).unwrap();
            docs.save(&file).unwrap();
            let expected = if version == Version::Text { &two } else { &three };
            assert_eq!((&desk.get(&file), &contents(&docs, &file)), (expected, expected));
        }
    }
}

#[test]
fn a_folder_that_is_gone_keeps_the_text_of_either_kind() {
    for (_, name, [one, two, _]) in kinds() {
        let desk = Desk::new();
        let file = format!("home/{name}");
        desk.put(&file, &one);
        let mut docs = desk.start();
        docs.open(&file).unwrap();
        docs.with(|s| s.edit(&file, &two)).unwrap();
        docs.exit().unwrap();
        drop(docs);
        fs::rename(desk.root.join("home"), desk.root.join("away")).unwrap();
        fs::create_dir(desk.root.join("other")).unwrap();
        let (mut docs, folders) = opened(&desk.root.join("solve"), desk.layer.store());
        assert_eq!((contents(&docs, name), dirty(&docs, name)), (two.clone(), true));
        assert!(docs.save(name).is_err());
        assert_eq!(refusal(docs.close(name, false)), code::CONFIRMATION_REQUIRED);
        assert_eq!(folders.grant(&desk.root.join("other")).unwrap(), "other");
        docs.save_as(name, &format!("other/{name}")).unwrap();
        assert_eq!(desk.get(&format!("other/{name}")), two);
        assert_eq!(desk.get(&format!("away/{name}")), one);
    }
}

/// Makes the file at `name` have `size` bytes, which take no place on the disk.
fn sized(desk: &Desk, name: &str, size: u64) {
    let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(desk.root.join(name)).unwrap();
    file.set_len(size).unwrap();
}

/// Never: a file that is read whole although it is larger than one of its kind can be. It is refused with the limit that its
/// kind has, and nothing opens. One of exactly that size is read.
#[test]
fn a_file_that_is_too_large_for_its_kind_is_refused_in_words() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let said = |file: &str, most: u64| {
        let detail = format!("`{file}` is too large: such a file can have up to {most} MB");
        ("PS1:resource_limit.persistence_size", detail)
    };
    for (name, most) in [("a.6cs", 8), ("a.6nb", 16), ("a.c600log", 68)] {
        let file = format!("home/{name}");
        sized(&desk, &file, (most << 20) + 1);
        let refused = docs.open(&file).unwrap_err();
        assert_eq!((refused.code, refused.detail), said(&file, most));
        assert_eq!(docs.with(|s| s.open_documents().len()), 0, "{name}");
        // The refused one holds no place.
        sized(&desk, &file, most << 20);
        docs.open(&file).unwrap();
        docs.close(&file, false).unwrap();
    }
    for (name, most) in [("b.c600log", 68), ("b.c600.json", 16), ("b.c600.json.gz", 16), ("b.log", 16)] {
        let file = format!("home/{name}");
        sized(&desk, &file, (most << 20) + 1);
        let refused = docs.check(&file).unwrap_err();
        assert_eq!((refused.code, refused.detail), said(&file, most));
    }
    // One that grew after its check.
    let file = "home/c.c600log".to_owned();
    docs.export(LogFormat::Log, &file).unwrap();
    let sha256 = docs.check(&file).unwrap().get("sha256").and_then(Value::as_str).unwrap().to_owned();
    sized(&desk, &file, (68 << 20) + 1);
    let refused = docs.import_plan(&CheckedFile { file: file.clone(), sha256 }).err().expect("a refusal");
    assert_eq!((refused.code, refused.detail), said(&file, 68));
}

/// Another program makes the file of an open document that large. The document keeps its text, the look says why it shows
/// nothing, and the next save goes over nothing without asking, here and after a restart.
#[test]
fn a_file_that_became_too_large_takes_no_text() {
    for (kind, name, [one, two, _]) in kinds() {
        let (desk, file) = (Desk::new(), format!("home/{name}"));
        desk.put(&file, &one);
        let mut docs = desk.start();
        docs.open(&file).unwrap();
        docs.with(|s| s.edit(&file, &two)).unwrap();
        let size = if kind == DocumentKind::Script { 8 << 20 } else { 16 << 20 } + 1;
        sized(&desk, &file, size);
        for _ in 0..2 {
            let id = docs.with(|s| s.open_documents()[0].to_owned());
            let refused = docs.on_disk(&id).unwrap_err();
            assert!(refused.detail.contains("is too large"), "{}", refused.detail);
            assert_eq!(refusal(docs.save(&id)), code::CONFIRMATION_REQUIRED);
            assert_eq!((contents(&docs, &id), dirty(&docs, &id)), (two.clone(), true));
            assert_eq!(fs::metadata(desk.root.join(&file)).unwrap().len(), size);
            docs.exit().unwrap();
            drop(docs);
            docs = desk.start();
        }
        let id = docs.with(|s| s.open_documents()[0].to_owned());
        docs.save_as(&id, &format!("home/other-{name}")).unwrap();
        assert_eq!(desk.get(&format!("home/other-{name}")), two);
    }
}

/// A script that the solver typed beyond that size is saved each time: what stands in its file is known by its digest.
#[test]
fn a_script_of_any_size_is_saved_again() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let made = id(&docs.create(DocumentKind::Script).unwrap());
    let text_of = |n: u8| vec![b'0' + n; (8 << 20) + 5];
    docs.with(|s| s.edit(&made, &text_of(1))).unwrap();
    let big = id(&docs.save_as(&made, "home/big.6cs").unwrap());
    for n in 2..4 {
        docs.with(|s| s.edit(&big, &text_of(n))).unwrap();
        docs.save(&big).unwrap();
        assert!(desk.get("home/big.6cs") == text_of(n), "{n}");
        assert!(!dirty(&docs, &big));
    }
}

// ----- pictures -----

/// A new picture lies in the session's own files until a save puts it beside the notebook; a Save As takes the pictures
/// along, and the old file keeps its own.
#[test]
fn pictures_go_with_their_notebook() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[]));
    let (a, b) = (picture(1), picture(2));
    let cell = docs.add_picture(&made, "ring.png", &a).unwrap();
    let expected = format!(r#"{{"bytes":{},"name":"ring.png","sha256":"{}"}}"#, a.len(), sha256_hex(&a));
    assert_eq!(cell.canonical(), expected);
    assert!(names(&desk.root.join("home")).is_empty() && desk.kept() == [sha256_hex(&a)]);
    assert_eq!(refusal(docs.picture(&made, "ring.png")), code::ARGUMENT_FORM, "no cell has it yet");
    let one = notebook("one", &[("ring.png", &a)]);
    docs.with(|s| s.edit(&made, &one)).unwrap();
    shows(&docs, &made, "ring.png", &a);

    // It is there after an exit, and the first save puts it beside the notebook.
    docs.exit().unwrap();
    drop(docs);
    let mut docs = desk.start();
    shows(&docs, &made, "ring.png", &a);
    let saved = docs.save_as(&made, "home/deep/ring.6nb").unwrap();
    assert_eq!((told(&saved).as_str(), saved.get("problem")), ("[]", Some(&Value::Null)));
    assert_eq!(names(&desk.root.join("home")), ["deep/ring.6nb", "deep/ring.files/ring.png"]);
    assert_eq!(whole(&desk.root.join("home/deep/ring.6nb")), one);

    // Another picture of that name gets another one, whatever its case, and the next save adds it.
    let cell = docs.add_picture(&made, "RING.png", &b).unwrap();
    assert_eq!(cell.get("name"), Some(&text("RING-2.png")));
    assert_eq!(docs.add_picture(&made, "ring.png", &a).unwrap().get("name"), Some(&text("ring.png")), "the same one");
    let two = notebook("two", &[("ring.png", &a), ("RING-2.png", &b)]);
    docs.with(|s| s.edit(&made, &two)).unwrap();
    docs.save(&made).unwrap();
    assert_eq!(whole(&desk.root.join("home/deep/ring.6nb")), two);

    // A Save As of a changed text: the old file and its pictures stay as they were saved.
    let c = picture(3);
    let third = docs.add_picture(&made, "c.webp", &c).unwrap();
    assert_eq!(third.get("name"), Some(&text("c.webp")));
    let three = notebook("three", &[("ring.png", &a), ("c.webp", &c)]);
    docs.with(|s| s.edit(&made, &three)).unwrap();
    let before = files(&desk.root.join("home/0"));
    docs.save_as(&made, "home/new.6nb").unwrap();
    assert_eq!(files(&desk.root.join("home/0")), before);
    assert_eq!(whole(&desk.root.join("home/new.6nb")), three);
    assert_eq!(names(&desk.root.join("home")).len(), 3 + 3);
    shows(&docs, &made, "c.webp", &c);
    // Over an older one of its own, whose pictures it has: they stay, and the text is the new one.
    let four = notebook("four", &[("ring.png", &a)]);
    docs.with(|s| s.edit(&made, &four)).unwrap();
    docs.save_as(&made, "home/deep/ring.6nb").unwrap();
    assert_eq!(whole(&desk.root.join("home/deep/ring.6nb")), four);
    assert!(desk.get("home/deep/ring.files/RING-2.png") == b, "a picture without a cell is never deleted");

    // A cell keeps its picture's name also where no file has it: the text says which picture that is.
    let other = create(&mut docs, &notebook("five", &[("ring.png", &a)]));
    assert_eq!(docs.add_picture(&other, "ring.png", &b).unwrap().get("name"), Some(&text("ring-2.png")));
    assert_eq!(docs.add_picture(&other, "ring.png", &a).unwrap().get("name"), Some(&text("ring.png")));
}

/// A drive that compares names without their case, as the documents meet one on Windows: a file and a folder answer to the
/// name that they have, and to no other one that means them. It counts the looks at names.
#[derive(Clone)]
struct Caseless {
    files: MemFiles,
    names: Arc<Mutex<Vec<String>>>,
    looks: Arc<AtomicUsize>,
    /// A folder that does not open.
    closed: Option<&'static str>,
}

impl Caseless {
    fn new(start: &[(&str, &[u8])]) -> Caseless {
        let files = MemFiles::new();
        start.iter().for_each(|(name, bytes)| files.put(name, bytes));
        let names = start.iter().map(|(name, _)| name.to_string()).collect();
        Caseless { files, names: Arc::new(Mutex::new(names)), looks: Arc::default(), closed: None }
    }

    fn docs(&self, desk: &Desk) -> SharedDocuments {
        let history = desk.layer.store().history_reader();
        let files = Box::new(self.clone());
        let mut store = DocumentStore::new(common::kernel(), Table::h08(), history, files, SESSION_FILE);
        store.set_session_files(Box::new(MemFiles::new()));
        SharedDocuments::new(store)
    }

    fn own(&self, file: &str) -> Result<(), Error> {
        self.looks.fetch_add(1, Ordering::Relaxed);
        let real = self.spelled(file);
        let closed = self.closed.is_some_and(|folder| file.starts_with(folder));
        (real == file && !closed)
            .then_some(())
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, format!("`{file}` is named `{real}`")))
    }

    fn all(&self) -> Vec<String> {
        let mut names = self.names.lock().unwrap().clone();
        names.sort();
        names
    }
}

impl Files for Caseless {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.own(file)?;
        self.files.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.own(place.name())?;
        self.files.write_at(place, bytes, published)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.own(place.name())?;
        self.names.lock().unwrap().push(place.name().to_owned());
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.own(file)?;
        self.files.exists(file)
    }

    fn discard(&self, place: &Place, sha256: &str) -> Result<(), Error> {
        self.files.discard(place, sha256)
    }

    fn spelled(&self, file: &str) -> String {
        let parts: Vec<&str> = file.split('/').collect();
        let same = |name: &String| {
            let there = name.split('/').zip(&parts).take_while(|(a, b)| a.eq_ignore_ascii_case(b));
            there.map(|(real, _)| real.to_owned()).collect::<Vec<_>>()
        };
        let names = self.names.lock().unwrap();
        let mut real = names.iter().map(same).max_by_key(Vec::len).unwrap_or_default();
        real.extend(parts[real.len()..].iter().map(|part| part.to_string()));
        real.join("/")
    }
}

/// A rename that changes only the letters' case, of the notebook or of a picture, takes no picture from it where the file
/// system does not look at the case. The next picture has a place beside the others, and no second folder is made.
#[test]
fn a_rename_of_the_case_alone_keeps_the_pictures() {
    let desk = Desk::new();
    let (red, blue, green) = (picture(1), picture(2), picture(3));
    let book = notebook("one", &[("red.png", &red), ("blue.png", &blue)]);
    let start = [("home/Ring.6nb", &book[..]), ("home/ring.files/red.png", &red), ("home/ring.files/Blue.PNG", &blue)];
    let disk = Caseless::new(&start);
    let mut docs = disk.docs(&desk);
    let id = id(&docs.open("home/Ring.6nb").unwrap());
    shows(&docs, &id, "red.png", &red);
    shows(&docs, &id, "blue.png", &blue);

    disk.looks.store(0, Ordering::Relaxed);
    let cell = docs.add_picture(&id, "RED.png", &green).unwrap();
    assert_eq!(cell.get("name"), Some(&text("RED-2.png")));
    assert!(disk.looks.load(Ordering::Relaxed) < 20, "{:?} looks", disk.looks);
    let two = notebook("two", &[("red.png", &red), ("blue.png", &blue), ("RED-2.png", &green)]);
    docs.with(|s| s.edit(&id, &two)).unwrap();
    assert_eq!(told(&docs.save(&id).unwrap()), "[]");
    let expected =
        ["home/Ring.6nb", "home/ring.files/Blue.PNG", "home/ring.files/RED-2.png", "home/ring.files/red.png"];
    assert_eq!(disk.all(), expected);
    assert_eq!(disk.files.get("home/ring.files/RED-2.png"), Some(green));
}

/// A folder of pictures that does not open is asked once, and not for each of ten thousand names, and the refusal names it.
#[test]
fn a_picture_asks_a_closed_folder_once() {
    let desk = Desk::new();
    let mut disk = Caseless::new(&[("home/ring.6nb", &notebook("one", &[])), ("home/ring.files/a.png", b"a")]);
    disk.closed = Some("home/ring.files");
    let mut docs = disk.docs(&desk);
    let id = id(&docs.open("home/ring.6nb").unwrap());
    disk.looks.store(0, Ordering::Relaxed);
    let refused = docs.add_picture(&id, "red.png", &picture(1)).unwrap_err();
    assert!(refused.detail.contains("home/ring.files"), "{}", refused.detail);
    assert!(disk.looks.load(Ordering::Relaxed) < 10, "{:?} looks", disk.looks);
}

/// A drive that is pulled out, or a folder that another one stands for, holds no picture back: it is kept with the solve, as
/// for a notebook without a file, and the next save puts it beside the notebook once the folder is there again.
#[test]
#[cfg_attr(
    windows,
    ignore = "Windows lets nobody move a folder that the program has open, so no test can take one away"
)]
fn a_picture_needs_no_drive() {
    type Gone = (&'static str, fn(&Path), fn(&Path));
    let gone: [Gone; 4] = [
        (
            "the drive",
            |at| fs::rename(at.join("home"), at.join("away")).unwrap(),
            |at| fs::rename(at.join("away"), at.join("home")).unwrap(),
        ),
        (
            "another folder there",
            |at| {
                fs::rename(at.join("home"), at.join("away")).unwrap();
                fs::create_dir(at.join("home")).unwrap();
            },
            |at| {
                fs::remove_dir(at.join("home")).unwrap();
                fs::rename(at.join("away"), at.join("home")).unwrap();
            },
        ),
        (
            "the folder in it",
            |at| fs::rename(at.join("home/deep"), at.join("away")).unwrap(),
            |at| fs::rename(at.join("away"), at.join("home/deep")).unwrap(),
        ),
        (
            "a file for the folder in it",
            |at| {
                fs::rename(at.join("home/deep"), at.join("away")).unwrap();
                fs::write(at.join("home/deep"), b"").unwrap();
            },
            |at| {
                fs::remove_file(at.join("home/deep")).unwrap();
                fs::rename(at.join("away"), at.join("home/deep")).unwrap();
            },
        ),
    ];
    for (what, goes, comes) in gone {
        let (desk, red, blue) = (Desk::new(), picture(1), picture(2));
        desk.put("home/deep/a.6nb", &notebook("one", &[("red.png", &red)]));
        desk.put("home/deep/a.files/red.png", &red);
        let mut docs = desk.start();
        let id = id(&docs.open("home/deep/a.6nb").unwrap());
        goes(&desk.root);
        let cell = docs.add_picture(&id, "blue.png", &blue).unwrap_or_else(|e| panic!("{what}: {}", e.detail));
        assert_eq!(cell.get("name"), Some(&text("blue.png")), "{what}");
        assert_eq!(cell.get("sha256"), Some(&text(&sha256_hex(&blue))), "{what}");
        let two = notebook("two", &[("red.png", &red), ("blue.png", &blue)]);
        docs.with(|s| s.edit(&id, &two)).unwrap();
        shows(&docs, &id, "blue.png", &blue);
        // A name that a cell has is still no other picture's.
        let other = docs.add_picture(&id, "blue.png", &picture(3)).unwrap();
        assert_eq!(other.get("name"), Some(&text("blue-2.png")), "{what}");
        // And so it is with one that the window asks for with its cell.
        let green = picture(4);
        let cell =
            docs.worker(Arc::default()).picture_cell((&id, number(&docs, &id)), &asked("green.png", None, &green));
        let cell = cell.unwrap_or_else(|e| panic!("{what}: {}", e.detail));
        docs.with(|s| s.put_picture_cell(&cell)).unwrap().unwrap();
        shows(&docs, &id, "green.png", &green);
        comes(&desk.root);
        assert_eq!(told(&docs.save(&id).unwrap()), "[]", "{what}");
        assert_eq!(desk.get("home/deep/a.files/blue.png"), blue, "{what}");
        assert_eq!(desk.get("home/deep/a.files/green.png"), green, "{what}");
        shows(&docs, &id, "red.png", &red);
    }
}

/// What is no picture for a notebook is refused and kept nowhere.
#[test]
fn only_a_picture_is_kept_as_one() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[]));
    let bad = [
        "",
        "ring",
        "ring.exe",
        "ring.png.exe",
        "a/ring.png",
        "a\\ring.png",
        "../ring.png",
        "..",
        "C:ring.png",
        "NUL.png",
        "com1.png",
        "ring.png.",
        "ring.png ",
        "ring.png:x",
        "a\nb.png",
    ];
    for name in bad {
        assert_eq!(refusal(docs.add_picture(&made, name, &picture(1))), code::ARGUMENT_FORM, "{name:?}");
    }
    assert_eq!(refusal(docs.add_picture(&made, "a.png", b"")), code::ARGUMENT_FORM);
    let most = vec![7; notebook::MAX_PICTURE_BYTES as usize + 1];
    assert_eq!(refusal(docs.add_picture(&made, "a.png", &most)), code::ARGUMENT_FORM);
    docs.with(|s| s.edit(&made, b"no notebook")).unwrap();
    assert_eq!(refusal(docs.add_picture(&made, "a.png", &picture(1))), code::ARGUMENT_FORM);
    assert_eq!(refusal(docs.add_picture(SESSION_DOCUMENT, "a.png", &picture(1))), code::ARGUMENT_FORM);
    assert_eq!(refusal(docs.add_picture("nobody", "a.png", &picture(1))), code::ARGUMENT_FORM);
    // A script has no pictures, whatever its text looks like.
    let new = docs.create(DocumentKind::Script).unwrap();
    let script = id(&new);
    docs.with(|s| s.edit(&script, &notebook("one", &[("a.png", &picture(1))]))).unwrap();
    assert_eq!(refusal(docs.add_picture(&script, "a.png", &picture(1))), code::ARGUMENT_FORM);
    assert_eq!(refusal(docs.picture(&script, "a.png")), code::ARGUMENT_FORM);
    assert_eq!(desk.kept(), Vec::<String>::new());
    docs.with(|s| s.edit(&made, &notebook("one", &[]))).unwrap();
    docs.add_picture(&made, "a.png", &most[1..]).unwrap();
    assert_eq!(desk.kept().len(), 1);
}

/// Only what a cell names is read, and only in the folder beside the notebook: no link leads out of it.
#[test]
fn no_picture_is_read_from_outside_the_notebooks_folder() {
    let desk = Desk::new();
    let secret = picture(9);
    desk.put("home/secret.png", &secret);
    desk.put("elsewhere/secret.png", &secret);
    desk.put("home/ring.files/other.png", &secret);
    desk.put("home/ring.6nb", &notebook("one", &[("secret.png", &secret)]));
    let mut docs = desk.start();
    docs.open("home/ring.6nb").unwrap();
    let look = |docs: &SharedDocuments, name: &str| {
        docs.picture("home/ring.6nb", name).map(|(state, bytes)| (state, bytes.len()))
    };
    assert_eq!(look(&docs, "secret.png"), Ok((PictureState::Missing, 0)));
    for name in ["other.png", "../secret.png", "", "ring.files/other.png"] {
        assert_eq!(refusal(look(&docs, name)), code::ARGUMENT_FORM, "{name}");
    }
    // A cell whose name would lead out is no notebook's.
    let out = String::from_utf8(notebook("one", &[("secret.png", &secret)])).unwrap();
    for name in ["../secret.png", "..\\\\secret.png", "a/secret.png", "C:secret.png"] {
        let out = out.replace("\"name\":\"secret.png\"", &format!("\"name\":\"{name}\""));
        docs.with(|s| s.edit("home/ring.6nb", out.as_bytes())).unwrap();
        assert_eq!(refusal(look(&docs, name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(look(&docs, "secret.png")), code::ARGUMENT_FORM, "{name}");
    }
    docs.with(|s| s.edit("home/ring.6nb", out.as_bytes())).unwrap();
    // One with the name of a program is not read, though its bytes are the cell's.
    desk.put("home/ring.files/run.exe", &secret);
    docs.with(|s| s.edit("home/ring.6nb", &notebook("one", &[("run.exe", &secret)]))).unwrap();
    assert_eq!(look(&docs, "run.exe"), Ok((PictureState::Unread, 0)));
    let saved = docs.save_as("home/ring.6nb", "home/copy.6nb").unwrap();
    assert_eq!(told(&saved), r#"[{"name":"run.exe","state":"unread"}]"#);
    assert!(!desk.root.join("home/copy.files").exists());
    docs.close("home/ring.6nb", false).unwrap();

    // Links: the file itself, and the whole folder.
    #[cfg(unix)]
    {
        docs.open("home/ring.6nb").unwrap();
        std::os::unix::fs::symlink(
            desk.root.join("elsewhere/secret.png"),
            desk.root.join("home/ring.files/secret.png"),
        )
        .unwrap();
        assert_eq!(look(&docs, "secret.png"), Ok((PictureState::Unread, 0)));
        docs.close("home/ring.6nb", false).unwrap();
    }
    fs::remove_dir_all(desk.root.join("home/ring.files")).unwrap();
    common::link_folder(&desk.root.join("home/ring.files"), &desk.root.join("elsewhere"));
    docs.open("home/ring.6nb").unwrap();
    assert_eq!(look(&docs, "secret.png"), Ok((PictureState::Unread, 0)));
    // Nothing is written through it either, and the text is saved where no new picture goes.
    let cell = docs.add_picture("home/ring.6nb", "new.png", &picture(1));
    assert_eq!(refusal(cell), code::ARGUMENT_FORM);
    docs.with(|s| s.edit("home/ring.6nb", &notebook("two", &[("secret.png", &secret)]))).unwrap();
    assert_eq!(told(&docs.save("home/ring.6nb").unwrap()), r#"[{"name":"secret.png","state":"unread"}]"#);
    assert_eq!(names(&desk.root.join("elsewhere")), ["secret.png"]);
    let link = desk.root.join("home/ring.files");
    fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).unwrap();
}

/// A picture that is gone or changed holds no text back; the answer names it, and the cell stays.
#[test]
fn a_picture_that_is_gone_or_changed_holds_no_text_back() {
    let desk = Desk::new();
    let (a, b, c) = (picture(1), picture(2), picture(3));
    let named = [("a.png", &a[..]), ("b.png", &b[..]), ("c.png", &c[..])];
    desk.put("home/ring.6nb", &notebook("one", &named));
    desk.put("home/ring.files/a.png", &a);
    desk.put("home/ring.files/c.png", b"another program's");
    let mut docs = desk.start();
    docs.open("home/ring.6nb").unwrap();
    let state = |docs: &SharedDocuments, name: &str| docs.picture("home/ring.6nb", name).unwrap();
    assert_eq!(state(&docs, "b.png"), (PictureState::Missing, Vec::new()));
    assert_eq!(state(&docs, "c.png"), (PictureState::Changed, b"another program's".to_vec()));
    let two = notebook("two", &named);
    docs.with(|s| s.edit("home/ring.6nb", &two)).unwrap();
    assert_eq!(told(&docs.save("home/ring.6nb").unwrap()), r#"[{"name":"b.png","state":"missing"}]"#);
    assert_eq!(desk.get("home/ring.6nb"), two);
    assert_eq!(desk.get("home/ring.files/c.png"), b"another program's", "it is left as it is");
    // A Save As takes along what is there.
    let saved = docs.save_as("home/ring.6nb", "home/copy.6nb").unwrap();
    assert_eq!(told(&saved), r#"[{"name":"b.png","state":"missing"},{"name":"c.png","state":"changed"}]"#);
    assert_eq!(names(&desk.root.join("home/copy.files")), ["a.png", "c.png"]);
    assert_eq!(desk.get("home/copy.files/c.png"), b"another program's");
    assert_eq!(desk.get("home/copy.6nb"), two);
    // The session has a copy of a picture since it was put in: it is shown in the place of another file with its name, and a
    // save brings back the one that is gone.
    let id = "home/ring.6nb";
    assert_eq!(docs.add_picture(id, "c.png", &c).unwrap().get("name"), Some(&text("c-2.png")));
    shows(&docs, id, "c.png", &c);
    assert_eq!(desk.get("home/copy.files/c.png"), b"another program's", "it is left as it is");
    docs.add_picture(id, "b.png", &b).unwrap();
    docs.with(|s| s.edit(id, &notebook("three", &named))).unwrap();
    assert_eq!(told(&docs.save(id).unwrap()), "[]");
    assert_eq!(desk.get("home/copy.files/b.png"), b);
    // A text that is no notebook is saved as it is.
    docs.with(|s| s.edit(id, b"{\"format\"")).unwrap();
    let saved = docs.save(id).unwrap();
    assert_eq!(saved.get("problem").and_then(|p| p.get("line")), Some(&Value::Int(1)), "{saved:?}");
    assert_eq!((desk.get("home/copy.6nb"), dirty(&docs, id)), (b"{\"format\"".to_vec(), false));
}

// ----- a picture's cell -----

/// The number of the opening that `id` has now.
fn number(docs: &SharedDocuments, id: &str) -> u64 {
    field(docs, id, "number").as_i64().unwrap() as u64
}

fn asked<'a>(name: &'a str, after: Option<&'a str>, bytes: &'a [u8]) -> NewPicture<'a> {
    NewPicture { name, caption: "after step 12", after, bytes }
}

/// The ids and names of the pictures in the text of `id`, in their order, with the ids of the other cells.
fn cells(docs: &SharedDocuments, id: &str) -> Vec<(String, Option<String>)> {
    let book = notebook::read(&contents(docs, id)).unwrap();
    let name = |cell: &Cell| match &cell.body {
        Body::Picture { name, .. } => Some(name.clone()),
        _ => None,
    };
    book.cells().iter().map(|cell| (cell.id.clone(), name(cell))).collect()
}

/// The picture is kept and its cell made beside the window's thread. The text gets the cell in one step, where the solver put
/// it, with what the answer says.
#[test]
fn a_picture_and_its_cell_are_one_act() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let (a, b) = (picture(1), picture(2));
    let made = create(&mut docs, &notebook("one", &[]));
    let mut worker = docs.worker(Arc::default());
    let at = (&*made, number(&docs, &made));
    let before = contents(&docs, &made);
    let cell = worker.picture_cell(at, &asked("ring.png", Some("t"), &a)).unwrap();
    assert_eq!(contents(&docs, &made), before, "nothing is in the text yet");
    let told = docs.with(|s| s.put_picture_cell(&cell)).unwrap().expect("the text is as it was");
    assert_eq!(told.get("sha256"), Some(&text(&sha256_hex(&contents(&docs, &made)))));
    assert_eq!((told.get("edit"), told.get("dirty")), (Some(&field(&docs, &made, "edit")), Some(&Value::Bool(true))));
    let id = cell.cell.get("id").and_then(Value::as_str).unwrap().to_owned();
    assert_eq!((cell.at, cells(&docs, &made)), (1, vec![("t".into(), None), (id, Some("ring.png".into()))]));
    let as_written = contents(&docs, &made);
    let line = String::from_utf8(as_written).unwrap().lines().nth(2).unwrap().trim_end_matches(',').to_owned();
    assert_eq!(json::parse(line.as_bytes()).unwrap(), cell.cell, "the cell as the file has it");
    assert_eq!(cell.cell.get("caption"), Some(&text("after step 12")));
    shows(&docs, &made, "ring.png", &a);

    // Without a cell to follow it comes first, and after one that is gone by then it comes last.
    for (after, place) in [(None, 0), (Some("gone"), 3)] {
        let cell = worker.picture_cell(at, &asked("b.png", after, &b)).unwrap();
        docs.with(|s| s.put_picture_cell(&cell)).unwrap().unwrap();
        assert_eq!((cell.at, cells(&docs, &made).len()), (place, place.max(2) + 1), "{after:?}");
    }
    docs.save_as(&made, "home/x.6nb").unwrap();
    assert_eq!(contents(&docs, &made), whole(&desk.root.join("home/x.6nb")));
}

/// 2: whatever happens to the notebook while its picture is kept, the picture comes into the text that is there then, under a
/// name that is free there, or the act is refused with the text as it was.
#[test]
fn a_picture_is_not_lost_while_its_notebook_changes() {
    let (a, b) = (picture(1), picture(2));
    let desk = Desk::new();
    desk.put("home/ring.6nb", &notebook("one", &[]));
    // Another notebook with a picture of the same name stands where the solver saves.
    desk.put("home/other.files/new.png", &b);
    let mut docs = desk.start();
    let made = id(&docs.open("home/ring.6nb").unwrap());
    let mut worker = docs.worker(Arc::default());
    let at = (&*made, number(&docs, &made));
    let mut ask = |bytes: &[u8]| worker.picture_cell(at, &asked("new.png", Some("t"), bytes));

    // The solver typed on: the cell is made for the new text, which stays.
    let cell = ask(&a).unwrap();
    docs.with(|s| s.edit(&made, &notebook("two", &[]))).unwrap();
    assert_eq!(docs.with(|s| s.put_picture_cell(&cell)).unwrap(), None);
    assert_eq!(contents(&docs, &made), notebook("two", &[]));
    // Also when it has the same bytes again: another edit is another text.
    let cell = ask(&a).unwrap();
    docs.with(|s| s.edit(&made, &notebook("two", &[]))).unwrap();
    assert_eq!(docs.with(|s| s.put_picture_cell(&cell)).unwrap(), None);

    // Two pictures with one name, both asked for before the first has its cell.
    let (first, second) = (ask(&a).unwrap(), ask(&b).unwrap());
    docs.with(|s| s.put_picture_cell(&first)).unwrap().unwrap();
    assert_eq!(docs.with(|s| s.put_picture_cell(&second)).unwrap(), None, "one name for two pictures");
    let second = ask(&b).unwrap();
    docs.with(|s| s.put_picture_cell(&second)).unwrap().unwrap();
    assert_eq!(second.cell.get("name"), Some(&text("new-2.png")));

    // A save in between has the text without the cell, which comes after it and is saved with the next one.
    let third = ask(&picture(3)).unwrap();
    docs.save(&made).unwrap();
    docs.with(|s| s.put_picture_cell(&third)).unwrap().unwrap();
    assert!(dirty(&docs, &made));
    docs.save(&made).unwrap();
    let text_now = whole(&desk.root.join("home/ring.6nb"));
    assert_eq!((text_now, cells(&docs, &made).len()), (contents(&docs, &made), 4));

    // A Save As to a place where the name is another file's: the cell is made anew for the new place.
    let mut other = notebook::read(&notebook("three", &[])).unwrap();
    other = notebook::read(&notebook::write(&other)).unwrap();
    docs.with(|s| s.edit(&made, &notebook::write(&other))).unwrap();
    let cell = ask(&a).unwrap();
    docs.save_as(&made, "home/other.6nb").unwrap();
    assert_eq!(docs.with(|s| s.put_picture_cell(&cell)).unwrap(), None);
    let cell = ask(&a).unwrap();
    assert_eq!(cell.cell.get("name"), Some(&text("new-2.png")));
    docs.with(|s| s.put_picture_cell(&cell)).unwrap().unwrap();
    docs.save(&made).unwrap();
    whole(&desk.root.join("home/other.6nb"));
    assert_eq!(desk.get("home/other.files/new.png"), b, "the solver's file");

    // The notebook's file has another text by now: before the picture is kept, and before the text gets its cell.
    let cell = ask(&a).unwrap();
    desk.put("home/other.6nb", &notebook("another program", &[]));
    let (had, kept) = (contents(&docs, &made), desk.kept());
    let refused = ask(&picture(9)).unwrap_err();
    assert_eq!(refused.code, code::CONFIRMATION_REQUIRED);
    assert!(refused.detail.contains("`home/other.6nb` changed on disk"), "{}", refused.detail);
    assert_eq!(refusal(docs.with(|s| s.put_picture_cell(&cell))), code::CONFIRMATION_REQUIRED);
    assert_eq!((contents(&docs, &made), desk.kept()), (had, kept), "a refusal changes nothing");

    // Closed, and closed and opened again: it is not the notebook that was asked for.
    let at_ring = id(&docs.open("home/ring.6nb").unwrap());
    let opening = number(&docs, &at_ring);
    let cell = worker.picture_cell((&at_ring, opening), &asked("c.png", None, &a)).unwrap();
    docs.close(&at_ring, false).unwrap();
    assert_eq!(refusal(docs.with(|s| s.put_picture_cell(&cell))), code::ARGUMENT_FORM);
    assert_eq!(id(&docs.open("home/ring.6nb").unwrap()), at_ring);
    let had = contents(&docs, &at_ring);
    assert_eq!(refusal(docs.with(|s| s.put_picture_cell(&cell))), code::ARGUMENT_FORM);
    assert_eq!(refusal(worker.picture_cell((&at_ring, opening), &asked("c.png", None, &a))), code::ARGUMENT_FORM);
    assert_eq!(contents(&docs, &at_ring), had);
}

/// A cell that the notebook has no room for is refused before its picture is kept, so nothing is left that no text names.
#[test]
fn a_picture_without_room_for_its_cell_is_not_kept() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let long = "x".repeat(notebook::MAX_CELL_BYTES + 1);
    let many: Vec<_> = (0..notebook::MAX_PICTURES as u8).map(|n| (format!("p{n}.png"), picture(n))).collect();
    let full = notebook("full", &many.iter().map(|(name, bytes)| (&**name, &**bytes)).collect::<Vec<_>>());
    for (text, caption) in [(notebook("one", &[]), &*long), (full, "one more")] {
        let made = create(&mut docs, &text);
        let new = NewPicture { name: "new.png", caption, after: None, bytes: &picture(200) };
        let refused = docs.worker(Arc::default()).picture_cell((&made, number(&docs, &made)), &new).unwrap_err();
        assert_eq!(refused.code, code::ARGUMENT_FORM, "{}", refused.detail);
        assert_eq!((contents(&docs, &made), desk.kept()), (text, Vec::new()));
    }
}

/// A save that goes on for longer than an operation waits is no reason to refuse the picture: its thread has no one waiting
/// for it, so it looks again until the save is done, and the cell comes into the text that is there then.
#[test]
fn a_picture_waits_for_a_long_save() {
    let (a, b) = (picture(1), picture(2));
    let desk = Desk::new();
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[]));
    docs.save_as(&made, "home/ring.6nb").unwrap();
    docs.add_picture(&made, "a.png", &a).unwrap();
    docs.with(|s| s.edit(&made, &notebook("two", &[("a.png", &a)]))).unwrap();

    let (begun, begins) = std::sync::mpsc::channel();
    let (goes, go) = std::sync::mpsc::channel::<()>();
    let save = std::thread::spawn({
        let (mut docs, made) = (docs.clone(), made.clone());
        move || {
            on_points(Some(Box::new(move |point| {
                if point == Point::Pictured {
                    begun.send(()).unwrap();
                    go.recv().unwrap();
                }
                true
            })));
            docs.save(&made)
        }
    });
    begins.recv().unwrap();
    // Three times the time is over. Then the save goes on.
    let waits = std::cell::Cell::new(0);
    on_points(Some(Box::new(move |point| {
        if point == Point::Waits {
            waits.set(waits.get() + 1);
            if waits.get() == 4 {
                goes.send(()).unwrap();
            }
            std::thread::yield_now();
        }
        waits.get() > 3
    })));
    let cell = docs.worker(Arc::default()).picture_cell((&made, number(&docs, &made)), &asked("b.png", None, &b));
    on_points(None);
    save.join().unwrap().unwrap();
    docs.with(|s| s.put_picture_cell(&cell.unwrap())).unwrap().expect("the text that the save wrote");
    assert_eq!(cells(&docs, &made).len(), 3);
    docs.save(&made).unwrap();
    assert_eq!(whole(&desk.root.join("home/ring.6nb")), contents(&docs, &made));
}

/// 4: a picture is given for the opening and the digest that the window shows, and for no other.
#[test]
fn a_picture_is_read_for_the_cell_that_is_shown() {
    let (a, b) = (picture(1), picture(2));
    let desk = Desk::new();
    desk.put("home/ring.6nb", &notebook("one", &[("p.png", &a)]));
    desk.put("home/ring.files/p.png", &a);
    let mut docs = desk.start();
    let made = id(&docs.open("home/ring.6nb").unwrap());
    let mut worker = docs.worker(Arc::default());
    let opening = number(&docs, &made);
    let mut read = |number: u64, name: &str, of: &[u8]| worker.picture((&made, number), name, &sha256_hex(of));
    assert_eq!(read(opening, "p.png", &a).unwrap(), (PictureState::Whole, a.clone()));
    assert_eq!(refusal(read(opening, "p.png", &b)), code::ARGUMENT_FORM);
    assert_eq!(refusal(read(opening, "q.png", &a)), code::ARGUMENT_FORM);
    assert_eq!(refusal(read(opening + 1, "p.png", &a)), code::ARGUMENT_FORM);
    docs.close(&made, false).unwrap();
    docs.open("home/ring.6nb").unwrap();
    assert_eq!(refusal(read(opening, "p.png", &a)), code::ARGUMENT_FORM, "another opening has the id now");
    // The session ends while a thread is at it.
    drop(docs);
    assert_eq!(refusal(read(opening, "p.png", &a)), code::BY_USER);
}

/// A file of the solver that has the name of a new picture refuses the save, before anything is written.
#[test]
fn a_save_writes_over_no_file_of_the_solvers() {
    let desk = Desk::new();
    let (a, b) = (picture(1), picture(2));
    desk.put("home/ring.6nb", &notebook("one", &[]));
    let mut docs = desk.start();
    let id = "home/ring.6nb";
    docs.open(id).unwrap();
    for (name, bytes) in [("a.png", &a), ("b.png", &b)] {
        assert_eq!(docs.add_picture(id, name, bytes).unwrap().get("name"), Some(&text(name)));
    }
    let two = notebook("two", &[("a.png", &a), ("b.png", &b)]);
    docs.with(|s| s.edit(id, &two)).unwrap();
    desk.put("home/ring.files/b.png", b"the solver's");
    let before = files(&desk.root.join("home"));
    let refused = docs.save(id).unwrap_err();
    assert_eq!(refused.code, code::ARGUMENT_FORM);
    assert!(refused.detail.contains("home/ring.files/b.png"), "{}", refused.detail);
    assert_eq!(files(&desk.root.join("home")), before);
    assert_eq!((contents(&docs, id), dirty(&docs, id)), (two.clone(), true));
    assert_eq!(refusal(docs.close(id, false)), code::CONFIRMATION_REQUIRED);
    // The same picture put in again has another name, and that one is saved.
    assert_eq!(docs.add_picture(id, "b.png", &b).unwrap().get("name"), Some(&text("b-2.png")));
    docs.with(|s| s.edit(id, &notebook("two", &[("a.png", &a), ("b-2.png", &b)]))).unwrap();
    docs.save(id).unwrap();
    whole(&desk.root.join(id));
    assert_eq!(desk.get("home/ring.files/b.png"), b"the solver's");

    // A Save As onto another notebook that has another picture of that name leaves both as they are.
    desk.put("home/old.6nb", &notebook("old", &[("a.png", &b)]));
    desk.put("home/old.files/a.png", &b);
    let before = files(&desk.root.join("home"));
    assert_eq!(refusal(docs.save_as(id, "home/old.6nb")), code::ARGUMENT_FORM);
    assert_eq!(files(&desk.root.join("home")), before);
    assert_eq!((field(&docs, id, "file"), dirty(&docs, id)), (text(id), false), "it has its own file still");
    // Nor does it take a file there for its picture because the text there says so.
    desk.put("home/old.6nb", &notebook("old", &[("a.png", &a)]));
    assert_eq!(refusal(docs.save_as(id, "home/old.6nb")), code::ARGUMENT_FORM);
    assert_eq!(desk.get("home/old.files/a.png"), b);
    desk.put("home/old.6nb", &notebook("old", &[("a.png", &b)]));

    // A file that comes to be there while the save is at work: what the save put there goes again.
    let c = picture(3);
    docs.add_picture(id, "c.png", &a).unwrap();
    docs.add_picture(id, "d.png", &c).unwrap();
    let three = notebook("three", &[("c.png", &a), ("d.png", &c)]);
    docs.with(|s| s.edit(id, &three)).unwrap();
    let late = desk.root.join("home/ring.files/d.png");
    let there = late.clone();
    on_points(Some(Box::new(move |point| {
        if point == Point::Pictured {
            fs::write(&there, b"late").unwrap();
        }
        true
    })));
    let refused = docs.save(id);
    on_points(None);
    assert_eq!(refusal(refused), code::ARGUMENT_FORM);
    assert_eq!(fs::read(&late).unwrap(), b"late");
    fs::remove_file(&late).unwrap();
    assert_eq!(files(&desk.root.join("home")), before);
    docs.save(id).unwrap();
    assert_eq!(whole(&desk.root.join(id)), three);
}

/// Another program writes the notebook's file while a save copies the pictures. Never: its text written over without a word,
/// its pictures taken from it, or a file that the solver was not asked about replaced by a Save As.
#[test]
fn a_change_while_the_pictures_are_copied_is_not_written_over() {
    let b = picture(2);
    // The other text is no notebook, or it names a picture that this save has just put there.
    for theirs in [b"another program's".to_vec(), notebook("theirs", &[("b.png", &b)])] {
        let names_ours = theirs.starts_with(b"{");
        for (what, clash) in
            [("save", "changed on disk since"), ("save_as_new", "nobody said"), ("first", "nobody said")]
        {
            let desk = laid_out();
            let mut docs = desk.start();
            let (new, id) = at_work(&mut docs, what);
            let before = files(&desk.root.join("home"));
            let (at, other) = (desk.root.join(target(what)), theirs.clone());
            let copied = AtomicUsize::new(0);
            on_points(Some(Box::new(move |point| {
                if point == Point::Pictured && copied.fetch_add(1, Ordering::Relaxed) == 1 {
                    fs::write(&at, &other).unwrap();
                }
                true
            })));
            let refused = docs.clone().asking(|| save(&mut docs, what, &id));
            on_points(None);
            let refused = refused.expect_err("a refusal");
            assert_eq!(refused.code, code::CONFIRMATION_REQUIRED, "{what}");
            assert!(refused.detail.contains(clash), "{what}: {}", refused.detail);
            assert_eq!(desk.get(target(what)), theirs, "{what}");
            // What this save put beside it goes again, but not what the other text names.
            let mut after = files(&desk.root.join("home"));
            let folder = target(what).strip_prefix("home/").unwrap().replace(".6nb", ".files");
            let stays = after.remove(&format!("{folder}/b.png"));
            assert_eq!(stays, names_ours.then(|| b.clone()), "{what}");
            after.remove(target(what).strip_prefix("home/").unwrap());
            let mut expected = before.clone();
            expected.remove(target(what).strip_prefix("home/").unwrap());
            assert_eq!(after, expected, "{what}");
            assert_eq!((contents(&docs, &id), dirty(&docs, &id)), (new, true), "{what}");
        }
    }
}

/// A drive without hard links, such as a stick with exFAT or FAT, takes every save. Never: a file that came to be there
/// meanwhile written over, whether it took the name before the save did or after it.
#[test]
fn a_drive_without_hard_links_takes_a_notebook() {
    without_links(true);
    for what in SAVES {
        let desk = laid_out();
        let mut docs = desk.start();
        let before = files(&desk.root.join("home")).len();
        let (new, id) = at_work(&mut docs, what);
        save(&mut docs, what, &id).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(whole(&desk.root.join(target(what))), new, "{what}");
        // Two pictures more, a third one with a Save As, and a file for the text where none was: nothing else.
        let more = match what {
            "save" => 2,
            "save_as_new" => 4,
            _ => 3,
        };
        assert_eq!(files(&desk.root.join("home")).len(), before + more, "{what}");
    }

    // Another program's file takes the name before the save has it, or takes it from the save while that writes.
    // One that is there before the save is looked at stays as well.
    for (what, tag) in [("there", ""), ("before", "temp_sync"), ("while", "name")] {
        let desk = laid_out();
        let mut docs = desk.start();
        let (new, id) = at_work(&mut docs, "save");
        let before = files(&desk.root.join("home"));
        let folder = desk.root.join("home/ring.files");
        let (late, other) = (folder.join("c.png"), desk.root.join("other"));
        if tag.is_empty() {
            fs::write(&late, b"late").unwrap();
        }
        on_durable_step(Some(Box::new(move |step, at| {
            let its = match step {
                // The program's paths on Windows begin with `\\?\`.
                "temp_sync" => {
                    at.parent().is_some_and(|at| at.ends_with("home/ring.files")) && folder.join("b.png").exists()
                }
                _ => at.ends_with("home/ring.files/c.png"),
            };
            if step == tag && its {
                fs::write(&other, b"late").unwrap();
                fs::rename(&other, folder.join("c.png")).unwrap();
            }
        })));
        let refused = docs.save(&id);
        on_durable_step(None);
        assert_eq!(refusal(refused), code::ARGUMENT_FORM, "{what}");
        assert_eq!(fs::read(&late).unwrap(), b"late", "{what}");
        fs::remove_file(&late).unwrap();
        assert_eq!(files(&desk.root.join("home")), before, "{what}");
        assert_eq!((contents(&docs, &id), dirty(&docs, &id)), (new.clone(), true));
        docs.save(&id).unwrap();
        assert_eq!(whole(&desk.root.join("home/ring.6nb")), new, "{what}");
    }
    without_links(false);
}

/// What a stop left on such a drive is a beginning of the picture. The next save ends it, and takes back nothing that it did
/// not begin; any other file with the name stays, and refuses the save.
#[test]
fn a_beginning_of_a_picture_is_ended_by_the_next_save() {
    let (red, blue) = (picture(1), picture(2));
    for (had, ended) in [(&red[..0], true), (&red[..20], true), (b"\x89PNG and more".as_slice(), false)] {
        let desk = Desk::new();
        let mut docs = desk.start();
        let id = create(&mut docs, &notebook("", &[]));
        docs.add_picture(&id, "red.png", &red).unwrap();
        docs.add_picture(&id, "blue.png", &blue).unwrap();
        docs.with(|s| s.edit(&id, &notebook("", &[("red.png", &red), ("blue.png", &blue)]))).unwrap();
        desk.put("home/ring.files/red.png", had);
        // A save that fails after the picture is whole.
        desk.put("home/ring.files/blue.png", b"the solver's");
        assert_eq!(refusal(docs.save_as(&id, "home/ring.6nb")), code::ARGUMENT_FORM);
        assert_eq!(desk.get("home/ring.files/red.png"), had, "a refusal comes before anything is written");
        fs::remove_file(desk.root.join("home/ring.files/blue.png")).unwrap();
        let folder = desk.root.join("home/ring.files");
        on_points(Some(Box::new(move |point| {
            if point == Point::Pictured {
                let _ = fs::create_dir(folder.join("blue.png"));
            }
            true
        })));
        assert!(docs.save_as(&id, "home/ring.6nb").is_err());
        on_points(None);
        let whole_now = if ended { &red[..] } else { had };
        assert_eq!(desk.get("home/ring.files/red.png"), whole_now, "what was there is not taken back");
        let _ = fs::remove_dir(desk.root.join("home/ring.files/blue.png"));
        let saved = docs.save_as(&id, "home/ring.6nb");
        assert_eq!(saved.is_ok(), ended, "{saved:?}");
        assert_eq!(desk.get("home/ring.files/red.png"), whole_now);
    }
}

/// The session's copies stay while any text of the session names them, the texts of the last selection but one included, and
/// go at an opening after that. With a file in `saves` that does not say what it names, none goes.
#[test]
fn a_kept_picture_goes_only_when_no_text_names_it() {
    let desk = Desk::new();
    let (a, b) = (picture(1), picture(2));
    let mut docs = desk.start();
    let first = create(&mut docs, &notebook("one", &[("a.png", &a)]));
    docs.add_picture(&first, "a.png", &a).unwrap();
    let second = create(&mut docs, &notebook("two", &[("b.png", &b)]));
    docs.add_picture(&second, "b.png", &b).unwrap();
    docs.exit().unwrap();
    drop(docs);
    let both = || {
        let mut both = [sha256_hex(&a), sha256_hex(&b)];
        both.sort();
        both.to_vec()
    };
    let mut docs = desk.start();
    assert_eq!(desk.kept(), both());
    docs.save_as(&first, "home/a.6nb").unwrap();
    docs.close(&first, false).unwrap();
    assert_eq!(desk.kept(), both(), "a save takes no copy away");
    docs.exit().unwrap();
    drop(docs);
    // The selection before the last one has the text still.
    let docs = desk.start();
    assert_eq!(desk.kept(), both());
    drop(docs);
    let mut docs = desk.start();
    docs.with(|s| s.edit(&second, &notebook("three", &[("b.png", &b)]))).unwrap();
    docs.exit().unwrap();
    drop(docs);
    // A log that does not read may name it.
    let odd = desk.root.join("solve/saves/session.unread-1.c600log");
    fs::write(&odd, b"what is this").unwrap();
    let docs = desk.start();
    assert_eq!(desk.kept(), both());
    drop(docs);
    fs::remove_file(&odd).unwrap();
    let docs = desk.start();
    assert_eq!(desk.kept(), [sha256_hex(&b)]);
    shows(&docs, &second, "b.png", &b);
    assert_eq!(whole(&desk.root.join("home/a.6nb")), notebook("one", &[("a.png", &a)]));
}

/// What came in before the opening is through is not taken: a picture that was just put in and that no text names yet, and one
/// that only the text of an open notebook names.
#[test]
fn a_sweep_takes_nothing_that_came_in_before_it() {
    let desk = Desk::new();
    let (a, b, c) = (picture(1), picture(2), picture(3));
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[]));
    for bytes in [&a, &c] {
        docs.add_picture(&made, "a.png", bytes).unwrap();
    }
    docs.exit().unwrap();
    drop(docs);
    assert_eq!(desk.kept().len(), 2);
    desk.put("home/ring.6nb", &notebook("two", &[("c.png", &c)]));
    let (docs, folders) = unread(&desk.root.join("solve"), desk.layer.store());
    folders.grant(&desk.root.join("home")).unwrap();
    let mut docs = docs;
    docs.open("home/ring.6nb").unwrap();
    docs.add_picture("home/ring.6nb", "b.png", &b).unwrap();
    docs.restore().unwrap();
    let mut left = [sha256_hex(&b), sha256_hex(&c)];
    left.sort();
    assert_eq!(desk.kept(), left);
    shows(&docs, "home/ring.6nb", "c.png", &c);
}

/// Texts with a notebook are of a later form, and those without one stay as they were: so a build that knows no notebook
/// says that they are of a later version, and does not take them for damaged. A build refuses a form later than its own
/// one, and a recovery there sets nothing aside: the texts are all back in the build that knows them.
#[test]
fn an_older_build_is_told_that_the_texts_are_of_a_later_form() {
    let desk = Desk::new();
    let saves = desk.root.join("solve/saves");
    let selected = || {
        let (selection, all) = (fs::read_to_string(saves.join("recovery.json")).unwrap(), files(&saves));
        let current =
            |(_, bytes): &(String, Vec<u8>)| selection.contains(&format!("\"sha256\":\"{}\"", sha256_hex(bytes)));
        let mut texts = all.into_iter().filter(|(name, _)| name.starts_with("texts-")).filter(current);
        let previous =
            json::parse(selection.as_bytes()).unwrap().get("file").and_then(Value::as_str).unwrap().to_owned();
        (texts.find(|(name, _)| *name == previous).unwrap(), selection)
    };
    let form = |bytes: &[u8]| {
        let at = bytes.windows(10).position(|w| w == b"\"version\":").unwrap() + 10;
        (at, bytes[at])
    };
    let mut docs = desk.start();
    let script = id(&docs.create(DocumentKind::Script).unwrap());
    docs.with(|s| s.edit(&script, b"// typed")).unwrap();
    docs.exit().unwrap();
    drop(docs);
    assert_eq!(form(&selected().0 .1).1, b'1');

    let (a, mut docs) = (picture(1), desk.start());
    let book = notebook("typed too", &[("a.png", &a)]);
    let made = create(&mut docs, &book);
    docs.add_picture(&made, "a.png", &a).unwrap();
    docs.exit().unwrap();
    drop(docs);
    let ((name, bytes), selection) = selected();
    let (at, now) = form(&bytes);
    assert_eq!(now, b'2');

    // What is for this build a form of a later one is for an older one the form with a notebook.
    let mut later = bytes.clone();
    later[at] = b'3';
    fs::write(saves.join(&name), &later).unwrap();
    fs::write(saves.join("recovery.json"), selection.replace(&sha256_hex(&bytes), &sha256_hex(&later))).unwrap();
    let there = files(&saves);
    let (mut docs, _) = unread(&desk.root.join("solve"), desk.layer.store());
    let refused = [docs.restore().unwrap_err(), docs.recover().unwrap_err(), docs.exit().unwrap_err()];
    assert_eq!(refused.map(|e| e.code), ["PS2:input.persistence_version"; 3]);
    drop(docs);
    assert_eq!(files(&saves), there);

    fs::write(saves.join(&name), &bytes).unwrap();
    fs::write(saves.join("recovery.json"), &selection).unwrap();
    let docs = desk.start();
    assert_eq!((contents(&docs, &script), contents(&docs, &made)), (b"// typed".to_vec(), book));
    shows(&docs, &made, "a.png", &a);
}

/// A notebook whose text does not read now may name any picture: none goes until it reads again.
#[test]
fn a_text_that_does_not_read_keeps_every_picture() {
    let desk = Desk::new();
    let a = picture(1);
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[("a.png", &a)]));
    docs.add_picture(&made, "a.png", &a).unwrap();
    docs.exit().unwrap();
    drop(docs);
    let sit = |text: &[u8]| {
        let mut docs = desk.start();
        let kept = desk.kept().len();
        docs.with(|s| s.edit(&made, text)).unwrap();
        docs.exit().unwrap();
        kept
    };
    // The selection before the last one is out of the way after the second of these.
    let broken = [b"{\"format".as_slice(), b"{\"format\"", b"{\"format\":", b"{"];
    assert_eq!(broken.map(sit), [1; 4]);
    let whole = ["two", "three", "four", "five"].map(|says| notebook(says, &[]));
    assert_eq!(whole.map(|text| sit(&text)), [1, 1, 0, 0]);
}

/// A session's copy that was damaged is written anew when its picture is put in again.
#[test]
fn a_damaged_copy_is_written_anew() {
    let desk = Desk::new();
    let a = picture(1);
    let mut docs = desk.start();
    let made = create(&mut docs, &notebook("one", &[("a.png", &a)]));
    docs.add_picture(&made, "a.png", &a).unwrap();
    let copy = format!("solve/saves/pictures/{}", sha256_hex(&a));
    for damaged in [&a[..a.len() - 1], b""] {
        desk.put(&copy, damaged);
        assert_eq!(docs.picture(&made, "a.png").unwrap().0, PictureState::Missing, "what is there is not its picture");
        docs.add_picture(&made, "a.png", &a).unwrap();
        assert_eq!(desk.get(&copy), a);
        shows(&docs, &made, "a.png", &a);
    }
}

/// A file beside the notebook that is larger than a picture may be is not read, though its cell names its bytes.
#[test]
fn a_file_that_is_too_large_is_no_picture() {
    let desk = Desk::new();
    let large = vec![7; notebook::MAX_PICTURE_BYTES as usize + 1];
    let bytes = notebook::MAX_PICTURE_BYTES;
    let mut book = Notebook::new("Rings").unwrap();
    let body = Body::Picture { name: "a.png".into(), sha256: sha256_hex(&large), bytes, caption: String::new() };
    let cell = Cell { id: "p".into(), body, extra: Vec::new() };
    notebook::apply(&mut book, Edit::Insert { at: 0, cell }).unwrap();
    desk.put("home/ring.6nb", &notebook::write(&book));
    desk.put("home/ring.files/a.png", &large);
    let mut docs = desk.start();
    docs.open("home/ring.6nb").unwrap();
    assert_eq!(docs.picture("home/ring.6nb", "a.png").unwrap(), (PictureState::Unread, Vec::new()));
}

// ----- stops and full disks -----

/// What the stopped saves of [`a_stop_at_any_step_leaves_a_whole_notebook`] write: a notebook that has a file and a picture
/// gets two new ones, goes to another file, new or there already, or gets its first file.
const SAVES: [&str; 4] = ["save", "save_as_new", "save_as_over", "first"];

/// The notebook that the save `what` has: the text that it writes, and its id.
fn at_work(docs: &mut SharedDocuments, what: &str) -> (Vec<u8>, String) {
    let (a, b, c) = (picture(1), picture(2), picture(3));
    let id = match what {
        "first" => create(docs, &notebook("", &[])),
        _ => id(&docs.open("home/ring.6nb").unwrap()),
    };
    for (name, bytes) in [("b.png", &b), ("c.png", &c)] {
        assert_eq!(docs.add_picture(&id, name, bytes).unwrap().get("name"), Some(&text(name)));
    }
    let mut pictures = vec![("b.png", &b[..]), ("c.png", &c[..])];
    if what != "first" {
        pictures.push(("a.png", &a));
    }
    let new = notebook("new", &pictures);
    docs.with(|s| s.edit(&id, &new)).unwrap();
    (new, id)
}

fn save(docs: &mut SharedDocuments, what: &str, id: &str) -> Result<Value, Error> {
    match what {
        "save" => docs.save(id),
        "save_as_over" => docs.save_as(id, "home/old.6nb"),
        _ => docs.save_as(id, "home/new.6nb"),
    }
}

fn target(what: &str) -> &'static str {
    match what {
        "save" => "home/ring.6nb",
        "save_as_over" => "home/old.6nb",
        _ => "home/new.6nb",
    }
}

/// What lies in the solver's folder before each of these saves.
fn laid_out() -> Desk {
    let desk = Desk::new();
    let (a, e) = (picture(1), picture(5));
    desk.put("home/ring.6nb", &notebook("ring", &[("a.png", &a)]));
    desk.put("home/ring.files/a.png", &a);
    desk.put("home/old.6nb", &notebook("old", &[("e.png", &e)]));
    desk.put("home/old.files/e.png", &e);
    desk
}

/// From here on this thread works on a drive that makes no hard link, as one with exFAT or FAT.
fn without_links(refused: bool) {
    let refuse = |_: &Path| Err(std::io::ErrorKind::PermissionDenied.into());
    on_hard_link(refused.then(|| Box::new(refuse) as Box<dyn Fn(&Path) -> std::io::Result<()>>));
}

/// The program that is stopped: the tests below start it.
#[test]
fn a_save_in_a_child() {
    let Some(root) = std::env::var_os("C600_NOTEBOOK_CHILD") else { return };
    let (root, what) = (PathBuf::from(root), std::env::var("C600_NOTEBOOK_SAVE").unwrap());
    let stop: usize = std::env::var("C600_NOTEBOOK_STOP").unwrap().parse().unwrap();
    without_links(std::env::var_os("C600_NOTEBOOK_NO_LINKS").is_some());
    let store = JournalStore::open(Box::new(FsDisk::new(&root.join("solve")).unwrap())).unwrap();
    let (mut docs, folders) = opened(&root.join("solve"), &store);
    folders.grant(&root.join("home")).unwrap();
    let (_, id) = at_work(&mut docs, &what);
    // The session keeps the text, as it does at an exit and at a save of the session.
    docs.save(SESSION_DOCUMENT).unwrap();
    let steps = AtomicUsize::new(0);
    on_durable_step(Some(Box::new(move |_, _| {
        if steps.fetch_add(1, Ordering::Relaxed) == stop {
            std::process::exit(77);
        }
    })));
    save(&mut docs, &what, &id).unwrap();
    std::process::exit(78);
}

/// The program stops at each step of a save with two new pictures, of a Save As and of the first save. The file has the old
/// notebook or the new one, each with its pictures, the others in the folder are untouched, and the next start has the text
/// with all of its pictures and saves it.
#[test]
fn a_stop_at_any_step_leaves_a_whole_notebook() {
    stopped_at_any_step(true);
}

/// The same on a drive without hard links, where a stop can leave a beginning of a new picture.
#[test]
fn a_stop_on_a_drive_without_hard_links_leaves_a_whole_notebook() {
    stopped_at_any_step(false);
}

fn stopped_at_any_step(links: bool) {
    let saves: Vec<_> = SAVES
        .into_iter()
        .map(|what| {
            std::thread::spawn(move || {
                without_links(!links);
                let (mut steps, mut old, mut new) = (0, 0, 0);
                loop {
                    let desk = laid_out();
                    let before = files(&desk.root.join("home"));
                    // The child is the one program that has the session open.
                    let root = desk.leave();
                    let status = std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--exact", "a_save_in_a_child"])
                        .env("C600_NOTEBOOK_CHILD", &root)
                        .env("C600_NOTEBOOK_SAVE", what)
                        .env("C600_NOTEBOOK_STOP", steps.to_string())
                        .envs((!links).then_some(("C600_NOTEBOOK_NO_LINKS", "1")))
                        .output()
                        .unwrap()
                        .status
                        .code();
                    assert!(matches!(status, Some(77 | 78)), "{what} {steps}: {status:?}");
                    let store = JournalStore::open(Box::new(FsDisk::new(&root.join("solve")).unwrap())).unwrap();
                    let (mut docs, folders) = opened(&root.join("solve"), &store);
                    let _ = folders.grant(&root.join("home"));
                    let back = docs.with(|s| s.open_documents().first().map(|id| id.to_string())).expect("the text");
                    let text = contents(&docs, &back);
                    for (name, n) in [("b.png", 2), ("c.png", 3)] {
                        shows(&docs, &back, name, &picture(n));
                    }
                    // What was there is there still, with the same bytes, but for the one file that is saved.
                    let after = files(&root.join("home"));
                    let kept = before.iter().filter(|(name, _)| format!("home/{name}") != target(what));
                    kept.for_each(|(name, bytes)| assert_eq!(after.get(name), Some(bytes), "{what} {steps}: {name}"));
                    let file = root.join(target(what));
                    match file.exists().then(|| whole(&file)) {
                        Some(found) if found == text => new += 1,
                        found => {
                            assert_eq!(found.as_ref(), before.get(&target(what)["home/".len()..]), "{what} {steps}");
                            old += 1;
                        }
                    }
                    // The next save ends it, whatever the stopped one left.
                    match what {
                        "save" => docs.save(&back),
                        _ => docs.save_as(&back, target(what)),
                    }
                    .unwrap_or_else(|e| panic!("{what} {steps}: {e:?}"));
                    assert_eq!(whole(&file), text, "{what} {steps}");
                    drop((docs, folders, store));
                    fs::remove_dir_all(&root).unwrap();
                    if status == Some(78) {
                        return (what, steps, old, new);
                    }
                    steps += 1;
                }
            })
        })
        .collect();
    for save in saves {
        let (what, steps, old, new) = save.join().unwrap();
        // Two pictures take at least three steps each, and the text two.
        assert!(steps >= 8 && old >= 6 && new >= 2, "{what}: {steps} steps, {old} old, {new} new");
    }
}

/// Every picture and its folder's entry are synced before the text gets its name: a power cut in between leaves no text
/// without its pictures.
#[test]
fn the_pictures_are_there_to_last_before_the_text_is() {
    let desk = laid_out();
    let mut docs = desk.start();
    let (_, id) = at_work(&mut docs, "first");
    let steps: Arc<Mutex<Vec<String>>> = Arc::default();
    let (seen, home) = (steps.clone(), fs::canonicalize(desk.root.join("home")).unwrap());
    on_durable_step(Some(Box::new(move |tag, at| {
        // What the session keeps of its own, as the name of the folder, is no step of the notebook.
        let Ok(name) = at.strip_prefix(&home) else { return };
        seen.lock().unwrap().push(format!("{tag} {}", name.to_str().unwrap().replace('\\', "/")));
    })));
    save(&mut docs, "first", &id).unwrap();
    on_durable_step(None);
    let steps = steps.lock().unwrap().clone();
    let steps: Vec<&str> = steps.iter().map(String::as_str).filter(|step| !step.starts_with("temp_sync")).collect();
    let expected = [
        "sync_dir ",
        "folder new.files",
        "create new.files/b.png",
        "sync_dir new.files",
        "create new.files/c.png",
        "sync_dir new.files",
        "rename new.6nb",
        "sync_dir ",
    ];
    assert_eq!(steps, expected);
}

/// Files whose writes fail from the `left`-th on.
#[derive(Clone)]
struct Full {
    files: MemFiles,
    left: Arc<Mutex<usize>>,
}

impl Full {
    fn takes(&self) -> Result<(), Error> {
        let mut left = self.left.lock().unwrap();
        *left = left.checked_sub(1).ok_or_else(|| Error::new(DISK_FULL, "the disk is full"))?;
        Ok(())
    }
}

impl Files for Full {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.takes()?;
        self.files.write_at(place, bytes, published)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.takes()?;
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }

    fn discard(&self, place: &Place, sha256: &str) -> Result<(), Error> {
        self.files.discard(place, sha256)
    }
}

/// A full disk at any write of a save: nothing in the solver's folder has changed, the text and the pictures are there, and
/// the save goes on once there is room.
#[test]
fn a_full_disk_changes_nothing_and_loses_nothing() {
    let desk = Desk::new();
    let (a, e) = (picture(1), picture(5));
    let start = [
        ("home/ring.6nb", notebook("ring", &[("a.png", &a)])),
        ("home/ring.files/a.png", a.clone()),
        ("home/old.6nb", notebook("old", &[("e.png", &e)])),
        ("home/old.files/e.png", e.clone()),
    ];
    for what in SAVES {
        let writes = if what.starts_with("save_as") { 4 } else { 3 };
        for room in 0..=writes {
            let (files, left) = (MemFiles::new(), Arc::new(Mutex::new(room)));
            start.iter().for_each(|(name, bytes)| files.put(name, bytes));
            let full = Box::new(Full { files: files.clone(), left: left.clone() });
            let history = desk.layer.store().history_reader();
            let mut store = DocumentStore::new(common::kernel(), Table::h08(), history, full, SESSION_FILE);
            store.set_session_files(Box::new(MemFiles::new()));
            let mut docs = SharedDocuments::new(store);
            let (new, id) = at_work(&mut docs, what);
            let there = |name: &str| files.get(name);
            let all = ["ring", "old", "new"]
                .map(|stem| ["a", "b", "c", "e"].map(|n| format!("home/{stem}.files/{n}.png")).to_vec())
                .concat();
            let state = || {
                let texts = ["home/ring.6nb", "home/old.6nb", "home/new.6nb"].map(there);
                (texts, all.iter().map(|name| there(name)).collect::<Vec<_>>())
            };
            let before = state();
            let answer = save(&mut docs, what, &id);
            assert_eq!(answer.is_ok(), room == writes, "{what} {room}: {answer:?}");
            if room < writes {
                assert_eq!(refusal(answer), DISK_FULL);
                assert!(state() == before, "{what} {room}");
                assert_eq!((contents(&docs, &id), dirty(&docs, &id)), (new.clone(), true));
                shows(&docs, &id, "b.png", &picture(2));
                *left.lock().unwrap() = 100;
                save(&mut docs, what, &id).unwrap();
            }
            assert_eq!((there(target(what)), dirty(&docs, &id)), (Some(new), false));
            for (name, n) in [("b.png", 2), ("c.png", 3)] {
                let at = format!("{}.files/{name}", target(what).strip_suffix(".6nb").unwrap());
                assert_eq!(there(&at), Some(picture(n)), "{what} {room}");
            }
        }
    }
}

/// A folder that does not sync: what the save put there goes again, or stays with the text that names it.
#[test]
fn a_folder_that_does_not_sync_leaves_a_whole_notebook() {
    for fails in 0..4 {
        let desk = laid_out();
        let mut docs = desk.start();
        let (new, id) = at_work(&mut docs, "save");
        let before = files(&desk.root.join("home"));
        let synced = AtomicUsize::new(0);
        on_points(Some(Box::new(move |point| {
            point != Point::Syncs || synced.fetch_add(1, Ordering::Relaxed) != fails
        })));
        let saved = docs.save(&id);
        on_points(None);
        assert_eq!(saved.is_ok(), fails == 3, "{fails}: {saved:?}");
        let found = whole(&desk.root.join("home/ring.6nb"));
        if fails < 2 {
            assert_eq!(files(&desk.root.join("home")), before, "{fails}");
        } else {
            assert_eq!(found, new, "its text got the name, and its pictures stay with it");
        }
        assert_eq!((contents(&docs, &id), dirty(&docs, &id)), (new.clone(), fails < 3), "{fails}");
        docs.save(&id).unwrap();
        assert_eq!(whole(&desk.root.join("home/ring.6nb")), new);
    }
}

// ----- the log -----

fn members(all: &[(&str, Value)]) -> Value {
    Value::Object(all.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect())
}

/// What a row answers, a job's too.
fn answer(desk: &mut Desk, row: &str, args: &[(&str, Value)]) -> Value {
    let mut receipt = desk.hand.invoke(&mut desk.layer, row, members(args)).unwrap();
    if matches!(receipt.status, Status::Running(_)) {
        desk.layer.run_jobs();
        receipt = desk.layer.kernel_outcome(&c600_command::Caller::Shell, &receipt.command, &receipt.request);
    }
    let Status::Completed(done) = &receipt.status else { panic!("{row}: {:?}", receipt.status) };
    let result = done.result.as_ref().and_then(|result| desk.layer.document_result(&result.digest));
    result.cloned().unwrap_or(Value::Null)
}

/// An export by a direct call, with the notebooks of the solve.
fn with_notebooks(docs: &mut SharedDocuments, file: &str) {
    let along = Along { notebooks: true, plan_notes: false };
    let reserved = docs.reserve_along(LogFormat::Log, file, along).unwrap();
    docs.export_reserved(&reserved).unwrap();
}

/// The answer to an export of the solve, with or without its notebooks, or as the row does it by itself.
fn exported(desk: &mut Desk, file: &str, notebooks: Option<bool>) -> Value {
    let format = if file.ends_with(".c600") { "c600" } else { "c600log" };
    let mut args = vec![("history", text(SESSION_DOCUMENT)), ("format", text(format)), ("destination", text(file))];
    args.extend(notebooks.map(|with| ("notebooks", Value::Bool(with))));
    answer(desk, LOG_EXPORT_ROW, &args)
}

/// What an answer says of the notebooks: how many there are and how many pictures, what stays behind with why, and the
/// sentence for the solver.
fn says(answer: &Value) -> (Option<i64>, Option<i64>, Vec<(String, Option<String>, String)>, Option<String>) {
    let count = |name: &str| answer.get(name).and_then(Value::as_i64);
    let of = |one: &Value, name: &str| one.get(name).and_then(Value::as_str).map(str::to_owned);
    let stay = answer.get("stay").and_then(Value::as_array).into_iter().flatten();
    let stay = stay.map(|one| (of(one, "notebook").unwrap(), of(one, "picture"), of(one, "why").unwrap())).collect();
    (count("notebooks"), count("pictures"), stay, of(answer, "message"))
}

fn stays(notebook: &str, picture: Option<&str>, why: &str) -> (String, Option<String>, String) {
    (notebook.to_owned(), picture.map(str::to_owned), why.to_owned())
}

/// The notebooks of a log: the name, the bytes and the pictures of each.
fn carried(log: &[u8]) -> Vec<(String, Vec<u8>, BTreeMap<String, Vec<u8>>)> {
    match notebooks::read(&c600_log::read(log).unwrap()).unwrap() {
        notebooks::Held::None => Vec::new(),
        notebooks::Held::Here(all) => {
            all.into_iter().map(|one| (one.name, one.text.into_bytes(), one.pictures)).collect()
        }
        later => panic!("{later:?}"),
    }
}

fn pictures<const N: usize>(all: [(&str, &Vec<u8>); N]) -> BTreeMap<String, Vec<u8>> {
    all.into_iter().map(|(name, bytes)| (name.to_owned(), bytes.clone())).collect()
}

fn is_in(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|at| at == word.as_bytes())
}

/// Never: a log that lacks a notebook of the solve without a word, or has another text than the solver sees. It takes those
/// that are open as they stand in the window, saved or not, those that are only in the box as they lie on the disk, and
/// none that the solver took out of the box. Each is there once.
#[test]
fn a_log_takes_the_notebooks_of_the_box_as_they_are_now() {
    let mut desk = Desk::new();
    let (red, blue, green) = (picture(1), picture(2), picture(3));
    let closed = notebook("closed", &[("red.png", &red), ("blue.png", &blue)]);
    desk.put("home/a.6nb", &closed);
    desk.put("home/a.files/red.png", &red);
    desk.put("home/a.files/blue.png", &blue);
    desk.put("home/b.6nb", &notebook("as it was saved", &[]));
    desk.put("home/c.6nb", &notebook("taken out of the box", &[]));
    desk.put("home/d.6cs", b"% a script");
    let mut docs = desk.start();
    desk.layer.set_documents(Box::new(docs.clone()));
    for file in ["home/a.6nb", "home/b.6nb", "home/c.6nb", "home/d.6cs"] {
        answer(&mut desk, DOCUMENT_OPEN_ROW, &[("file", text(file))]);
    }
    for file in ["home/a.6nb", "home/c.6nb"] {
        docs.close(file, false).unwrap();
    }
    answer(&mut desk, BOX_ROW, &[("document", text("home/c.6nb")), ("shelf", text(""))]);
    let typed = notebook("as it stands in the window", &[]);
    docs.with(|s| s.edit("home/b.6nb", &typed)).unwrap();
    // One that was never saved, with a picture that lies in the session's own files.
    let new = create(&mut docs, &notebook("new", &[]));
    docs.add_picture(&new, "green.png", &green).unwrap();
    let fresh = notebook("new", &[("green.png", &green)]);
    docs.with(|s| s.edit(&new, &fresh)).unwrap();
    let before = files(&desk.root.join("home"));

    let told = exported(&mut desk, "home/solve.c600log", Some(true));
    let sentence = "The log carries 3 notebooks and 3 pictures.";
    assert_eq!(says(&told), (Some(3), Some(3), vec![], Some(sentence.to_owned())));
    let log = desk.get("home/solve.c600log");
    let expected = [
        ("a.6nb".to_owned(), closed, pictures([("red.png", &red), ("blue.png", &blue)])),
        ("b.6nb".to_owned(), typed, pictures([])),
        (format!("{new}.6nb"), fresh, pictures([("green.png", &green)])),
    ];
    assert_eq!(carried(&log), expected);
    let read = c600_log::read(&log).unwrap();
    assert_eq!(read.documents.iter().map(|one| &*one.kind).collect::<Vec<_>>(), ["script"], "each is there once");
    assert!(!is_in(&log, "as it was saved") && !is_in(&log, "taken out of the box"));
    // No name of a folder of this computer.
    assert!(!is_in(&log, desk.root.file_name().unwrap().to_str().unwrap()));
    let mut after = files(&desk.root.join("home"));
    after.remove("solve.c600log").unwrap();
    assert_eq!(after, before);

    // A solve without any has a log as it was, and an answer without a word.
    let mut bare = Desk::new();
    let mut docs = bare.start();
    bare.layer.set_documents(Box::new(docs.clone()));
    let told = exported(&mut bare, "home/solve.c600log", None);
    assert_eq!(says(&told), (None, None, vec![], None));
    docs.export(LogFormat::Log, "home/other.c600log").unwrap();
    assert!(c600_log::read(&bare.get("home/other.c600log")).unwrap().extensions.is_empty());
    for desk in [&mut desk, &mut bare] {
        desk.layer.refuse_documents(Error::new(code::ROW_NOT_BUILT, "the test is over"));
    }
}

/// Never: a picture or a notebook that stays behind without a word, or that keeps the solver from their log. The answer names
/// each with why, and the log itself says how many notebooks it lacks, as it does for the solver's other texts.
#[test]
fn what_a_log_cannot_take_is_named_and_stops_nothing() {
    let mut desk = Desk::new();
    let all: Vec<_> = (1..=4).map(picture).collect();
    let names = ["whole.png", "gone.png", "changed.png", "folder.png"];
    let named: Vec<_> = names.iter().copied().zip(all.iter().map(Vec::as_slice)).collect();
    let book = notebook("four pictures", &named);
    desk.put("home/a.6nb", &book);
    desk.put("home/a.files/whole.png", &all[0]);
    desk.put("home/a.files/changed.png", &all[0]);
    desk.put("home/a.files/folder.png/x", b"");
    let others = ["home/b.6nb", "home/c.6nb", "away/d.6nb", "away/e.6nb", "home/0/f.6nb", "home/g.6nb"];
    others.iter().for_each(|file| desk.put(file, &notebook("text", &[])));
    let (mut docs, folders) = opened(&desk.root.join("solve"), desk.layer.store());
    for name in ["home", "away"] {
        assert_eq!(folders.grant(&desk.root.join(name)).unwrap(), name);
    }
    desk.layer.set_documents(Box::new(docs.clone()));
    for file in others.into_iter().chain(["home/a.6nb"]) {
        answer(&mut desk, DOCUMENT_OPEN_ROW, &[("file", text(file))]);
        docs.close(file, false).unwrap();
    }
    fs::remove_file(desk.root.join("home/b.6nb")).unwrap();
    desk.put("home/c.6nb", b"no notebook");
    // Windows lets nobody remove a folder that the program has open, but the files in it.
    let away = if cfg!(windows) {
        for file in ["away/d.6nb", "away/e.6nb"] {
            fs::remove_file(desk.root.join(file)).unwrap();
        }
        "its file is not there"
    } else {
        fs::remove_dir_all(desk.root.join("away")).unwrap();
        "its file does not open"
    };
    // One folder that does not open keeps no other one of the same place behind.
    fs::remove_dir_all(desk.root.join("home/0")).unwrap();
    desk.put("home/0", b"no folder");
    desk.put("home/g.6nb", &vec![b' '; notebook::MAX_BYTES + 1]);

    let told = exported(&mut desk, "home/solve.c600log", Some(true));
    let (gone, unread) = ("its file is not there", "its file does not open");
    let (there, pictures_there, mut stay, message) = says(&told);
    assert_eq!((there, pictures_there), (Some(1), Some(1)), "{told:?}");
    let other = stay.iter().position(|one| one.0 == "home/c.6nb").map(|at| stay.remove(at)).expect("the third");
    assert!(other.1.is_none() && other.2.starts_with("it cannot be read: line 1"), "{other:?}");
    stay.sort();
    let expected = [
        stays("away/d.6nb", None, away),
        stays("away/e.6nb", None, away),
        // A file where its folder was: Windows finds no file on that way.
        stays("home/0/f.6nb", None, if cfg!(windows) { gone } else { unread }),
        stays("home/a.6nb", Some("changed.png"), "its file is not the picture that was put into the notebook"),
        stays("home/a.6nb", Some("folder.png"), unread),
        stays("home/a.6nb", Some("gone.png"), gone),
        stays("home/b.6nb", None, gone),
        stays("home/g.6nb", None, "its file is too large for a notebook"),
    ];
    assert_eq!(stay, expected);
    let sentence = "The log carries 1 notebook and 1 picture. 6 notebooks and 3 pictures stay behind.";
    assert_eq!(message.as_deref(), Some(sentence));
    let log = desk.get("home/solve.c600log");
    assert_eq!(carried(&log), [("a.6nb".to_owned(), book, pictures([("whole.png", &all[0])]))]);
    let read = c600_log::read(&log).unwrap();
    assert_eq!(read.workspace.get("notebooks_left_out"), Some(&Value::Int(6)));
    // The window tells this one as words on solves and macros.
    assert_eq!((read.workspace.get("left_out"), told.get("left_out")), (None, None));
    let (passed, told) = docs_check(&mut desk, "home/solve.c600log");
    let sentence =
        "An import opens the 1 notebook and 1 picture of this log here. 6 notebooks of the solve are not in \
                    this log.";
    assert_eq!(
        (passed, says(&told)),
        (true, (Some(1), Some(1), vec![], Some(sentence.to_owned()))),
        "a reader is told too"
    );
}

/// Never: a solve that gets no log because its pictures are larger than one. What has room goes.
#[test]
fn a_log_has_the_pictures_that_it_has_room_for() {
    let mut desk = Desk::new();
    let large = |n: u8| vec![n; notebook::MAX_PICTURE_BYTES as usize];
    let all = [large(1), large(2), large(3)];
    let names = ["a.png", "b.png", "c.png"];
    let named: Vec<_> = names.iter().copied().zip(all.iter().map(Vec::as_slice)).collect();
    desk.put("home/a.6nb", &notebook("three large ones", &named));
    for (name, bytes) in &named {
        desk.put(&format!("home/a.files/{name}"), bytes);
    }
    let mut docs = desk.start();
    docs.open("home/a.6nb").unwrap();
    desk.layer.set_documents(Box::new(docs));
    let told = exported(&mut desk, "home/solve.c600log", Some(true));
    let why = "the log has no room for it: a log has up to 64 MB";
    let sentence = "The log carries 1 notebook and 2 pictures. 1 picture stays behind.";
    let stay = vec![stays("home/a.6nb", Some("c.png"), why)];
    assert_eq!(says(&told), (Some(1), Some(2), stay, Some(sentence.to_owned())));
    assert!(docs_check(&mut desk, "home/solve.c600log").0);
}

/// Whether the check of a log passed, with its answer.
fn docs_check(desk: &mut Desk, file: &str) -> (bool, Value) {
    let told = answer(desk, LOG_CHECK_ROW, &[("file", text(file))]);
    (told.get("passed") == Some(&Value::Bool(true)), told)
}

/// Never: a word of a notebook in a log that the solver wanted without them, or in one whose form has no place for them and
/// does not say so.
#[test]
fn a_log_without_the_notebooks_has_no_word_of_them() {
    let mut desk = Desk::new();
    let red = picture(1);
    desk.put("home/a.6nb", &notebook("kept to myself", &[("red.png", &red)]));
    desk.put("home/a.files/red.png", &red);
    let mut docs = desk.start();
    docs.open("home/a.6nb").unwrap();
    create(&mut docs, &notebook("and this", &[]));
    desk.layer.set_documents(Box::new(docs.clone()));
    let plain = |why: &str| vec![stays("home/a.6nb", None, why), stays("untitled-1", None, why)];
    let sentence = Some("2 notebooks stay behind.".to_owned());

    let told = exported(&mut desk, "home/solve.c600log", Some(false));
    assert_eq!(says(&told), (Some(0), Some(0), plain("this log is written without notebooks"), sentence.clone()));
    let log = desk.get("home/solve.c600log");
    for word in ["kept to myself", "and this", "600-cell-notebook", "a.6nb", "red.png"] {
        assert!(!is_in(&log, word), "{word}");
    }
    let (passed, told) = docs_check(&mut desk, "home/solve.c600log");
    let lacks = "2 notebooks of the solve are not in this log.";
    assert_eq!((passed, says(&told)), (true, (Some(0), Some(0), vec![], Some(lacks.to_owned()))));

    let told = exported(&mut desk, "home/solve.c600", None);
    assert_eq!(says(&told), (Some(0), Some(0), plain("a log of this form has no place for notebooks"), sentence));
}

/// The notes of the plan and the line for tomorrow, as the solver wrote them.
const NOTES: [&str; 3] = ["first by the rim", "ask about the buffers", "tomorrow the last ring"];

/// A solve with a notebook, a plan with [`NOTES`], an order and a planned buffer, and a goal with a name.
fn with_plan() -> (Desk, SharedDocuments) {
    let mut desk = Desk::new();
    desk.put("home/a.6nb", &notebook("kept to myself", &[]));
    let mut docs = desk.start();
    docs.open("home/a.6nb").unwrap();
    desk.layer.set_documents(Box::new(docs.clone()));
    let edit = |fields: &[(&str, Value)]| members(fields);
    let plan = vec![
        edit(&[("set", text("order")), ("to", Value::Array(vec![Value::Int(7), Value::Int(9)]))]),
        edit(&[("orbit", Value::Int(7)), ("set", text("note")), ("to", text(NOTES[0]))]),
        edit(&[("orbit", Value::Int(9)), ("set", text("note")), ("to", text(NOTES[1]))]),
        edit(&[("orbit", Value::Int(9)), ("set", text("aside")), ("to", Value::Bool(true))]),
        edit(&[("set", text("tomorrow")), ("to", text(NOTES[2]))]),
    ];
    answer(&mut desk, "solve.plan.set", &[("plan", Value::Array(plan))]);
    answer(&mut desk, "solve.goal.begin", &[("name", text("a name of my own"))]);
    (desk, docs)
}

/// The answer to an export as the window asks for one, with the ticks that it names.
fn ticked(desk: &mut Desk, file: &str, notebooks: Option<bool>, notes: Option<bool>) -> Value {
    let format = if file.ends_with(".c600") { "c600" } else { "c600log" };
    let mut args = vec![("history", text(SESSION_DOCUMENT)), ("format", text(format)), ("destination", text(file))];
    args.extend(notebooks.map(|with| ("notebooks", Value::Bool(with))));
    args.extend(notes.map(|with| ("plan_notes", Value::Bool(with))));
    answer(desk, LOG_EXPORT_ROW, &args)
}

/// Never (W12.7): an export takes the notebooks or the notes of the plan along that the solver did not tick, or keeps quiet
/// about what stays. A request that names no switch leaves both at home. Each pair of ticks, and the order of the plan, which
/// is no note, goes with every one.
#[test]
fn an_export_takes_only_what_was_ticked() {
    let (mut desk, _docs) = with_plan();
    let ticks = [None, Some(false), Some(true)];
    for (n, (notebooks, notes)) in ticks.iter().flat_map(|a| ticks.iter().map(move |b| (*a, *b))).enumerate() {
        let file = format!("home/solve-{n}.c600log");
        let told = ticked(&mut desk, &file, notebooks, notes);
        let log = desk.get(&file);
        let (books, noted) = (notebooks == Some(true), notes == Some(true));
        let case = format!("{notebooks:?} {notes:?} {told:?}");
        assert_eq!(is_in(&log, "kept to myself"), books, "{case}");
        for note in NOTES {
            assert_eq!(is_in(&log, note), noted, "{note}: {case}");
        }
        assert!(!is_in(&log, "a name of my own"), "{case}");
        let read = c600_log::read(&log).unwrap();
        let [plan] = &read.solve.plans[..] else { panic!("one plan: {case}") };
        assert_eq!((&plan.order[..], plan.orbits[&9].aside), (&[7, 9][..], true), "{case}");
        // What went and what stayed, and the log itself says as much.
        let count = |of: &Value, name: &str| of.get(name).and_then(Value::as_i64);
        assert_eq!(count(&told, "notebooks"), Some(i64::from(books)), "{case}");
        let [went, left] = ["plan_notes", "plan_notes_left"].map(|name| count(&told, name));
        assert_eq!((went, left), if noted { (Some(3), Some(0)) } else { (Some(0), Some(3)) }, "{case}");
        // The name of the goal, and the notes where they stay.
        let texts = Some(if noted { 1 } else { 4 });
        assert_eq!((count(&told, "left_out"), count(&read.workspace, "left_out")), (texts, texts), "{case}");
        let message = told.get("message").and_then(Value::as_str).unwrap();
        let of_books = if books { "The log carries 1 notebook." } else { "1 notebook stays behind." };
        let of_notes = if noted { "The log carries 3 notes of the plan." } else { "3 notes of the plan stay behind." };
        assert_eq!(message, format!("{of_books} {of_notes}"), "{case}");
        assert!(docs_check(&mut desk, &file).0, "{case}");
    }
}

/// Never (W12.7): the notes of the plan in a file that no tick asked for: the file that the solve is saved as, the session's
/// own log and its checkpoints. And a form that has no place for them says so, whatever was ticked.
#[test]
fn the_notes_of_the_plan_go_nowhere_else() {
    let (mut desk, mut docs) = with_plan();
    docs.save_as(SESSION_DOCUMENT, "home/saved.c600log").unwrap();
    let told = ticked(&mut desk, "home/solve.c600", Some(true), Some(true));
    let sentence = "1 notebook stays behind. 3 notes of the plan stay behind.";
    assert_eq!(says(&told).3.as_deref(), Some(sentence));
    let left = told.get("plan_notes_left").and_then(Value::as_i64);
    assert_eq!((left, told.get("left_out").and_then(Value::as_i64)), (Some(3), Some(4)));
    docs.save(SESSION_DOCUMENT).unwrap();
    docs.exit().unwrap();
    for (name, bytes) in files(&desk.root.join("home")).into_iter().chain(files(&desk.root.join("solve/saves"))) {
        for note in NOTES {
            assert!(!is_in(&bytes, note), "{note} is in {name}");
        }
    }
}

/// An export of a solve without a plan says nothing of one, ticked or not, and the bytes are the same.
#[test]
fn a_tick_for_notes_that_are_not_there_changes_nothing() {
    let mut desk = Desk::new();
    let docs = desk.start();
    desk.layer.set_documents(Box::new(docs));
    let told = ticked(&mut desk, "home/a.c600log", Some(true), Some(true));
    assert_eq!((told.get("plan_notes"), told.get("message")), (None, None), "{told:?}");
    ticked(&mut desk, "home/b.c600log", None, None);
    assert_eq!(desk.get("home/a.c600log"), desk.get("home/b.c600log"));
}

/// Never: the solve's file loses the notebooks that it had, at a later save or at the exit. A solve that is saved as a file is
/// a log as an export is one, each time. Its own log among the session's files has none: what is unsaved comes back from it
/// as before.
#[test]
fn a_solve_that_is_saved_as_a_file_keeps_its_notebooks_there() {
    let desk = Desk::new();
    let (red, blue) = (picture(1), picture(2));
    let book = notebook("mine", &[("red.png", &red), ("blue.png", &blue)]);
    desk.put("home/a.6nb", &book);
    desk.put("home/a.files/red.png", &red);
    desk.put("home/a.files/blue.png", &blue);
    let mut docs = desk.start();
    docs.open("home/a.6nb").unwrap();
    let all = || [("a.6nb".to_owned(), book.clone(), pictures([("red.png", &red), ("blue.png", &blue)]))];
    let sentence = || Some("The log carries 1 notebook and 2 pictures.".to_owned());

    let told = docs.save_as(SESSION_DOCUMENT, "home/solve.c600log").unwrap();
    assert_eq!(says(&told), (Some(1), Some(2), vec![], sentence()));
    assert_eq!(carried(&desk.get("home/solve.c600log")), all());
    let told = docs.open("home/solve.c600log").unwrap();
    assert_eq!(told.get("dirty"), Some(&Value::Bool(false)), "it was just saved: {told:?}");
    let told = docs.save(SESSION_DOCUMENT).unwrap();
    assert_eq!(says(&told), (Some(1), Some(2), vec![], sentence()));
    let told = docs.exit().unwrap();
    assert_eq!(told.get("file"), Some(&text("home/solve.c600log")));
    assert_eq!(carried(&desk.get("home/solve.c600log")), all());

    fs::remove_file(desk.root.join("home/a.files/red.png")).unwrap();
    let told = docs.exit().unwrap();
    let stay = vec![stays("home/a.6nb", Some("red.png"), "its file is not there")];
    let sentence = "The log carries 1 notebook and 1 picture. 1 picture stays behind.";
    assert_eq!(says(&told), (Some(1), Some(1), stay, Some(sentence.to_owned())));

    for (name, bytes) in files(&desk.root.join("solve/saves")) {
        if name.ends_with(".c600log") {
            assert!(carried(&bytes).is_empty(), "{name}");
        }
    }
}

/// A whole log out and in: another solve takes it in, and has the same notebooks with the same bytes, as new documents that
/// are not saved yet. Never: a file written into the solver's folders, a notebook twice after a second import, a notebook
/// from a log that is gone after a return.
#[test]
fn a_whole_log_out_and_in_keeps_the_notebooks_and_their_pictures() {
    let (red, blue) = (picture(1), picture(2));
    let book = notebook("the rings", &[("red.png", &red), ("blue.png", &blue)]);
    let expected = [("a.6nb".to_owned(), book.clone(), pictures([("red.png", &red), ("blue.png", &blue)]))];
    let mut out = Desk::new();
    turn(&mut out);
    for (file, bytes) in [("a.6nb", &book), ("a.files/red.png", &red), ("a.files/blue.png", &blue)] {
        out.put(&format!("home/{file}"), bytes);
    }
    let mut docs = out.start();
    docs.open("home/a.6nb").unwrap();
    with_notebooks(&mut docs, "home/solve.c600log");
    let log = out.get("home/solve.c600log");
    assert_eq!(carried(&log), expected);

    let mut into = Desk::new();
    into.put("home/solve.c600log", &log);
    let mut docs = into.start();
    into.layer.set_documents(Box::new(docs.clone()));
    let (passed, told) = docs_check(&mut into, "home/solve.c600log");
    assert!(passed, "{told:?}");
    let before = "An import opens the 1 notebook and 2 pictures of this log here.";
    assert_eq!(says(&told), (Some(1), Some(2), vec![], Some(before.to_owned())));
    let told = imported(&mut into, "home/solve.c600log", &told);
    let after = "1 notebook from the log is open now and not saved yet.";
    assert_eq!(told.get("message"), Some(&text(after)), "{told:?}");
    assert_eq!(told.get("opened").unwrap().canonical(), "[\"a.6nb\"]");
    let taken = "a.6nb";
    assert_eq!(contents(&docs, taken), book);
    assert!(dirty(&docs, taken) && field(&docs, taken, "file") == Value::Null);
    for (name, bytes) in [("red.png", &red), ("blue.png", &blue)] {
        shows(&docs, taken, name, bytes);
    }
    assert_eq!(names(&into.root.join("home")), ["solve.c600log"], "nothing is written beside the log");

    // Its own log has it again, and another import of the same one brings nothing twice.
    with_notebooks(&mut docs, "home/again.c600log");
    assert_eq!(carried(&into.get("home/again.c600log")), expected);
    let (_, told) = docs_check(&mut into, "home/solve.c600log");
    let told = imported(&mut into, "home/solve.c600log", &told);
    assert_eq!(told.get("message"), Some(&text("1 notebook of the log is here already.")), "{told:?}");
    assert_eq!(docs.with(|s| s.open_documents().len()), 1);
    // Once the solver has changed theirs, the log's comes beside it.
    let mine = notebook("the rings, and more", &[("red.png", &red), ("blue.png", &blue)]);
    docs.with(|s| s.edit(taken, &mine)).unwrap();
    let (_, told) = docs_check(&mut into, "home/solve.c600log");
    let told = imported(&mut into, "home/solve.c600log", &told);
    assert_eq!(told.get("opened").unwrap().canonical(), "[\"a-2.6nb\"]");
    assert_eq!((contents(&docs, taken), contents(&docs, "a-2.6nb")), (mine.clone(), book.clone()));

    // It comes back as every unsaved text does.
    docs.exit().unwrap();
    into.layer.refuse_documents(Error::new(code::ROW_NOT_BUILT, "the session is over"));
    drop(docs);
    let docs = into.start();
    assert_eq!((contents(&docs, taken), contents(&docs, "a-2.6nb")), (mine, book));
    shows(&docs, "a-2.6nb", "red.png", &red);
}

/// A turn in the solve, so that its log has one to bring in.
fn turn(desk: &mut Desk) {
    let word = json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(1)]))]);
    let args = c600_command::draft_args(&Value::Array(vec![word]));
    let asked = desk.hand.invoke(&mut desk.layer, "operation.preview", args).unwrap();
    let Status::Running(id) = asked.status else { panic!("{:?}", asked.status) };
    desk.layer.run_jobs();
    c600_command::HeadlessFrames::new().present(&mut desk.hand, &mut desk.layer, id).unwrap();
    let args = json::object([("preview", Value::Int(id as i64))]);
    let done = desk.hand.invoke(&mut desk.layer, "operation.execute", args).unwrap().status;
    assert!(matches!(done, Status::Committed(_)), "{done:?}");
}

/// The import of a log whose check answered `checked`, and what the solver is told after it.
fn imported(desk: &mut Desk, file: &str, checked: &Value) -> Value {
    let sha256 = checked.get("sha256").unwrap().clone();
    let checked = json::object([("file", text(file)), ("sha256", sha256)]);
    let args = json::object([("checked", checked), ("confirm", Value::Bool(true))]);
    let receipt = desk.hand.invoke(&mut desk.layer, LOG_IMPORT_ROW, args).unwrap();
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    desk.layer.import_told()
}

/// Never: a log whose notebook was cut or changed, or has text for a picture or a picture for text, that passes the check and
/// is taken in. One of a later version is not damaged: its turns come in, and the solver reads that the notebooks do not.
#[test]
fn a_damaged_notebook_in_a_log_is_refused_and_a_later_one_is_told() {
    let red = picture(1);
    let mut out = Desk::new();
    turn(&mut out);
    out.put("home/a.6nb", &notebook("the rings", &[("red.png", &red)]));
    out.put("home/a.files/red.png", &red);
    let mut docs = out.start();
    docs.open("home/a.6nb").unwrap();
    with_notebooks(&mut docs, "home/solve.c600log");
    let whole = c600_log::read(&out.get("home/solve.c600log")).unwrap();
    let changed = |change: &dyn Fn(&str) -> String| {
        let mut log = whole.clone();
        let value = &mut log.extensions[0].value;
        let new = change(&value.canonical());
        assert_ne!(new, value.canonical());
        *value = json::parse(new.as_bytes()).unwrap();
        c600_log::write(&log).unwrap()
    };
    let data = whole.extensions[0].value.get("notebooks").unwrap().as_array().unwrap()[0].clone();
    let data = data.get("pictures").unwrap().as_array().unwrap()[0].get("data").unwrap().as_str().unwrap().to_owned();
    let cases: [(&str, &dyn Fn(&str) -> String, &str); 4] = [
        ("cut", &|all| all.replace("the rings", "the rin"), "sha256"),
        ("a picture changed", &|all| all.replace(&data, &data.replace("AQEB", "AgIC")), "pictures[0].data"),
        ("text for a picture", &|all| all.replace(&data, "dGhlIHJpbmdz"), "pictures[0].data"),
        ("a picture for text", &|all| all.replace("600-cell-notebook-1", &data), "sha256"),
    ];
    let mut desk = Desk::new();
    let docs = desk.start();
    desk.layer.set_documents(Box::new(docs.clone()));
    for (what, change, at) in cases {
        desk.put("home/bad.c600log", &changed(change));
        let (passed, told) = docs_check(&mut desk, "home/bad.c600log");
        let problems = told.get("problems").and_then(Value::as_array).unwrap();
        assert!(!passed && problems.len() == 1, "{what}: {told:?}");
        let of = |name: &str| problems[0].get(name).and_then(Value::as_str).unwrap();
        assert_eq!((of("code"), of("gate")), (c600_log::code::PERSISTENCE_FORMAT, "format"), "{what}");
        assert_eq!(of("at"), format!("extensions[0].value.notebooks[0].{at}"), "{what}");
        assert_eq!(says(&told), (None, None, vec![], None), "{what}");
        let checked =
            json::object([("file", text("home/bad.c600log")), ("sha256", told.get("sha256").unwrap().clone())]);
        let args = json::object([("checked", checked), ("confirm", Value::Bool(true))]);
        let receipt = desk.hand.invoke(&mut desk.layer, LOG_IMPORT_ROW, args).unwrap();
        assert!(matches!(receipt.status, Status::Refused(_)), "{what}: {:?}", receipt.status);
    }
    desk.put("home/later.c600log", &changed(&|all| all.replace("\"version\":1", "\"version\":2")));
    let (passed, told) = docs_check(&mut desk, "home/later.c600log");
    let sentence = "The notebooks of this log are of a later version of the program. They stay in the file.";
    assert_eq!((passed, says(&told)), (true, (None, None, vec![], Some(sentence.to_owned()))), "{told:?}");
    let told = imported(&mut desk, "home/later.c600log", &told);
    assert_eq!(told.get("message"), Some(&text(sentence)));
    assert!(docs.with(|s| s.open_documents().is_empty()));
    assert!(desk.kept().is_empty());
}

/// Never: an import that is done and says nothing of a picture that it could not keep. The notebook is open all the same.
#[test]
fn an_import_names_the_picture_that_it_could_not_keep() {
    let (red, blue) = (picture(1), picture(2));
    let mut out = Desk::new();
    turn(&mut out);
    out.put("home/a.6nb", &notebook("the rings", &[("red.png", &red), ("blue.png", &blue)]));
    out.put("home/a.files/red.png", &red);
    out.put("home/a.files/blue.png", &blue);
    let mut docs = out.start();
    docs.open("home/a.6nb").unwrap();
    with_notebooks(&mut docs, "home/solve.c600log");

    let mut desk = Desk::new();
    desk.put("home/solve.c600log", &out.get("home/solve.c600log"));
    let docs = desk.start();
    desk.layer.set_documents(Box::new(docs.clone()));
    // A folder stands where the copy of this one would.
    desk.put(&format!("solve/saves/pictures/{}/x", sha256_hex(&red)), b"");
    let (_, told) = docs_check(&mut desk, "home/solve.c600log");
    let told = imported(&mut desk, "home/solve.c600log", &told);
    let (.., stay, message) = says(&told);
    assert_eq!(stay.iter().map(|one| (&*one.0, one.1.as_deref())).collect::<Vec<_>>(), [("a.6nb", Some("red.png"))]);
    let sentence = "1 notebook from the log is open now and not saved yet. 1 picture stays in the file.";
    assert_eq!(message.as_deref(), Some(sentence));
    shows(&docs, "a.6nb", "blue.png", &blue);
    assert_eq!(docs.picture("a.6nb", "red.png").unwrap().0, PictureState::Missing);
}

// ----- the backup -----

/// What the manifest of a backup says of the pictures that the texts name: the digests of those in it, and whether it says
/// that others are left out.
fn in_backup(manifest: &Json) -> (Vec<String>, bool) {
    let payload = manifest.get("payload").unwrap();
    let (Some(Json::List(members)), Some(Json::List(excluded))) = (payload.get("members"), payload.get("excluded"))
    else {
        panic!("{manifest:?}")
    };
    let pictures = members.iter().filter(|member| member.get("role") == Some(&Json::text("pictures")));
    let digest = |member: &Json| codec::sha_of(member.get("blob").unwrap().get("decoded").unwrap()).unwrap().to_owned();
    (pictures.map(digest).collect(), excluded.contains(&Json::text("pictures that a notebook names")))
}

/// Backs the solve up as the program does, with its open documents, and gives what the backup says and the documents of the
/// solve that a restore makes of it.
fn there_and_back(desk: &Desk, docs: &SharedDocuments, to: &str) -> (Json, SharedDocuments) {
    let (disk, go) = (Fs::default(), AtomicBool::new(false));
    let capture = docs.capture(|| None).unwrap();
    let backup = capture.backup(None, &disk);
    let (reader, solve) = (desk.layer.store().history_reader(), desk.root.join("solve"));
    let zip = desk.root.join(format!("{to}.zip"));
    let manifest = backup.write(&reader, &solve, &zip, &mut |_| {}, &go).unwrap();
    // The warning before a backup is measured as the backup is written, but for a damaged picture: it goes by the size alone.
    let Capacity::Known(room) = Meter::new(reader, &solve).refresh(&backup, 1, &go, &mut |_| {}).capacity else {
        panic!("{to}: no measure")
    };
    let over = room["bundle_stored"].used - fs::metadata(&zip).unwrap().len();
    assert_eq!(over > 0, to.ends_with("changed"), "{to}: {over}");

    let rules = Rules { admit: admission::solve, single: one_name };
    let staged = backup.stage(&zip, Fresh::start(&desk.root.join(to), rules).unwrap(), &mut |_| {}, &go).unwrap();
    assert_eq!(staged.manifest(), &manifest, "{to}");
    staged.publish(|| true).unwrap();
    let store = JournalStore::open(Box::new(FsDisk::new(&desk.root.join(to)).unwrap())).unwrap();
    let (docs, _) = opened(&desk.root.join(to), &store);
    (manifest, docs)
}

/// The pictures of a notebook without a file lie in the session's own files alone, so the backup has them, each with its
/// digest, small and large ones. So does it those of a notebook with a file that the session keeps still.
#[test]
fn a_backup_has_the_pictures_that_the_session_keeps() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let (red, large) = (picture(1), [picture(2), vec![7; 700_000]].concat());
    let id = create(&mut docs, b"");
    docs.with(|s| s.edit(&id, &notebook("", &[]))).unwrap();
    for (name, bytes) in [("red.png", &red), ("large.png", &large)] {
        docs.add_picture(&id, name, bytes).unwrap();
    }
    let book = notebook("the rings", &[("red.png", &red), ("large.png", &large), ("again.png", &red)]);
    docs.with(|s| s.edit(&id, &book)).unwrap();
    let unused = docs.add_picture(&id, "unused.png", &picture(3)).unwrap();
    assert_eq!(desk.kept().len(), 3, "{unused:?}");

    let (manifest, back) = there_and_back(&desk, &docs, "back");
    let mut digests = vec![sha256_hex(&red), sha256_hex(&large)];
    digests.sort();
    let (mut had, left_out) = in_backup(&manifest);
    had.sort();
    assert_eq!((had, left_out), (digests, false));
    assert_eq!(manifest.get("payload").unwrap().get("drafts").unwrap().get("complete"), Some(&Json::Bool(true)));
    assert_eq!(contents(&back, &id), book);
    shows(&back, &id, "red.png", &red);
    shows(&back, &id, "large.png", &large);
    shows(&back, &id, "again.png", &red);
    assert_eq!(files(&desk.root.join("back/saves/pictures")).len(), 2, "one that no text names is not in it");
}

/// A build that knows no notebook says that a backup with one is of a later version, also where it has no picture. One
/// without a notebook is what it was.
#[test]
fn a_backup_with_a_notebook_is_of_a_later_form() {
    for (kind, text_, form) in [
        (DocumentKind::Notebook, notebook("no picture", &[]), 3),
        (DocumentKind::Notebook, b"no notebook that reads".to_vec(), 3),
        (DocumentKind::Script, b"// a script".to_vec(), 2),
    ] {
        let desk = Desk::new();
        let mut docs = desk.start();
        let id = id(&docs.create(kind).unwrap());
        docs.with(|s| s.edit(&id, &text_)).unwrap();
        let (manifest, back) = there_and_back(&desk, &docs, "back");
        assert_eq!(manifest.get("version"), Some(&Json::Int(form)));
        assert_eq!((contents(&back, &id), in_backup(&manifest)), (text_, (Vec::new(), false)));
    }
}

/// Never: a backup without a picture that one of its texts names, and no word of it. A copy that is gone, that has other
/// bytes, that is a folder or a link or is too large does not stop the backup of the solve, and neither does a notebook
/// whose pictures lie beside its own file.
#[test]
fn a_backup_says_that_a_picture_is_not_in_it() {
    let red = picture(1);
    let at = |desk: &Desk| desk.root.join("solve/saves/pictures").join(sha256_hex(&red));
    type Harm = fn(&Path);
    let harms: [(&str, Harm); 5] = [
        ("gone", |at| fs::remove_file(at).unwrap()),
        ("changed", |at| fs::write(at, b"other").unwrap()),
        ("a folder", |at| (fs::remove_file(at).unwrap(), fs::create_dir(at).unwrap()).1),
        ("too large", |at| fs::OpenOptions::new().write(true).open(at).unwrap().set_len((16 << 20) + 1).unwrap()),
        ("a second name", |at| fs::hard_link(at, at.with_extension("png")).unwrap()),
    ];
    // Windows' std does not tell the number of a file's names; the program brings its own check there (`fresh::one_name`).
    let here = harms.len() - usize::from(cfg!(windows));
    for (what, harm) in harms.into_iter().take(here) {
        let desk = Desk::new();
        let mut docs = desk.start();
        let id = create(&mut docs, &notebook("", &[]));
        docs.add_picture(&id, "red.png", &red).unwrap();
        docs.add_picture(&id, "blue.png", &picture(2)).unwrap();
        docs.with(|s| s.edit(&id, &notebook("", &[("red.png", &red), ("blue.png", &picture(2))]))).unwrap();
        harm(&at(&desk));
        let (manifest, back) = there_and_back(&desk, &docs, &format!("back {what}"));
        assert_eq!(in_backup(&manifest), (vec![sha256_hex(&picture(2))], true), "{what}");
        shows(&back, &id, "blue.png", &picture(2));
        assert_eq!(back.picture(&id, "red.png").unwrap().0, PictureState::Missing, "{what}");
    }

    let desk = Desk::new();
    desk.put("home/a.6nb", &notebook("", &[("red.png", &red)]));
    desk.put("home/a.files/red.png", &red);
    let mut docs = desk.start();
    docs.open("home/a.6nb").unwrap();
    let (manifest, _) = there_and_back(&desk, &docs, "back");
    assert_eq!(in_backup(&manifest), (vec![], true), "the solver's own folder is not in a backup");
}

/// Never: a backup that the solver takes for more than it is. What its answer says names each notebook whose pictures it has
/// not all, with the folder where they lie, and counts them. A picture that it has is none of them, wherever it lies.
#[test]
fn a_backup_names_the_folders_of_the_pictures_that_it_has_not() {
    let (desk, red, blue, green) = (Desk::new(), picture(1), picture(2), picture(3));
    for (file, all) in [
        ("home/a.6nb", vec![("red.png", &red), ("blue.png", &blue), ("red.png", &red)]),
        ("away/deep/a.6nb", vec![("red.png", &red)]),
        ("home/none.6nb", vec![]),
    ] {
        let given: Vec<(&str, &[u8])> = all.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
        desk.put(file, &notebook("", &given));
    }
    let said = |docs: &SharedDocuments, to: &str| {
        let moment = docs.capture(|| None).unwrap();
        let (manifest, _) = there_and_back(&desk, docs, to);
        let left = moment.pictures_left(&manifest).into_iter().map(|(name, value)| (name.to_owned(), value));
        Value::Object(left.collect()).canonical()
    };
    let (mut docs, folders) = opened(&desk.root.join("solve"), desk.layer.store());
    for name in ["home", "away"] {
        assert_eq!(folders.grant(&desk.root.join(name)).unwrap(), name);
    }
    docs.open("home/none.6nb").unwrap();
    assert_eq!(said(&docs, "nothing"), "{}");

    docs.open("home/a.6nb").unwrap();
    assert_eq!(
        said(&docs, "one"),
        r#"{"message":"The backup lacks 2 pictures. Copy their folder home/a.files too.","pictures_left":[{"folder":"home/a.files","notebook":"home/a.6nb","pictures":2}]}"#
    );
    // One that waits in the solve for the next save is in the backup.
    docs.add_picture("home/none.6nb", "green.png", &green).unwrap();
    docs.with(|s| s.edit("home/none.6nb", &notebook("", &[("green.png", &green)]))).unwrap();
    docs.open("away/deep/a.6nb").unwrap();
    let id = create(&mut docs, &notebook("", &[]));
    docs.add_picture(&id, "blue.png", &blue).unwrap();
    docs.with(|s| s.edit(&id, &notebook("", &[("blue.png", &blue)]))).unwrap();
    fs::write(desk.root.join("solve/saves/pictures").join(sha256_hex(&blue)), b"other").unwrap();
    let deep = r#"{"folder":"away/deep/a.files","notebook":"away/deep/a.6nb","pictures":1}"#;
    let home = r#"{"folder":"home/a.files","notebook":"home/a.6nb","pictures":2}"#;
    let message = "The backup lacks 3 pictures. Copy their folders away/deep/a.files and home/a.files too. \
        It lacks 1 picture that is damaged, gone or too large for it.";
    let own = format!(r#"{{"folder":null,"notebook":"{id}","pictures":1}}"#);
    let mut all = [deep, home, &own];
    all.sort_by_key(|one| one.split_once("notebook").unwrap().1);
    let expected = format!(r#"{{"message":"{message}","pictures_left":[{}]}}"#, all.join(","));
    assert_eq!(said(&docs, "all changed"), expected);
}

/// The archive that an exit keeps in the session's own folder has no second copy of the pictures beside it, and brings the
/// texts back with them.
#[test]
fn a_recovery_point_leaves_the_pictures_where_they_are() {
    let desk = Desk::new();
    let mut docs = desk.start();
    let red = picture(1);
    let id = create(&mut docs, &notebook("", &[]));
    docs.add_picture(&id, "red.png", &red).unwrap();
    docs.with(|s| s.edit(&id, &notebook("", &[("red.png", &red)]))).unwrap();
    let go = AtomicBool::new(false);
    let point = docs.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &go).unwrap();
    let at = desk.root.join("solve/saves").join(point.name());
    point.select(&go).unwrap();
    let disk = Fs::default();
    let manifest = Backup::new(&common::kernel(), None, &disk).verify(&at, &mut |_| {}, &go).unwrap();
    assert_eq!(in_backup(&manifest), (vec![], true));
    drop(docs);
    let docs = desk.start();
    shows(&docs, &id, "red.png", &red);
}
