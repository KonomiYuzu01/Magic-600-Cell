//! More open notebooks than a log has room for (FP.9: 64 MB), each of a size that a notebook may have. What must never
//! happen: the exit leaves the file that the solve is saved as on an older move, or keeps less than what is open; an export
//! is refused for texts that it was not to have; and what does not fit is not told.
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use c600_command::documents::Along;
use c600_command::{draft_args, HeadlessFrames, Provenance, SESSION_DOCUMENT};
use c600_command::{CommandLayer, DocumentKind, Documents, LogFormat, Secret, Shell, Status, Table};
use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::FsDisk;
use c600_session::documents::{DocumentStore, Folders, FsFiles, Places, SharedDocuments};
use c600_session::JournalStore;

const BOOKS: usize = 5;
const SAVED: &str = "home/solve.c600log";

/// A test's folder, which goes with its owner.
struct Room(PathBuf);

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Desk {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    docs: SharedDocuments,
    room: Room,
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

fn documents(room: &Path, store: &JournalStore) -> SharedDocuments {
    let solve = room.join("solve");
    let folders = Folders::new(&solve).unwrap();
    let (k, history) = (common::kernel(), store.history_reader());
    let mut docs = DocumentStore::new(k, Table::h08(), history, Box::new(folders.clone()), "session.c600log");
    docs.set_session_files(Box::new(FsFiles::inside(&solve, "saves").unwrap()));
    docs.set_places(Places::default());
    docs.exit_by_journal();
    let docs = SharedDocuments::new(docs);
    docs.restore().unwrap();
    // A solve that knew another folder of this name gives this one a name of its own.
    folders.grant(&room.join("home")).unwrap();
    docs
}

impl Desk {
    fn new() -> Desk {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("large-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let room = Room(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        let _ = fs::remove_dir_all(&room.0);
        fs::create_dir_all(room.0.join("home")).unwrap();
        let journal = JournalStore::create(Box::new(FsDisk::new(&room.0.join("solve")).unwrap())).unwrap();
        let (k, none) = (common::kernel(), ProtectedSet::none());
        let secret = || Secret::fixed([7; 32]);
        let mut layer = CommandLayer::new(k.clone(), Table::h08(), secret(), journal, "s", k.solved(), none);
        layer.set_provenance(Box::new(Reader));
        let docs = documents(&room.0, layer.store());
        Desk { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new(), docs, room }
    }

    fn turn(&mut self, letter: i64) {
        let moves = Value::Array(vec![Value::Int(letter)]);
        let word = Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]);
        let asked = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(&word)).unwrap();
        let Status::Running(id) = asked.status else { panic!("{asked:?}") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let args = json::object([("preview", Value::Int(id as i64))]);
        let done = self.shell.invoke(&mut self.layer, "operation.execute", args).unwrap();
        assert!(matches!(done.status, Status::Committed(_)), "{done:?}");
    }

    fn add(&mut self, kind: DocumentKind, contents: &[u8]) -> String {
        let made = self.docs.create(kind).unwrap();
        let id = made.get("document").unwrap().as_str().unwrap().to_owned();
        self.docs.with(|s| s.edit(&id, contents)).unwrap();
        id
    }

    /// The moves of the log at `file`, and how many notebooks it has among its documents and in its own place for them.
    fn log(&self, file: &str) -> (usize, usize, usize) {
        let log = c600_log::read(&fs::read(self.room.0.join(file)).unwrap()).unwrap();
        let held = match c600_log::notebooks::read(&log).unwrap() {
            c600_log::notebooks::Held::Here(all) => all.len(),
            _ => 0,
        };
        (log.moves.len(), log.documents.iter().filter(|one| one.kind == "notebook").count(), held)
    }

    fn export(&mut self, format: LogFormat, file: &str, along: Along) -> Result<Value, c600_command::Error> {
        let reserved = self.docs.reserve_along(format, file, along)?;
        self.docs.export_reserved(&reserved)
    }

    /// The program was killed here: what the next start has, by the number of its documents and their digests.
    fn kept(&self) -> Vec<String> {
        let to = self.room.0.join("killed");
        let _ = fs::remove_dir_all(&to);
        common_copy(&self.room.0.join("solve"), &to.join("solve"));
        fs::create_dir_all(to.join("home")).unwrap();
        let store = JournalStore::open(Box::new(FsDisk::new(&to.join("solve")).unwrap())).unwrap();
        digests(&documents(&to, &store))
    }
}

fn common_copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        match entry.path().is_dir() {
            true => common_copy(&entry.path(), &to.join(entry.file_name())),
            false => drop(fs::copy(entry.path(), to.join(entry.file_name())).unwrap()),
        }
    }
}

fn digests(docs: &SharedDocuments) -> Vec<String> {
    docs.with(|s| {
        let of = |id: &str| s.document(id).unwrap().get("contents").unwrap().as_str().unwrap().to_owned();
        let mut all: Vec<_> =
            s.open_documents().into_iter().map(|id| c600_digest::sha256_hex(of(id).as_bytes())).collect();
        all.sort();
        all
    })
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// A notebook of some 14 MB, which is less than the 16 that it may have.
fn large(n: usize) -> Vec<u8> {
    let mut book = Notebook::new(&format!("Book {n}")).unwrap();
    for at in 0..14 {
        let body = Body::Text { text: format!("{n}/{at} {}", "x".repeat((1 << 20) - 100)) };
        notebook::apply(&mut book, Edit::Insert { at, cell: Cell { id: format!("c{at}"), body, extra: Vec::new() } })
            .unwrap();
    }
    notebook::write(&book)
}

fn says<'v>(answer: &'v Value, what: &str) -> &'v Value {
    answer.get(what).unwrap_or(&Value::Null)
}

