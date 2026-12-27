//! A word's commit keeps the word's own provenance block in KN4's journal ([`JournalStore`]; BND.35, PS1.16, PS1.32;
//! draft): after a power loss the journal gives, event by event, the origins that the live session wrote, and the same
//! assistance summary. An exported log says of each commit what its block says. It carries no blocks, so a session that
//! imports one reads its commit as `unknown`.
//! `c600-command/tests/commit_block.rs` has the journal form and every way a word is committed.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use c600_command::assistance::{journal_rows, summary_under};
use c600_command::macros::literal_digest;
use c600_command::{
    code, draft_args, Alphabet, CommandLayer, Direction, Error, HeadlessFrames, History, Kind, LogFormat, Origin,
    Overlay, Provenance, Receipt, RunWord, Secret, Shell, Status, Table, LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW,
    PARTIAL_UNDO_ROW, RECORD_ROW, WHOLE_SESSION,
};
use c600_digest::sha256;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_run::provenance::{self, field, Author, Pin, Producer, Profile};
use c600_session::disk::{Disk, Fault, MemDisk};
use c600_session::documents::{DocumentStore, MemFiles};
use c600_session::{JournalStore, HANDED};

const SECRET: [u8; 32] = [7; 32];
const LOG_FILE: &str = "logs/a.c600log";
/// Two tools' rows.
const FIRST: &str = "tool.first.go";
const SECOND: &str = "tool.second.again";
/// The word that every commit here applies.
const WORD: [i64; 2] = [1, 3];

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// The block of a word of the solver's tool `module` that took in the words with `parts`.
fn tool(module: &str, parts: &[&str]) -> String {
    let producer = Producer {
        contract: Pin::of("fixture-1", b"m6 fixture capability contract\n"),
        checker: None,
        author: Author::Own,
        module: sha256(module.as_bytes()),
        entry: "go".into(),
        profile: Profile::Solving,
    };
    let parts: Vec<[u8; 32]> = parts.iter().map(|part| sha256(part.as_bytes())).collect();
    String::from_utf8(provenance::canonical(&provenance::program(&producer, false, &parts))).unwrap()
}

/// The host's reader: it checks FP.17's form, admits every word and holds the blocks that it was given.
struct Reader(Vec<String>);

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|why| Error::new(code::PROVENANCE_INCOMPATIBLE, why))
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let named = provenance::read(block).map(|read| field::parts(&read)).unwrap_or_default();
        self.0.iter().filter(|held| named.contains(&sha256(held.as_bytes()))).cloned().collect()
    }
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

