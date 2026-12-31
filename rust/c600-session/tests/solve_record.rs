//! K2 SM-03 (draft; owner, 25 December 2026): the solver's words on the record of a solve, on the disk, in a backup and in
//! a log. Each test is one case that must never happen; `c600-command`'s `solve_record.rs` has the ones of the layer.
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use c600_command::kept::{Branch, Goal, Holds, Kept, Lock, OrbitPlan, Plan, Stretch};
use c600_command::layer::owned_prefixes;
use c600_command::{
    draft_args, CommandLayer, Direction, HeadlessFrames, LogFormat, Provenance, Receipt, RecordValue, RecordWrite,
    Secret, Shell, Stands, Status, Table, Transaction, TransactionKind, DESK_REDO_ROW, DESK_UNDO_ROW,
    DOCUMENT_SAVE_ROW, EXIT_ROW, LOG_EXPORT_ROW, MACRO_METADATA_ROW, MACRO_SAVE_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{object, Value};
use c600_kernel::ProtectedSet;
use c600_log::MoveAction;
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, FsDisk, MemDisk};
use c600_session::documents::{session_log, DocumentStore, FsFiles};
use c600_session::persist::backup::{Backup, Fs};
use c600_session::JournalStore;

const NOTE: &str = "solve.record.note";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![object([("kind", text("word")), ("moves", moves)])])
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

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Solve {
    fn new(disk: Box<dyn Disk>) -> Solve {
        let k = common::kernel();
        let store = JournalStore::create(disk).unwrap();
        let layer = CommandLayer::new(k.clone(), Table::h08(), secret(), store, "s", k.solved(), ProtectedSet::none());
        Solve::over(layer)
    }

    fn open(disk: Box<dyn Disk>) -> Solve {
        let store = JournalStore::open(disk).unwrap();
        Solve::over(CommandLayer::open(common::kernel(), Table::h08(), secret(), store).unwrap())
    }

    fn over(mut layer: CommandLayer<JournalStore>) -> Solve {
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        Solve { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new() }
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let Status::Running(id) = self.press("operation.preview", draft_args(&word(letters))).status else { panic!() };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", object([("preview", Value::Int(id as i64))]))
    }

    fn step(&mut self, row: &str, direction: Direction) {
        let desk = row.starts_with("desk");
        let hint = if desk { self.layer.desk_hint(direction) } else { self.layer.undo_hint(direction) }.unwrap();
        self.done(row, object([("hint", hint.to_json())]));
    }

    /// The text of the words that stand on the solve that began at `solve`, or on its step.
    fn said(&self, solve: u64, entry: Option<u64>) -> Option<String> {
        let read = self.layer.solve_record(solve).unwrap();
        let of = |list: &str| read.get(list).and_then(Value::as_array).unwrap().to_vec();
        let words = match entry {
            None => read.get("words").cloned(),
            Some(entry) => {
                let mut steps = of("finished").into_iter().chain(of("elsewhere"));
                let step = steps.find(|step| step.get("entry") == Some(&Value::Int(entry as i64)));
                step.and_then(|step| step.get("words").cloned())
            }
        };
        words?.get("text").and_then(Value::as_str).map(str::to_owned)
    }
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

fn words(solve: u64, entry: Option<u64>, said: &str) -> Value {
    let entry = entry.map_or(Value::Null, |entry| Value::Int(entry as i64));
    object([("record", object([("entry", entry), ("solve", Value::Int(solve as i64))])), ("text", text(said))])
}

/// A fresh folder of this process under the test target, which goes with it.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let folder =
            std::env::current_exe().unwrap().parent().unwrap().join(format!("test-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Temp(folder)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Never: a text that was confirmed is gone after a kill at any write boundary, after a restored backup, or after two more
/// solves in the folder. A text is kept in a file of its own beside the journal, so it has boundaries of its own.
#[test]
#[allow(non_snake_case)]
fn SM03_acknowledged_words_survive() {
    let longest = "words\né ".repeat(250);
    let said: [(Option<()>, &str); 5] =
        [(None, "first"), (Some(()), "the step"), (None, &longest), (None, ""), (None, "last")];
    // Turns back to solved, so that the turn finishes the orbits it moved.
    let solve = |f: &mut Solve| {
        f.turn(&[1, 2]);
        f.turn(&[-2, -1])
    };
    let whole = MemDisk::new();
    let mut f = Solve::new(Box::new(whole.clone()));
    let step = solve(&mut f);
    let before = whole.writes();
    for (at, said) in &said {
        f.done(NOTE, words(0, at.map(|()| step), said));
    }
    let writes = whole.writes() - before;
    drop(f);
    let mut failed = 0;
    for lost in 0..=writes {
        let disk = MemDisk::new();
        let mut f = Solve::new(Box::new(disk.clone()));
        assert_eq!(solve(&mut f), step);
        assert_eq!(disk.writes(), before);
        disk.fail_from(before + lost);
        let (mut stood, mut pending) = (BTreeMap::new(), None);
        for (at, said) in &said {
            let entry = at.map(|()| step);
            if !landed(&f.press(NOTE, words(0, entry, said))) {
                pending = Some((entry, said.to_string()));
                break;
            }
            stood.insert(entry, said.to_string());
        }
        // The last write of a press may be one that its answer does not wait for.
        failed += usize::from(pending.is_some());
        assert!(pending.is_none() || lost < writes, "{lost}");
        drop(f);
        disk.heal();
        disk.crash();
        let f = Solve::open(Box::new(disk.clone()));
        for entry in [None, Some(step)] {
            // A press that was not answered may have landed or not; nothing else may stand there.
            let found = f.said(0, entry).unwrap_or_default();
            let confirmed = stood.get(&entry).cloned().unwrap_or_default();
            let sure = !pending.as_ref().is_some_and(|(at, said)| *at == entry && *said == found);
            assert!(!sure || found == confirmed, "boundary {lost}: {found:?} for {confirmed:?}");
        }
        assert_eq!(f.layer.head_entry().unwrap().0, step, "boundary {lost}: no turn is lost");
    }
    assert!(failed >= said.len(), "{failed} of {writes} boundaries");

    let tmp = Temp::new("words");
    let at = |name: &str| -> Box<dyn Disk> { Box::new(FsDisk::new(&tmp.0.join(name)).unwrap()) };
    let mut f = Solve::new(at("first"));
    let step = solve(&mut f);
    f.done(NOTE, words(0, Some(step), "the step"));
    f.done(NOTE, words(0, None, &longest));
    // An undo after the words: the backup judges the histories by itself, and the words are in neither.
    f.step("session.undo", Direction::Undo);
    f.step("session.redo", Direction::Redo);
    let holds = |f: &Solve, tag: &str| {
        assert_eq!((f.said(0, None), f.said(0, Some(step))), (Some(longest.clone()), Some("the step".into())), "{tag}");
    };
    holds(&f, "live");
    let (k, fs_disk, run) = (common::kernel(), Fs::default(), AtomicBool::new(false));
    let backup = Backup::new(&k, None, &fs_disk);
    let (zip, folder) = (tmp.0.join("backup.zip"), tmp.0.join("restored"));
    backup.write(&f.layer.store().history_reader(), &tmp.0.join("first"), &zip, &mut |_| {}, &run).unwrap();
    fs::create_dir(&folder).unwrap();
    backup.unpack(&zip, &folder, &mut |_| {}, &run).unwrap();
    let pending = SessionDisk::existing(&folder).unwrap().prepare();
    let store = JournalStore::open_pending(pending).unwrap();
    holds(&Solve::over(CommandLayer::open(k, Table::h08(), secret(), store).unwrap()), "the backup");
    drop(f);
    for name in ["second", "third"] {
        let mut other = Solve::new(at(name));
        let step = solve(&mut other);
        assert_eq!((other.said(0, None), other.said(0, Some(step))), (None, None), "{name}");
        other.done(NOTE, words(0, None, name));
    }
    holds(&Solve::open(at("first")), "after two more solves");
}

/// Never: a log or an exported file has the words, and none says that it left them out. The note of a macro stays at home
/// too (`macro.metadata.set`), and the undo of it still converts.
#[test]
fn words_stay_at_home_when_a_solve_becomes_a_log() {
    const MINE: &str = "my own words 1f6b";
    let tmp = Temp::new("home");
    let path = tmp.0.join("solve");
    let mut f = Solve::new(Box::new(FsDisk::new(&path).unwrap()));
    fs::create_dir(tmp.0.join("files")).unwrap();
    let files = FsFiles::new(&tmp.0.join("files")).unwrap();
    let reader = f.layer.store().history_reader();
    let docs = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(files), "live.c600log");
    f.layer.set_documents(Box::new(docs));
    let exported = |f: &mut Solve, name: &str, format: LogFormat| {
        let args = [("destination", text(name)), ("format", text(format.name())), ("history", text(WHOLE_SESSION))];
        let started = f.press(LOG_EXPORT_ROW, object(args));
        f.layer.run_jobs();
        let receipt = f.layer.outcome(&started.command, &started.request).unwrap();
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        let result = done.result.as_ref().unwrap();
        (f.layer.document_result(&result.digest).unwrap().clone(), fs::read(tmp.0.join("files").join(name)).unwrap())
    };

    f.turn(&[1, 2]);
    let (answer, plain) = exported(&mut f, "plain.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), c600_log::read(&plain).unwrap().workspace), (None, Value::Null));
    let step = f.turn(&[-2, -1]);
    f.done(NOTE, words(0, None, MINE));
    f.done(NOTE, words(0, Some(step), MINE));
    f.done(NOTE, words(0, None, &format!("{MINE} again")));
    let save = [("confirm", Value::Bool(true)), ("name", text("m")), ("word", object([("recipe", word(&[1]))]))];
    f.done(MACRO_SAVE_ROW, object(save));
    let pin = object([("record", text("macro/m")), ("version", Value::Int(1))]);
    let note = object([("note", text(MINE)), ("tile", Value::Null)]);
    f.done(MACRO_METADATA_ROW, object([("macro", pin), ("metadata", note)]));
    f.step(DESK_UNDO_ROW, Direction::Undo);
    f.step(DESK_REDO_ROW, Direction::Redo);
    f.turn(&[5]);

    let history = f.layer.store().history_reader().history().unwrap();
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let nodes = log.moves.iter().filter_map(|entry| match &entry.action {
        MoveAction::Workspace(step) => Some(step),
        _ => None,
    });
    let nodes: Vec<_> = nodes.collect();
    let [kept] = nodes[..] else { panic!("one node for what the desk comes to, and none for the words: {nodes:?}") };
    let records: Vec<&str> = kept
        .value
        .get("records")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|write| write.get("name").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(records, ["macro/m"], "the macro without its note");
    for (name, format) in [("a.c600log", LogFormat::Log), ("a.c600", LogFormat::C600)] {
        let (answer, bytes) = exported(&mut f, name, format);
        assert_eq!(answer.get("left_out"), Some(&Value::Int(3)), "{name}");
        assert!(!holds(&bytes, MINE), "{name}");
    }
    let (_, bytes) = exported(&mut f, "b.c600log", LogFormat::Log);
    assert_eq!(c600_log::read(&bytes).unwrap().workspace.canonical(), r#"{"left_out":3}"#);
    let state = c600_log::compile(&common::kernel(), &bytes);
    assert!(state.passed());
    assert_eq!(state.state().unwrap().digest(), f.layer.revision().digest);
    // A save is a log too, and says so once. A text that the solver or an undo has taken away stays nowhere and is not
    // counted, in a save as in an export.
    let saved = |f: &mut Solve| {
        let receipt = f.press(DOCUMENT_SAVE_ROW, object([("document", text(SESSION_DOCUMENT))]));
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        f.layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().get("left_out").cloned()
    };
    assert_eq!(saved(&mut f), Some(Value::Int(3)));
    f.done(NOTE, words(0, Some(step), ""));
    assert_eq!(saved(&mut f), Some(Value::Int(2)));
    f.step("session.undo", Direction::Undo);
    f.step(DESK_UNDO_ROW, Direction::Undo);
    let (answer, bytes) = exported(&mut f, "c.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), saved(&mut f)), (Some(&Value::Int(1)), Some(Value::Int(1))));
    assert!(!holds(&bytes, MINE));
    f.done(NOTE, words(0, None, ""));
    let (answer, bytes) = exported(&mut f, "d.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), saved(&mut f)), (None, None));
    assert_eq!(c600_log::read(&bytes).unwrap().workspace, Value::Null);
    // The program's own save at its exit is a log as well. The solve has the words.
    f.done(EXIT_ROW, object([]));
    assert!(!holds(&fs::read(tmp.0.join("files/live.c600log")).unwrap(), MINE));
    assert!(objects(&path).iter().any(|object| holds(object, MINE)));
}

/// A record of each kind that only its own rows write ([`owned_prefixes`]), with `said` wherever the solver writes words
/// into it, and `None` for a kind without any. A new kind has to say it here.
fn sample(prefix: &str, said: &str) -> Option<Value> {
    let said = || said.to_owned();
    let holds = Holds { places: vec![3], pieces: Vec::new(), groups: vec!["set/mine".into()], orbits: vec![4] };
    let orbit = OrbitPlan { note: Some(said()), tool: None, buffers: vec![7], aside: false };
    let orbits = [(2, orbit.clone()), (5, orbit)].into_iter().collect();
    Some(match prefix {
        "solve-note/" => object([("text", text(&said()))]),
        "macro-note/" => object([("note", text(&said())), ("tile", Value::Null)]),
        "checkpoint/" => object([("name", text(&said())), ("order", Value::Int(1))]),
        "goal/" => Goal { name: said(), done: Some(said()), from: 0, to: None }.to_payload(),
        "branch/" => Branch { name: Some(said()), dropped: true }.to_payload(),
        "stretch/" => Stretch { name: Some(said()), line: 1, first: Some(1), last: Some(1) }.to_payload(),
        "lock/" => Lock { name: said(), on: true, holds }.to_payload(),
        "plan/" => Plan { order: vec![2], orbits, tomorrow: Some(said()), told: None }.to_payload(),
        "claim/" => {
            let one = |member: &str| Value::Array(vec![object([(member, text(&said()))])]);
            object([
                ("sentence", text(&said())),
                ("assumes", Value::Array(vec![text(&said()), text(&said())])),
                ("tried", one("text")),
                ("pictures", one("caption")),
            ])
        }
        // The timer, the grips, the places and the pieces, and what a file of the box is; the names of sets, macros and
        // sockets are what the log is read by.
        "session.timer.start"
        | "session.timer.stop"
        | "set/"
        | "grip/"
        | "macro/"
        | "block/"
        | "macro-socket/"
        | "box/" => return None,
        new => panic!("what does the solver write into a record under `{new}`?"),
    })
}

/// Never: a log has the solver's own words out of a record of any kind, whichever history the record stands in and
/// whichever build wrote it, or it does not say how many texts it left out. What was taken away is not counted.
#[test]
fn no_kind_of_record_takes_the_solvers_words_into_a_log() {
    const MINE: &str = "my own words 7c2a";
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let history = f.layer.store().history_reader().history().unwrap();
    let kinds: Vec<_> = owned_prefixes().filter_map(|prefix| Some((prefix, sample(prefix, MINE)?))).collect();
    assert_eq!(kinds.len(), 9);
    for (prefix, payload) in kinds {
        let texts = payload.canonical().matches(MINE).count();
        for stands in [Some(Stands::Nowhere), Some(Stands::Desk), None] {
            let mut history = history.clone();
            let mut wrote = |order: u64, payload: Option<Value>| {
                let value = payload.map(|payload| RecordValue { payload, provenance: "own".into() });
                let records = vec![RecordWrite { name: format!("{prefix}x"), value }];
                let of = history.transactions[0].clone();
                let kind = TransactionKind::Workspace;
                let own = Transaction { order, kind, row: "tool.own.write".into(), records, history: stands, ..of };
                history.transactions.push(own);
                let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
                (c600_log::write(&log).unwrap(), log.workspace)
            };
            let (bytes, told) = wrote(1000, Some(payload.clone()));
            assert!(!holds(&bytes, MINE), "{prefix} {stands:?}");
            assert_eq!(told.get("left_out"), Some(&Value::Int(texts as i64)), "{prefix} {stands:?}");
            let (bytes, told) = wrote(1001, None);
            assert!(!holds(&bytes, MINE), "{prefix} {stands:?}: taken away");
            assert_eq!(told, Value::Null, "{prefix} {stands:?}: taken away");
        }
    }
}

/// The records' values, which the journal names and does not hold.
fn objects(path: &Path) -> Vec<Vec<u8>> {
    let files = fs::read_dir(path.join("objects")).unwrap();
    files.map(|file| fs::read(file.unwrap().path()).unwrap()).collect()
}

fn holds(bytes: &[u8], words: &str) -> bool {
    let plain = c600_kernel::archive::gunzip(bytes, 1 << 28).unwrap_or_else(|_| bytes.to_vec());
    plain.windows(words.len()).any(|part| part == words.as_bytes())
}