/// The exit keeps every text, and the file that the solve is saved as has its last turn.
#[test]
fn an_exit_with_more_notebooks_than_a_log_holds_leaves_everything_as_it_is() {
    let mut desk = Desk::new();
    desk.turn(1);
    desk.docs.save_as(SESSION_DOCUMENT, SAVED).unwrap();
    assert_eq!(desk.log(SAVED), (1, 0, 0));
    for n in 0..BOOKS {
        desk.add(DocumentKind::Notebook, &large(n));
    }
    desk.turn(2);
    for row in ["save", "exit"] {
        let answer = if row == "save" { desk.docs.save(SESSION_DOCUMENT) } else { desk.docs.exit() };
        let answer = answer.unwrap_or_else(|e| panic!("{row}: {e:?}"));
        assert_eq!((says(&answer, "file"), says(&answer, "no_log")), (&text(SAVED), &Value::Null), "{row}");
        assert_eq!(says(&answer, "unwritten"), &Value::Null, "{row}");
        // Four of them have room, and the answer names the fifth.
        let (moves, among, held) = desk.log(SAVED);
        assert_eq!((among, held, moves), (0, 4, if row == "save" { 2 } else { 3 }), "{row}");
        assert_eq!(says(&answer, "notebooks"), &Value::Int(4), "{row}");
        assert_eq!(says(&answer, "stay").as_array().unwrap().len(), 1, "{row}");
        assert_eq!(desk.kept(), digests(&desk.docs), "{row}");
        if row == "save" {
            desk.turn(3);
        }
    }
    assert_eq!(digests(&desk.docs).len(), BOOKS);

    // Nothing can be written there any more: the exit keeps what is open, goes, and says what was not written.
    let file = desk.room.0.join(SAVED);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    desk.turn(4);
    let answer = desk.docs.exit().unwrap();
    // The window reads the two as one or the other.
    assert_eq!(says(&answer, "unwritten"), &Value::Null, "{answer:?}");
    let why = says(&answer, "no_log");
    assert_eq!(why.get("file"), Some(&text(SAVED)));
    assert_ne!(why.get("code"), Some(&text(c600_log::code::PERSISTENCE_SIZE)), "{answer:?}");
    assert_eq!(desk.kept(), digests(&desk.docs));
}

/// An export has the notebooks only where the solver ticks them, and then as many as have room.
#[test]
fn an_export_beside_large_notebooks_is_refused_for_none_of_them() {
    let mut desk = Desk::new();
    desk.turn(1);
    for n in 0..BOOKS {
        desk.add(DocumentKind::Notebook, &large(n));
    }
    let script = desk.add(DocumentKind::Script, b"// small");
    let along = |notebooks| Along { notebooks, plan_notes: false };
    for (file, ticked, held) in [("home/without.c600log", false, 0), ("home/with.c600log", true, 4)] {
        let answer = desk.export(LogFormat::Log, file, along(ticked)).unwrap_or_else(|e| panic!("{file}: {e:?}"));
        assert_eq!(desk.log(file), (1, 0, held), "{file}");
        assert_eq!(says(&answer, "stay").as_array().unwrap().len(), BOOKS - held, "{file}");
    }
    // A form that has no place for a text is written beside them too.
    desk.export(LogFormat::C600, "home/solve.c600.json", along(false)).unwrap();
    assert!(desk.room.0.join("home/solve.c600.json").exists());
    // And the solve itself compiles, which needs none of them.
    desk.docs.compile(SESSION_DOCUMENT).unwrap();

    // Other texts that are too large for it refuse it with the words of the limit, and it loses nothing.
    desk.docs.with(|s| s.edit(&script, "x".repeat(65 << 20).as_bytes())).unwrap();
    let before = digests(&desk.docs);
    let refused = desk.export(LogFormat::Log, "home/script.c600log", along(true)).unwrap_err();
    assert_eq!(refused.code, c600_log::code::PERSISTENCE_SIZE);
    assert!(refused.detail.contains("64") || refused.detail.contains("67108864"), "{}", refused.detail);
    assert!(!desk.room.0.join("home/script.c600log").exists());
    assert_eq!(digests(&desk.docs), before);
}

/// Where no log can have the other texts, the exit still goes and keeps them, and names the file that stays behind.
#[test]
fn an_exit_with_other_texts_that_no_log_holds_names_the_file_that_stays_behind() {
    let mut desk = Desk::new();
    desk.turn(1);
    desk.docs.save_as(SESSION_DOCUMENT, SAVED).unwrap();
    desk.add(DocumentKind::Notebook, &large(0));
    desk.add(DocumentKind::Script, "x".repeat(65 << 20).as_bytes());
    desk.turn(2);
    let answer = desk.docs.exit().unwrap();
    let why = says(&answer, "no_log");
    assert_eq!(why.get("code"), Some(&text(c600_log::code::PERSISTENCE_SIZE)), "{answer:?}");
    assert_eq!(why.get("file"), Some(&text(SAVED)));
    assert_eq!(desk.log(SAVED), (1, 0, 0));
    assert_eq!(desk.kept(), digests(&desk.docs));
}