/// The session of `disk`, new or reopened, with a reader that holds `blocks` and the documents of `files`.
fn session(disk: &MemDisk, created: bool, blocks: &[&str], files: &MemFiles) -> Fixture {
    let (k, table) = (common::kernel(), Table::h08().with_drafts());
    let (secret, disk) = (|| Secret::fixed(SECRET), Box::new(disk.clone()));
    let store = if created { JournalStore::create(disk) } else { JournalStore::open(disk) }.expect("the journal opens");
    let service =
        DocumentStore::new(k.clone(), table.clone(), store.history_reader(), Box::new(files.clone()), "s1.c600log");
    let mut layer = match created {
        true => CommandLayer::new(k.clone(), table, secret(), store, "s1", k.solved(), ProtectedSet::none()),
        false => CommandLayer::open(k, table, secret(), store).expect("the journal replays"),
    };
    assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
    layer.set_provenance(Box::new(Reader(blocks.iter().map(|block| (*block).to_owned()).collect())));
    layer.set_documents(Box::new(service));
    layer.set_settle(Duration::ZERO);
    for row in [FIRST, SECOND] {
        layer.register_overlay(row, Kind::Query, &[], Overlay { module: "m".into(), entry: row.into() }).unwrap();
    }
    Fixture { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
}

impl Fixture {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Shows the pending preview and presses its commit.
    fn execute(&mut self) {
        let id = self.layer.preview().expect("a pending preview").id;
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let receipt = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    /// Commits the word that a run of `row` gave with `block`.
    fn commit_run(&mut self, row: &str, block: &str) {
        let receipt = self.press(row, json::object([]));
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        let job = self.layer.take_program_job().expect("the row's job");
        let word = RunWord {
            command: job.command.clone(),
            revision: job.revision.clone(),
            profile: self.layer.profile(),
            letters: WORD.to_vec(),
            block: block.to_owned(),
            document: Some("mine.6cs".to_owned()),
        };
        self.layer.finish_run(job.job, Value::Null, word).expect("the job runs").preview.expect("a preview");
        self.execute();
    }

    /// Commits the word of `draft`.
    fn commit(&mut self, draft: Value) {
        let receipt = self.press("operation.preview", draft);
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        assert_eq!(self.layer.run_jobs(), 1);
        self.execute();
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let receipt = self.press(row, json::object([("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
    }

    /// Runs a document row's job.
    fn job(&mut self, row: &str, args: Value) {
        let started = self.press(row, args);
        assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
        assert_eq!(self.layer.run_jobs(), 1);
        let receipt = self.layer.kernel_outcome(&c600_command::Caller::Shell, &started.command, &started.request);
        assert!(matches!(receipt.status, Status::Completed(_)), "{row}: {:?}", receipt.status);
    }

    fn history(&self) -> History {
        self.layer.store().history_reader().history().expect("the journal holds the session")
    }

    /// The assistance summary of the whole session, from its journal and the blocks that it keeps.
    fn summary(&self) -> Vec<u8> {
        let History { genesis, transactions, .. } = self.history();
        let (rows, admitted) = (journal_rows(&transactions), BTreeSet::from(["own".to_owned()]));
        summary_under(&genesis.session, genesis.epoch, &rows, &[], "policy", &admitted, self.layer.blocks())
    }

    /// The summary's commits: each row's author and count.
    fn authors(&self) -> Vec<(String, i64)> {
        let summary = json::parse(&self.summary()).unwrap();
        let rows = summary.get("commits").and_then(Value::as_array).unwrap().iter();
        rows.map(|row| Some((row.get("author")?.as_str()?.to_owned(), row.get("count")?.as_i64()?)))
            .collect::<Option<_>>()
            .expect("each row has an author and a count")
    }
}

/// The rows of a history: the event, whether it commits a word, and the word's block.
fn origins(history: &History) -> Vec<(String, bool, Option<String>)> {
    let own = |block: &[u8]| String::from_utf8(block.to_vec()).unwrap();
    journal_rows(&history.transactions).iter().map(|r| (r.event.to_owned(), r.commit, r.block.map(own))).collect()
}

/// The same word as a recipe that the solver types before a run gave it, from two tools whose names differ, one of which
/// took in another tool's word, and from a draft that the solver keeps with a typed word's block. After a power loss the
/// journal gives each commit's own origin, to a session that reopens it and to a reader that only inspects it, and the summary
/// has the same bytes with a host reader that holds nothing. An undo and a redo carry no block.
#[test]
fn a_power_loss_keeps_each_commits_own_origin() {
    let part = tool("part", &[]);
    let (first, second) = (tool("first", &[]), tool("second", &[&part]));
    let manual = String::from_utf8(common::manual()).unwrap();
    let (disk, files) = (MemDisk::new(), MemFiles::new());
    let mut live = session(&disk, true, &[&part], &files);
    live.commit(draft_args(&json::parse(format!(r#"[{{"kind": "word", "moves": {WORD:?}}}]"#).as_bytes()).unwrap()));
    live.step(Direction::Undo);
    live.commit_run(FIRST, &first);
    live.step(Direction::Undo);
    live.commit_run(SECOND, &second);
    live.step(Direction::Undo);
    let letters = Value::Array(WORD.map(Value::Int).to_vec());
    let args = json::object([("payload", letters), ("provenance", text(&manual)), ("record", text("draft"))]);
    assert!(matches!(live.press(RECORD_ROW, args).status, Status::Completed(_)));
    live.commit(json::object([("draft", json::object([("record", text("draft"))]))]));
    live.step(Direction::Undo);
    live.step(Direction::Redo);
    let (rows, summary, epoch) = (origins(&live.history()), live.summary(), live.layer.revision().epoch);
    let page = |f: &Fixture| {
        let request =
            [("at", Value::Null), ("before", Value::Null), ("history", text("moves")), ("limit", Value::Int(200))];
        let page = f.layer.history_page(&json::object(request)).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap().iter().rev();
        entries.map(|entry| entry.get("origin").unwrap().canonical()).collect::<Vec<_>>()
    };
    let noted = page(&live);
    let source = Some(c600_digest::sha256_hex(b"first"));
    let script = Origin::Script { document: Some("mine.6cs".to_owned()), source };
    assert_eq!(noted[1], script.to_json().canonical(), "the note beside the journal names the script");
    let blocks: Vec<Option<&str>> = rows.iter().filter(|(_, commit, _)| *commit).map(|(.., b)| b.as_deref()).collect();
    assert_eq!(blocks, [None, Some(first.as_str()), Some(second.as_str()), Some(manual.as_str())]);
    assert_eq!(rows.iter().filter(|(_, commit, block)| !commit && block.is_none()).count(), 6);
    drop(live);
    disk.end_holder();
    let resumed = session(&disk, false, &[], &files);
    assert_eq!(page(&resumed), noted, "a resume reads the notes beside the journal");
    drop(resumed);
    disk.crash();
    disk.end_holder();

    assert_eq!(origins(&JournalStore::inspect(Box::new(disk.clone())).expect("the journal reads")), rows);
    let restored = session(&disk, false, &[], &files);
    assert_ne!(restored.layer.revision().epoch, epoch, "a reopen draws an epoch");
    assert_eq!(origins(&restored.history()), rows);
    assert_eq!(restored.summary(), summary, "the same bytes");
    // The notes are written without a sync, so a power loss may take them. The journal's block still names the program.
    let source = |module: &[u8]| Some(c600_digest::sha256_hex(module));
    let programs = [b"first".as_slice(), b"second"].map(|m| Origin::Script { document: None, source: source(m) });
    assert_eq!(page(&restored)[1..3], programs.map(|origin| origin.to_json().canonical()));
}

/// A word that a run handed out stays the script's when the solver types it after a restart, though no preview was made
/// of it: the session keeps its digest and its block beside the journal. The file decides nothing else. A line that is cut
/// or strange spoils no other one, and a session that lost the file, or could not write it, has the typed word as the
/// solver's own and works on.
#[test]
fn a_word_that_a_run_handed_out_stays_the_scripts_after_a_restart() {
    let (files, block) = (MemFiles::new(), tool("first", &[]));
    let digest = literal_digest(Alphabet::Full, &WORD);
    let typed = |disk: &MemDisk| {
        disk.end_holder();
        let mut f = session(disk, false, &[], &files);
        f.commit(draft_args(&json::parse(format!(r#"[{{"kind": "word", "moves": {WORD:?}}}]"#).as_bytes()).unwrap()));
        let commit = f.history().transactions.pop().unwrap();
        commit.block
    };
    let handed = |fault: Option<Fault>| {
        let disk = MemDisk::new();
        let mut live = session(&disk, true, &[], &files);
        if let Some(fault) = fault {
            disk.fail_write(disk.writes(), fault);
        }
        live.layer.run_handed_out(vec![digest.clone()], &block, Some("mine.6cs".to_owned()));
        assert!(live.layer.recovery().is_none());
        disk
    };
    let whole = handed(None);
    let line = whole.clone().read(HANDED).unwrap().expect("the words' file");
    assert_eq!(typed(&whole), Some(block.clone()));
    for (what, bytes) in [
        ("a cut line before it", [&line[..line.len() / 2], &line].concat()),
        ("a cut line behind it", [&line[..], &line[..line.len() / 2]].concat()),
        ("a strange line", [b"\xff{}\n".as_slice(), &line].concat()),
    ] {
        let disk = handed(None);
        disk.overwrite(HANDED, &bytes);
        assert_eq!(typed(&disk), Some(block.clone()), "{what}");
    }
    for bytes in [b"".as_slice(), b"\0\0\0", &line[..line.len() / 2]] {
        let disk = handed(None);
        disk.overwrite(HANDED, bytes);
        assert_eq!(typed(&disk), None, "{} bytes", bytes.len());
    }
    let lost = handed(None);
    lost.crash();
    assert_eq!(lost.clone().read(HANDED).unwrap(), None, "the file is written without a sync");
    assert_eq!(typed(&lost), None);
    assert_eq!(typed(&handed(Some(Fault::Error))), None, "a write that failed");
}

/// The export of `f`'s session, read back: each commit's row, origin, assistance and note.
fn exported(f: &mut Fixture, files: &MemFiles) -> Vec<[String; 4]> {
    let whole =
        [("destination", text(LOG_FILE)), ("format", text(LogFormat::Log.name())), ("history", text(WHOLE_SESSION))];
    f.job(LOG_EXPORT_ROW, json::object(whole));
    let log = c600_log::read(&files.get(LOG_FILE).unwrap()).unwrap();
    let commit = |entry: &c600_log::MoveEntry| match &entry.action {
        c600_log::MoveAction::Commit(c) => {
            Some([c.name.clone(), c.origin.clone(), c.assistance.clone(), c.note.clone()])
        }
        _ => None,
    };
    log.moves.iter().filter_map(commit).collect()
}

/// An exported log says of each commit what the commit's own block says: a script's word is a script's, with the digest
/// of its source; a word that the solver keeps with a typed word's block is manual; and a word without a block is not known
/// to be the solver's. A step back inside a word leaves a part of that word, so it says what the word's commit says,
/// however often it is made. The export of a session that took the log in says as much of the one commit there.
#[test]
fn an_exported_log_says_what_each_commits_block_says() {
    let files = MemFiles::new();
    let (first, manual) = (tool("first", &[]), String::from_utf8(common::manual()).unwrap());
    let part = tool("part", &[]);
    let mut a = session(&MemDisk::new(), true, &[&part], &files);
    a.commit_run(FIRST, &first); // 1
    a.commit_run(SECOND, &tool("second", &[&part])); // 2
    let keep = |a: &mut Fixture, name: &str| {
        let letters = Value::Array(WORD.map(Value::Int).to_vec());
        let args = json::object([("payload", letters), ("provenance", text(&manual)), ("record", text(name))]);
        assert!(matches!(a.press(RECORD_ROW, args).status, Status::Completed(_)));
    };
    keep(&mut a, "draft"); // 3
    a.commit(json::object([("draft", json::object([("record", text("draft"))]))])); // 4
                                                                                    // Not the letters of a run's word, which would stay the script's.
    a.commit(draft_args(&json::parse(br#"[{"kind": "word", "moves": [5, 7, 9]}]"#).unwrap())); // 5
    let row =
        |origin: &str, assistance: &str, note: &str| ["operation.execute", origin, assistance, note].map(str::to_owned);
    let source = |module: &str| format!("script source sha256 {}", c600_digest::sha256_hex(module.as_bytes()));
    let mut expected = vec![
        row("script", "program (own)", &source("first")),
        row("script", "program (own)", &source("second")),
        row("hand", "manual", ""),
        row("hand", "unknown", ""),
    ];
    assert_eq!(exported(&mut a, &files), expected);
    let part = |a: &mut Fixture, entry: i64, keep: i64| {
        let receipt =
            a.press(PARTIAL_UNDO_ROW, json::object([("entry", Value::Int(entry)), ("move", Value::Int(keep))]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    };
    let back = |whole: &[String; 4]| {
        let mut part = whole.clone();
        part[0] = PARTIAL_UNDO_ROW.to_owned();
        part
    };
    // Twice inside the word that no block names, over an undo and a redo and a kept record.
    part(&mut a, 5, 2); // 6
    a.step(Direction::Undo); // 7
    a.step(Direction::Redo); // 8
    keep(&mut a, "other"); // 9
    part(&mut a, 5, 1); // 10
    expected.extend([back(&expected[3]), back(&expected[3])]);
    a.commit_run(FIRST, &first); // 11
    part(&mut a, 11, 1); // 12
    expected.push(expected[0].clone());
    expected.push(back(&expected[0]));
    a.commit(json::object([("draft", json::object([("record", text("draft"))]))])); // 13
    part(&mut a, 13, 1); // 14
    expected.push(expected[2].clone());
    expected.push(back(&expected[2]));
    assert_eq!(exported(&mut a, &files), expected);

    let mut b = session(&MemDisk::new(), true, &[], &files);
    b.job(LOG_CHECK_ROW, json::object([("file", text(LOG_FILE))]));
    let sha = c600_digest::sha256_hex(&files.get(LOG_FILE).unwrap());
    let checked = json::object([("file", text(LOG_FILE)), ("sha256", text(&sha))]);
    let receipt = b.press(LOG_IMPORT_ROW, json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    let taken = [LOG_IMPORT_ROW, "import", "unknown", ""].map(str::to_owned);
    part(&mut b, 1, 1); // 2
    assert_eq!(exported(&mut b, &files), [taken.clone(), back(&taken)]);
}

/// Never: an exported log, or a session that opens again, says of a way of the program's table that the solver wrote it.
/// The log names the way beside the commit and beside a step back inside its word, and calls none of them manual.
#[test]
fn a_way_of_the_table_is_named_in_an_exported_log_and_after_a_restart() {
    let (disk, files) = (MemDisk::new(), MemFiles::new());
    let mut f = session(&disk, true, &[], &files);
    for (row, args) in common::a_way_around_core(f.layer.availability("orbit.switch").is_ok()) {
        let status = f.press(row, args).status;
        assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
    }
    f.commit(json::object([("draft", c600_command::solving::draft_ref())]));
    let order = f.layer.store().history_reader().history().unwrap().transactions.last().unwrap().order;
    let args = json::object([("entry", Value::Int(order as i64)), ("move", Value::Int(3))]);
    assert!(matches!(f.press(PARTIAL_UNDO_ROW, args).status, Status::Committed(_)));
    let note = "way from the program's table: orbit 33, position 7914, node 100";
    let expected = ["operation.execute", PARTIAL_UNDO_ROW].map(|row| [row, "hand", "unknown", note].map(str::to_owned));
    assert_eq!(exported(&mut f, &files), expected);
    let noted = |f: &mut Fixture| {
        let request =
            [("at", Value::Null), ("before", Value::Null), ("history", text("moves")), ("limit", Value::Int(2))];
        let page = f.layer.history_page(&json::object(request)).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap().to_vec();
        entries.iter().map(|entry| entry.get("origin").unwrap().canonical()).collect::<Vec<_>>()
    };
    let live = noted(&mut f);
    assert!(live.iter().all(|origin| origin.contains(r#""from":{"kind":"typed"},"kind":"way","ways":[{"#)), "{live:?}");
    drop(f);
    disk.end_holder();
    let mut open = session(&disk, false, &[], &files);
    assert_eq!(noted(&mut open), live);
    assert_eq!(exported(&mut open, &files), expected);
}

/// An export of the session leaves its commits' origins alone. A `.c600log` has no place for a provenance block, so
/// the commit of an import reads `unknown` in the session that takes it, never `own` (BND.21), across its undo, its
/// redo and a reopen.
#[test]
fn an_imported_log_brings_no_origin_with_it() {
    let files = MemFiles::new();
    let mut a = session(&MemDisk::new(), true, &[], &files);
    a.commit_run(FIRST, &tool("first", &[]));
    let rows = origins(&a.history());
    a.job(
        LOG_EXPORT_ROW,
        json::object([
            ("destination", text(LOG_FILE)),
            ("format", text(LogFormat::Log.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
    );
    assert_eq!((origins(&a.history()), a.authors()), (rows, vec![("own".to_owned(), 1)]));

    let disk = MemDisk::new();
    let mut b = session(&disk, true, &[], &files);
    b.job(LOG_CHECK_ROW, json::object([("file", text(LOG_FILE))]));
    let sha = c600_digest::sha256_hex(&files.get(LOG_FILE).unwrap());
    let checked = json::object([("file", text(LOG_FILE)), ("sha256", text(&sha))]);
    let receipt = b.press(LOG_IMPORT_ROW, json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    assert_eq!(b.layer.snapshot().digest(), a.layer.snapshot().digest(), "the exported state");
    assert_eq!(b.authors(), [("unknown".to_owned(), 1)]);
    b.step(Direction::Undo);
    b.step(Direction::Redo);
    let (rows, summary) = (origins(&b.history()), b.summary());
    assert_eq!(
        rows.iter().map(|(_, commit, block)| (*commit, block.is_some())).collect::<Vec<_>>(),
        [(true, false), (false, false), (false, false)]
    );
    drop(b);
    disk.end_holder();
    let again = session(&disk, false, &[], &files);
    assert_eq!((origins(&again.history()), again.summary()), (rows, summary));
}
