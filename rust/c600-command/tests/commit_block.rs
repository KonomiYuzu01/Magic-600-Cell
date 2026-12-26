//! A word's commit keeps the word's own provenance block in the journal (BND.35, PS1.16, PS1.32; draft), so that the
//! assistance summary of a reopened session is the one of the session that wrote it, event by event. Headless, on the
//! in-memory store, with `c600-run`'s FP.17 blocks and the boundary's own admission as the host's reader;
//! `c600-session/tests/commit_block.rs` runs the journal file, an export and an import.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use c600_command::assistance::{journal_rows, summary_under, ADMITTED_CLASS, SOLVER_PICK};
use c600_command::macros::literal_digest;
use c600_command::{
    code, draft_args, solving, Alphabet, CommandLayer, Direction, Error, HeadlessFrames, History, Kind, MemoryRecorder,
    MemoryStore, Origin, Overlay, PreviewState, Provenance, Receipt, Reopen, RunWord, Secret, Shell, Status, Table,
    Transaction, TransactionKind, MACRO_ADD_ROW, MACRO_SAVE_ROW, ONE_KEY_ROW, PARTIAL_UNDO_ROW, POLICY_ROW,
    RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_run::boundary::{admit_preview_under, BoundaryPolicy, Pins, Store};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const SECRET: [u8; 32] = [7; 32];
/// Two tools' rows.
const FIRST: &str = "tool.first.go";
const SECOND: &str = "tool.second.again";
/// The document that the host names with every run.
const DOCUMENT: &str = "mine.6cs";
/// The word that every commit here applies.
const WORD: [i64; 2] = [1, 3];
/// FP.9's `record_decoded`, the size of a record's value and so of its block.
const RECORD_BYTES: usize = 67_108_864;

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
        Arc::new(Kernel::load(&assets).unwrap_or_else(|e| panic!("the model in assets/ does not load: {e}")))
    }))
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word() -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {WORD:?}}}]"#).as_bytes()).unwrap()
}

// ----- blocks -----

fn contract() -> Pin {
    Pin::of("fixture-1", b"p3 fixture capability contract 1\n")
}

fn producer(module: &str, entry: &str, author: Author) -> Producer {
    let module = sha256(module.as_bytes());
    Producer { contract: contract(), checker: None, author, module, entry: entry.into(), profile: Profile::Solving }
}

fn canonical(block: &Json) -> String {
    String::from_utf8(provenance::canonical(block)).expect("a canonical block is UTF-8")
}

/// The block of a tool's word that took in the words with `parts`.
fn tool(producer: &Producer, parts: &[&str]) -> String {
    let parts: Vec<[u8; 32]> = parts.iter().map(|part| sha256(part.as_bytes())).collect();
    canonical(&provenance::program(producer, false, &parts))
}

fn manual() -> String {
    canonical(&provenance::manual(&contract()))
}

/// The block of a word that the solver picked from the list with the block `list` (BND.23, FP.38), whose pick record
/// `reader` keeps.
fn picked(reader: &Reader, producer: &Producer, list: &str) -> String {
    let content = |digest: [u8; 32]| provenance::digest_ref("content", &digest);
    let chosen = content(sha256(b"[1,3]\n"));
    let null = || Json::Null;
    let identity = Json::object([
        ("puzzle", Json::text("full")),
        ("model_id", Json::text(&kernel().identity().model_id)),
        ("menu_id", null()),
        ("menu_order", null()),
        ("contract_rev", null()),
    ]);
    let payload = Json::object([
        ("list", content(provenance::list_identity(producer))),
        ("fixed", Json::Bool(false)),
        ("options", content(sha256(b"[[1,3]]\n"))),
        ("chosen", chosen.clone()),
        ("target", Json::text("t")),
    ]);
    let form = |content: [(&'static str, Json); 1]| {
        let [(key, value)] = content;
        Json::object([("format", Json::text("c600-pick")), ("version", Json::Int(1)), (key, value)])
    };
    let Json::Object(mut record) = form([("payload", payload)]) else { unreachable!() };
    record.extend([("identity".to_owned(), identity), ("provenance".to_owned(), null())]);
    let kept = reader.held.lock().unwrap().keep_pick(&provenance::canonical(&Json::Object(record)));
    let Json::Object(mut block) = provenance::manual(&contract()) else { unreachable!() };
    block.insert("parts".into(), Json::List(vec![content(sha256(list.as_bytes()))]));
    let pick = Json::object([("record", form([("content", content(kept))])), ("chosen", chosen)]);
    block.insert("pick".into(), pick);
    canonical(&Json::Object(block))
}

/// The host's reader: `check` reads FP.17's form, and `admit` is the boundary's admission, for the author classes that
/// policy table version 1 admits, over the blocks that it holds and those that the session keeps. Once `revoked`, its
/// check refuses every block.
#[derive(Clone, Default)]
struct Reader {
    held: Arc<Mutex<Store>>,
    revoked: Arc<AtomicBool>,
}

fn admitted() -> BTreeSet<String> {
    ["own", "forked_built_in"].map(str::to_owned).into()
}

impl Reader {
    fn holding(blocks: &[&str]) -> Reader {
        let reader = Reader::default();
        blocks.iter().for_each(|block| _ = reader.held.lock().unwrap().keep(block.as_bytes()));
        reader
    }
}

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        let refused = |why| Err(Error::new(code::PROVENANCE_INCOMPATIBLE, why));
        match provenance::read(block) {
            Ok(_) if self.revoked.load(Ordering::SeqCst) => refused("the test reader refuses the block now"),
            Ok(_) => Ok(()),
            Err(why) => refused(why),
        }
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let held = self.held.lock().unwrap();
        let (mut found, mut pending) = (Vec::new(), vec![block.to_vec()]);
        while let Some(block) = pending.pop() {
            for part in provenance::read(&block).map(|read| provenance::field::parts(&read)).unwrap_or_default() {
                let part = held.blocks.get(&part).expect("the reader holds every part");
                found.push(String::from_utf8(part.clone()).unwrap());
                pending.push(part.clone());
            }
        }
        found
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = self.held.lock().unwrap().clone();
        kept.values().for_each(|block| _ = store.keep(block.as_bytes()));
        let policy = BoundaryPolicy {
            identity: "the test's policy".into(),
            admitted: admitted(),
            withheld: BTreeSet::new(),
            state_independent_rows: BTreeSet::new(),
            admitted_rows: BTreeSet::new(),
            fixed_lists: BTreeSet::new(),
            fixed_object_sets: BTreeSet::new(),
        };
        admit_preview_under(block, &store, &Pins { contracts: vec![contract()], checkers: Vec::new() }, &policy)
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }

    /// The solver's own word over `parts`, as the host's reader assembles it.
    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        assert_eq!((target, source), ("draft", None));
        let digests: Vec<[u8; 32]> = parts.iter().map(|part| self.held.lock().unwrap().keep(part.as_bytes())).collect();
        let Json::Object(mut block) = provenance::manual(&contract()) else { unreachable!() };
        let parts = digests.iter().map(|digest| provenance::digest_ref("content", digest)).collect();
        block.insert("parts".into(), Json::List(parts));
        Ok(canonical(&Json::Object(block)))
    }
}

/// A reader that accepts every text.
struct Lax;

impl Provenance for Lax {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

// ----- the session -----

struct F {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn equip(mut layer: CommandLayer, reader: Box<dyn Provenance>, prefix: &str) -> F {
    layer.set_provenance(reader);
    for row in [FIRST, SECOND] {
        layer.register_overlay(row, Kind::Query, &[], Overlay { module: "m".into(), entry: row.into() }).unwrap();
    }
    layer.set_settle(Duration::ZERO);
    F { layer, shell: Shell::new(Secret::fixed(SECRET), prefix), frames: HeadlessFrames::new() }
}

fn fixture(reader: Box<dyn Provenance>) -> F {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    equip(CommandLayer::new(k, table, Secret::fixed(SECRET), store, "s1", start, protected), reader, "live")
}

/// The session of `log` after `store`'s genesis, reopened with a reader that holds nothing.
fn reopened(store: &MemoryStore, log: Vec<Transaction>) -> F {
    let store = MemoryStore { log, ..store.clone() };
    let layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    equip(layer, Box::new(Reader::default()), "reopened")
}

fn committed(receipt: &Receipt) {
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
}

impl F {
    fn invoke(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Shows the pending preview and presses its commit.
    fn execute(&mut self) -> Receipt {
        let id = self.layer.preview().expect("a pending preview").id;
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.invoke("operation.execute", json::object([("preview", Value::Int(id as i64))]))
    }

    /// A run of `row` gives the word with `block`, which becomes the pending preview.
    fn run(&mut self, row: &str, block: &str) {
        let receipt = self.invoke(row, json::object([]));
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        let job = self.layer.take_program_job().expect("the row's job");
        let word = RunWord {
            command: job.command.clone(),
            revision: job.revision.clone(),
            profile: self.layer.profile(),
            letters: WORD.to_vec(),
            block: block.to_owned(),
            document: Some(DOCUMENT.to_owned()),
        };
        self.layer.finish_run(job.job, Value::Null, word).expect("the job runs").preview.expect("a preview");
    }

    /// Previews `draft`, which must be admitted.
    fn preview(&mut self, draft: Value) {
        let receipt = self.invoke("operation.preview", draft);
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        assert_eq!(self.layer.run_jobs(), 1);
    }

    /// Keeps the word in record `name` with `block`.
    fn keep(&mut self, name: &str, block: &str) {
        let letters = Value::Array(WORD.map(Value::Int).to_vec());
        let args = json::object([("payload", letters), ("provenance", text(block)), ("record", text(name))]);
        let receipt = self.invoke(RECORD_ROW, args);
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }

    fn one_key(&mut self, name: &str) -> Receipt {
        self.invoke(ONE_KEY_ROW, record(name))
    }

    fn step(&mut self, direction: Direction) {
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        committed(&self.invoke(row, json::object([("hint", hint.to_json())])));
    }

    fn log(&self) -> &[Transaction] {
        &self.layer.store().log
    }

    /// The commit written last.
    fn last(&self) -> &Transaction {
        let last = self.log().last().expect("a durable action");
        assert_eq!(last.kind, TransactionKind::Commit);
        last
    }

    fn history(&self) -> History {
        self.layer.store().clone().history().unwrap()
    }

    /// The summary of the whole session, from what its store holds and its layer keeps.
    fn summary(&self) -> Vec<u8> {
        let History { genesis, transactions, .. } = self.history();
        let rows = journal_rows(&transactions);
        summary_under(&genesis.session, genesis.epoch, &rows, &[], "policy", &admitted(), self.layer.blocks())
    }

    /// The summary's commits: author, producer, classes, declassifiers and count.
    fn commits(&self) -> Vec<(String, String, Vec<String>, Vec<String>, i64)> {
        let summary = json::parse(&self.summary()).unwrap();
        let of = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).unwrap().to_owned();
        let list = |row: &Value, key: &str| {
            row.get(key).and_then(Value::as_array).unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
        };
        let rows = summary.get("commits").and_then(Value::as_array).unwrap().iter();
        rows.map(|row| {
            let count = row.get("count").and_then(Value::as_i64).unwrap();
            (of(row, "author"), of(row, "producer"), list(row, "classes"), list(row, "declassifiers"), count)
        })
        .collect()
    }
}

impl F {
    /// Entry `order` of the moves as the history's page lists it, with the page's reading.
    fn entry(&self, order: u64) -> (Value, Value) {
        let request =
            [("at", Value::Null), ("before", Value::Null), ("history", text("moves")), ("limit", Value::Int(200))];
        let page = self.layer.history_page(&json::object(request)).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap();
        let entry = entries.iter().find(|entry| entry.get("entry") == Some(&Value::Int(order as i64)));
        (entry.expect("a listed entry").clone(), page.get("reading").unwrap().clone())
    }

    /// Presses the entry's own preview and presents nothing: the word is handed out again as an inline draft.
    fn again(&mut self, order: u64) {
        let (_, at) = self.entry(order);
        let request =
            [("action", text("preview")), ("at", at), ("entry", Value::Int(order as i64)), ("history", text("moves"))];
        let action = self.layer.history_action(&json::object(request)).unwrap();
        self.preview(action.get("args").expect("a press").clone());
    }
}

/// The program that `block` names, by the digest of its source.
fn source(block: &str) -> Option<String> {
    let block = json::parse(block.as_bytes()).unwrap();
    Some(block.get("producer")?.get("module")?.get("sha256")?.as_str()?.to_owned())
}

fn record(name: &str) -> Value {
    json::object([("draft", json::object([("record", text(name))]))])
}

/// The rows of a history: the event, whether it commits a word, and the word's block.
fn origins(history: &History) -> Vec<(String, bool, Option<String>)> {
    let own = |block: &[u8]| String::from_utf8(block.to_vec()).unwrap();
    journal_rows(&history.transactions).iter().map(|r| (r.event.to_owned(), r.commit, r.block.map(own))).collect()
}

/// `transaction`'s journal form with `field` set to `value`, or left out.
fn with(transaction: &Transaction, field: &str, value: Option<Value>) -> Value {
    let Value::Object(mut fields) = transaction.to_json() else { panic!("a transaction is an object") };
    match value {
        Some(value) => fields.insert(field.to_owned(), value),
        None => fields.remove(field),
    };
    Value::Object(fields)
}

// ----- the tests -----

/// The same word six times from the same state: as a recipe that the solver types before any run gave the word, from two
/// tools whose names differ, from a draft with a typed word's block, by the one-key press on a kept macro, and picked from
/// a tool's list.
/// The commits are equal but for their events and blocks. A reopened session with a reader that holds nothing reads
/// event by event the same origins and gives the same summary, whatever epoch it opened in. An undo and a redo name no
/// block and leave the commit's as it is.
#[test]
fn equal_words_keep_their_own_origins_across_a_reopen() {
    let (one, two) = (producer("first", "go", Author::Own), producer("second", "again", Author::Own));
    let (first, second) = (tool(&one, &[]), tool(&two, &[]));
    let reader = Reader::holding(&[&second]);
    let picked = picked(&reader, &two, &second);
    let mut f = fixture(Box::new(reader));

    let mut expected = Vec::new();
    f.preview(draft_args(&word()));
    committed(&f.execute());
    f.step(Direction::Undo);
    expected.extend([(true, None), (false, None)]);
    f.run(FIRST, &first);
    committed(&f.execute());
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    f.step(Direction::Undo);
    expected.extend([(true, Some(&first)), (false, None), (false, None), (false, None)]);
    f.run(SECOND, &second);
    committed(&f.execute());
    f.step(Direction::Undo);
    expected.extend([(true, Some(&second)), (false, None)]);
    let manual = manual();
    f.keep("draft", &manual);
    f.preview(record("draft"));
    committed(&f.execute());
    f.step(Direction::Undo);
    expected.extend([(false, None), (true, Some(&manual)), (false, None)]);
    committed(&f.one_key("draft"));
    f.step(Direction::Undo);
    expected.extend([(true, Some(&manual)), (false, None)]);
    f.keep("picked", &picked);
    f.preview(record("picked"));
    committed(&f.execute());
    expected.extend([(false, None), (true, Some(&picked))]);

    let events = |rows: Vec<(bool, Option<&String>)>| {
        let row =
            |(i, (commit, block)): (usize, (bool, Option<&String>))| (format!("e{}", i + 1), commit, block.cloned());
        rows.into_iter().enumerate().map(row).collect::<Vec<_>>()
    };
    let live = f.history();
    assert_eq!(origins(&live), events(expected));
    let words: BTreeSet<_> = live
        .transactions
        .iter()
        .filter(|t| t.commits_word())
        .collect::<Vec<_>>()
        .into_iter()
        .map(|t| (t.literal.clone(), t.pre.clone(), t.post.clone(), t.recipe.canonical()))
        .collect();
    assert_eq!(words.len(), 1, "one word, from one state");

    let s = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<String>>();
    let row = |author: &str, producer: &str, classes: &[&str], uses: &[&str], count| {
        (author.to_owned(), producer.to_owned(), s(classes), s(uses), count)
    };
    let mut commits = vec![
        row("none", "none", &[], &[], 9),
        row("own", "manual", &["own"], &[], 2),
        row("own", "manual", &["own"], &[ADMITTED_CLASS, SOLVER_PICK], 1),
        row("own", "program", &["own"], &[ADMITTED_CLASS], 2),
        row("unknown", "unknown", &["unknown"], &["unknown"], 1),
    ];
    let mut read = f.commits();
    (commits.sort(), read.sort());
    assert_eq!(read, commits);

    let mut again = reopened(f.layer.store(), f.log().to_vec());
    assert_eq!(again.layer.recovery(), None);
    assert_ne!(again.layer.revision().epoch, f.layer.revision().epoch, "a reopen draws an epoch");
    assert_eq!(origins(&again.history()), origins(&live));
    assert_eq!(again.summary(), f.summary(), "the same bytes");
    // The reopened session goes on, and the older commits stay as they are.
    again.step(Direction::Undo);
    again.run(FIRST, &first);
    committed(&again.execute());
    assert_eq!(again.last().block.as_ref(), Some(&first));
    assert_eq!(origins(&again.history())[..live.transactions.len()], origins(&live));
}

/// A script's word has one origin. The preview, the note beside the journal and the history's entry name its document and
/// its source, and the source is the program of the one block that the committed row has. A resumed session reads the same,
/// and one whose notes are lost still knows the program from the journal; only the document's name is gone. A step back, a
/// part of the word, the turns of a partial undo and the word handed out again stay the script's, with its block.
#[test]
fn a_scripts_word_has_one_origin_live_and_after_a_resume() {
    let block = tool(&producer("first", "go", Author::Own), &[]);
    let script = |document: Option<&str>| {
        let source = source(&block);
        assert_eq!(source.as_deref(), Some(&*sha256_hex(b"first")));
        Origin::Script { document: document.map(str::to_owned), source }
    };
    let whole = script(Some(DOCUMENT));
    let noted = |f: &F, order: u64| f.layer.store().notes[&order].origin.clone();
    let listed = |f: &F, order: u64| f.entry(order).0.get("origin").unwrap().canonical();

    let mut f = fixture(Box::new(Reader::default()));
    f.run(FIRST, &block);
    let shown = f.layer.preview().unwrap();
    assert_eq!((shown.origin.as_ref(), shown.block.as_ref()), (Some(&whole), Some(&block)));
    let label = shown.source.as_ref().and_then(|label| label.get("program")?.get("module")).and_then(Value::as_str);
    assert_eq!(label, source(&block).as_deref(), "the label names the same program");
    committed(&f.execute()); // 1
    assert_eq!((noted(&f, 1), f.last().block.as_ref()), (Some(whole.clone()), Some(&block)));
    assert_eq!(listed(&f, 1), whole.to_json().canonical());

    let mut resumed = reopened(f.layer.store(), f.log().to_vec());
    assert_eq!(listed(&resumed, 1), whole.to_json().canonical(), "after a resume");
    let mut store = f.layer.store().clone();
    store.notes.clear();
    let bare = reopened(&store, f.log().to_vec());
    assert_eq!(listed(&bare, 1), script(None).to_json().canonical(), "the journal alone names the program");

    // Handed out again after the resume, the word is not the solver's: it has the program's label and block.
    resumed.again(1);
    let shown = resumed.layer.preview().unwrap();
    assert_eq!((shown.origin.as_ref(), shown.block.as_ref()), (Some(&whole), Some(&block)));
    assert!(shown.source.is_some(), "the preview names its source");
    // A part of it is the script's too, and its commit has the block.
    let part = [("first", Value::Int(1)), ("preview", Value::Int(shown.id as i64))];
    resumed.preview(json::object([("draft", json::object([("part", json::object(part))]))]));
    let shown = resumed.layer.preview().unwrap();
    assert_eq!((shown.origin.clone(), shown.block.as_ref()), (Some(whole.clone().part(1, 2)), Some(&block)));
    committed(&resumed.execute()); // 2
    assert_eq!((noted(&resumed, 2), resumed.last().block.as_ref()), (Some(whole.clone().part(1, 2)), Some(&block)));
    resumed.step(Direction::Undo); // 3
    assert_eq!(noted(&resumed, 3), Some(whole.clone().part(1, 2)));
    // The turns that a partial undo made are the word's own, stepped back, so handed out they have its block too.
    let cut = json::object([("entry", Value::Int(1)), ("move", Value::Int(1))]);
    committed(&resumed.invoke(PARTIAL_UNDO_ROW, cut)); // 4
    resumed.again(4);
    let shown = resumed.layer.preview().unwrap();
    assert_eq!((shown.origin.as_ref(), shown.block.as_ref()), (Some(&whole), Some(&block)));
    // The same letters typed in a session that handed nothing out are the solver's.
    let mut typed = fixture(Box::new(Reader::default()));
    typed.preview(draft_args(&word()));
    let shown = typed.layer.preview().unwrap();
    assert_eq!((shown.origin.as_ref(), shown.block.as_ref()), (Some(&Origin::Typed), None));
}

/// A playback that proposes a script's word again gives a preview and a commit of the script's, not a word of the solver's
/// own (EV4.18). The recorded step has the word's block, and the draft has only its letters.
#[test]
fn a_scripts_word_that_a_playback_proposed_stays_the_scripts() {
    let block = tool(&producer("first", "go", Author::Own), &[]);
    let mut f = fixture(Box::new(Reader::default()));
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.invoke(RECORDING_START_ROW, json::object([("name", text("tape"))]));
    f.run(FIRST, &block);
    committed(&f.execute());
    f.invoke(RECORDING_STOP_ROW, json::object([("recording", text("tape"))]));
    let commits = f.log().iter().filter(|t| t.commits_word()).count();
    assert_eq!(commits, 1);
    f.invoke(RECORDING_PLAY_ROW, json::object([("recording", text("tape"))]));
    f.layer.run_jobs();
    // The tool's own step waits for the solver. This run of it gives no word.
    f.shell.step(&mut f.layer, "tape", false).unwrap();
    let job = f.layer.take_program_job().expect("the tool's job");
    f.layer.finish_program_job(job.job, Ok(Value::Null)).expect("reported");
    f.layer.run_jobs();
    let fresh = f.shell.step_preview(&mut f.layer, "tape").unwrap();
    let Status::Running(id) = fresh.status else { panic!("{:?}", fresh.status) };
    f.layer.run_jobs();
    let shown = f.layer.preview().unwrap();
    let origin = Origin::Script { document: Some(DOCUMENT.to_owned()), source: source(&block) };
    assert_eq!((shown.id, shown.origin.as_ref(), shown.block.as_ref()), (id, Some(&origin), Some(&block)));
    f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    committed(&f.shell.step(&mut f.layer, "tape", false).unwrap());
    assert_eq!((f.last().block.as_ref(), f.log().len()), (Some(&block), 2));
    assert_eq!(f.layer.store().notes[&2].origin.as_ref(), Some(&origin));
}

/// A journal written before commits kept their blocks reads and replays as before, one-key commits included. Its words
/// read `unknown`, never `own` (BND.21).
#[test]
fn an_older_journal_reads_and_its_words_read_unknown() {
    let first = tool(&producer("first", "go", Author::Own), &[]);
    let mut f = fixture(Box::new(Reader::default()));
    f.run(FIRST, &first);
    committed(&f.execute());
    f.keep("draft", &manual());
    committed(&f.one_key("draft"));
    f.step(Direction::Undo);
    let older: Vec<Transaction> = f
        .log()
        .iter()
        .map(|t| Transaction::from_json(&with(t, "block", None)).expect("a transaction without the field reads"))
        .collect();
    assert!(older.iter().all(|t| t.block.is_none()) && f.log().iter().filter(|t| t.block.is_some()).count() == 2);
    let old = reopened(f.layer.store(), older);
    assert_eq!((old.layer.recovery(), &old.layer.revision().digest), (None, &f.layer.revision().digest));
    let authors: Vec<(String, i64)> = old.commits().into_iter().map(|(author, .., count)| (author, count)).collect();
    assert_eq!(authors, [("none".to_owned(), 2), ("unknown".to_owned(), 2)]);
}

/// The host's reader checks the block again before the commit is staged (PS1.16). A block that it refuses then refuses
/// the commit of a run's word, of a record's and of the one-key press, and so does a text that the journal would not
/// read back: nothing is written, and the preview stays for the solver to see.
#[test]
fn a_block_that_the_reader_refuses_refuses_the_commit() {
    let refuses = |f: &mut F, press: &dyn Fn(&mut F) -> Receipt| {
        let before = (f.log().len(), f.layer.revision().clone(), f.layer.records().clone(), f.layer.blocks().clone());
        let receipt = press(f);
        assert_eq!(receipt.status.code(), Some(code::PROVENANCE_INCOMPATIBLE), "{:?}", receipt.status);
        let after = (f.log().len(), f.layer.revision().clone(), f.layer.records().clone(), f.layer.blocks().clone());
        assert_eq!(after, before, "a refused commit wrote something");
        assert!(f.layer.preview().is_some(), "the preview stays");
    };
    let reader = Reader::default();
    let mut f = fixture(Box::new(reader.clone()));
    f.keep("draft", &manual());
    f.run(FIRST, &tool(&producer("first", "go", Author::Own), &[]));
    reader.revoked.store(true, Ordering::SeqCst);
    refuses(&mut f, &|f| f.execute());
    assert_eq!(f.layer.preview().map(|p| p.state), Some(PreviewState::Presented));
    refuses(&mut f, &|f| f.one_key("draft"));
    f.preview(record("draft"));
    refuses(&mut f, &|f| f.execute());
    reader.revoked.store(false, Ordering::SeqCst);
    committed(&f.execute());

    let mut f = fixture(Box::new(Lax));
    f.keep("draft", "a text that is no block");
    refuses(&mut f, &|f| f.one_key("draft"));
    f.run(FIRST, "{}");
    refuses(&mut f, &|f| f.execute());
}

/// A commit keeps the part blocks that its word's block names, recursively, and that no action of the session keeps
/// yet, so the summary of a reopened session reads their classes with a reader that holds nothing. A part that is not
/// kept reads `unknown` (BND.85).
#[test]
fn a_commit_keeps_the_parts_that_the_session_does_not_keep_yet() {
    let inner = tool(&producer("inner", "go", Author::ForkedBuiltIn), &[]);
    let list = tool(&producer("list", "go", Author::Own), &[&inner]);
    let block = tool(&producer("first", "go", Author::Own), &[&list]);
    let mut f = fixture(Box::new(Reader::holding(&[&inner, &list])));
    f.run(FIRST, &block);
    committed(&f.execute());
    let by_digest: BTreeMap<String, String> =
        [&inner, &list].map(|part| (sha256_hex(part.as_bytes()), part.clone())).into();
    assert_eq!(f.last().blocks, by_digest.values().cloned().collect::<Vec<_>>());
    assert_eq!(f.layer.blocks(), &by_digest);
    let with_parts = f.last().clone();
    // The session keeps them now: neither a record nor a second commit journals them again.
    f.keep("draft", &block);
    f.preview(record("draft"));
    committed(&f.execute());
    assert_eq!((f.last().block.as_ref(), f.last().blocks.is_empty()), (Some(&block), true));

    let classes = |f: &F| f.commits().into_iter().find(|(author, ..)| author == "own").expect("the words").2;
    let again = reopened(f.layer.store(), f.log().to_vec());
    assert_eq!((again.layer.recovery(), again.summary()), (None, f.summary()));
    assert_eq!(classes(&again), ["forked_built_in", "own"]);

    let bare = Transaction::from_json(&with(&with_parts, "blocks", None)).expect("a commit needs no part block");
    assert_eq!(classes(&reopened(f.layer.store(), vec![bare])), ["own", "unknown"]);
}

/// A one-key commit's block is that of a record which the solver kept with the word, as the live press writes it: a
/// journal that gives it another origin was never admitted.
#[test]
fn a_one_key_commit_replays_only_with_its_records_block() {
    let mut f = fixture(Box::new(Reader::default()));
    f.keep("draft", &manual());
    committed(&f.one_key("draft"));
    let mut log = f.log().to_vec();
    assert_eq!(reopened(f.layer.store(), log.clone()).layer.recovery(), None);
    log[1].block = Some(tool(&producer("first", "go", Author::BuiltIn), &[]));
    let other = reopened(f.layer.store(), log);
    assert_eq!(other.layer.recovery().map(|error| error.code), Some(code::UNADMITTED_JOURNAL_ACTION));
}

/// The journal form (draft; KN5.23): `block` round-trips on a word's commit. An empty text, one that is not FP.5's
/// canonical JSON object and one that is larger than a record's value do not read, and neither does a `block` on any
/// other action, nor `blocks` on a commit that names no block, so the history stops there. `twist_apply.rs` and
/// `jumble_word_commit.rs` have the cases of a live twist and of a menu word.
#[test]
fn the_journal_reads_a_commits_block_strictly() {
    let list = tool(&producer("list", "go", Author::Own), &[]);
    let block = tool(&producer("first", "go", Author::Own), &[&list]);
    let mut f = fixture(Box::new(Reader::holding(&[&list])));
    f.run(FIRST, &block);
    committed(&f.execute());
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    f.keep("draft", &manual());
    let policy = json::object([("confirm", Value::Bool(true)), ("policy", text("strict"))]);
    assert!(matches!(f.invoke(POLICY_ROW, policy).status, Status::Completed(_)));
    let log = f.log().to_vec();
    for transaction in &log {
        assert_eq!(Transaction::from_json(&transaction.to_json()).as_ref(), Some(transaction));
    }
    let commit = &log[0];
    assert_eq!((commit.to_json().get("block"), commit.blocks.len()), (Some(&text(&block)), 1));

    let bare =
        Transaction::from_json(&with(&Transaction { blocks: Vec::new(), ..commit.clone() }, "block", None)).unwrap();
    let reads = |given: Value| Transaction::from_json(&with(&bare, "block", Some(given))).is_some();
    for good in ["{}\n", "{\"a\":\"\u{e9}\u{7f}/\\u0001\"}\n", "{\"a\":[-9007199254740991,true,null],\"b\":{}}\n"] {
        assert!(reads(text(good)), "{good:?}");
    }
    for bad in [
        "",
        "\n",
        "{}",
        "{}\n\n",
        " {}\n",
        "{ }\n",
        "{\"b\":1,\"a\":1}\n",
        "{\"a\":1,\"a\":1}\n",
        "{\"a\":\"\\u00e9\"}\n",
        "{\"a\":\"\\/\"}\n",
        "{\"a\":1.0}\n",
        "{\"a\":1e3}\n",
        "{\"a\":-0}\n",
        "{\"a\":9007199254740992}\n",
        "[]\n",
        "\"{}\"\n",
        "null\n",
        "block",
    ] {
        assert!(!reads(text(bad)), "{bad:?}");
    }
    assert!(!reads(Value::Null) && !reads(Value::Int(1)) && !reads(json::object([])), "a block is a text");
    let sized = |bytes: usize| text(&format!("{{\"a\":\"{}\"}}\n", "x".repeat(bytes - "{\"a\":\"\"}\n".len())));
    assert!(reads(sized(RECORD_BYTES)) && !reads(sized(RECORD_BYTES + 1)));

    let names = [(1, "an undo"), (2, "a redo"), (3, "a record write"), (4, "a policy change")];
    for (at, what) in names {
        assert_eq!(Transaction::from_json(&with(&log[at], "block", Some(text(&block)))), None, "{what}");
        assert!(!log[at].commits_word(), "{what}");
    }
    for row in [PARTIAL_UNDO_ROW, "session.reset"] {
        let other = Transaction { row: row.to_owned(), ..bare.clone() };
        assert!(Transaction::from_json(&other.to_json()).is_some() && !other.commits_word(), "{row}");
        assert_eq!(Transaction::from_json(&with(&other, "block", Some(text(&block)))), None, "{row}");
    }
    assert_eq!(Transaction::from_json(&with(commit, "block", None)), None, "parts of no named block");
}

// ----- a run's word that comes back -----

/// How a word came back to the layer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// One word step, as the window previews what the solver typed.
    Typed,
    /// Two steps of one letter each, as a copied recipe may be written.
    Pasted,
    /// The one phase of the operation draft.
    Phase,
    /// A phase that holds the word in two parts.
    Parts,
}

/// The word of [`WORD`] in the form of `way`, as `operation.preview` takes it.
fn back(f: &mut F, way: Way) -> Value {
    let step = |moves: &[i64]| json::parse(format!(r#"{{"kind": "word", "moves": {moves:?}}}"#).as_bytes()).unwrap();
    let mut edit = |row: &str, key: &str, word: &str| {
        let word = json::object([("text", text(word))]);
        let receipt = f.invoke(row, json::object([("phase", text("Core")), (key, word)]));
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    };
    match way {
        Way::Typed => return draft_args(&word()),
        Way::Pasted => return draft_args(&Value::Array(WORD.map(|letter| step(&[letter])).to_vec())),
        Way::Phase => edit(solving::EDIT_ROW, "word", "word[+1, +3]"),
        Way::Parts => {
            edit(solving::EDIT_ROW, "word", "word[+1]");
            edit(MACRO_ADD_ROW, "macro", "word[+3]");
        }
    }
    json::object([("draft", solving::draft_ref())])
}

impl F {
    /// A run prints the word: an own tool's becomes the pending preview, which the solver ends, and an imported tool's is
    /// withheld and only shown.
    fn hands_out(&mut self, author: Author, block: &str) {
        if author == Author::Own {
            self.run(FIRST, block);
            let id = self.layer.preview().unwrap().id;
            let receipt = self.invoke("operation.preview.cancel", json::object([("preview", Value::Int(id as i64))]));
            assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
        } else {
            let literal = literal_digest(Alphabet::Full, &WORD);
            self.layer.run_handed_out(vec![literal], block, Some(DOCUMENT.to_owned()));
        }
        assert!(self.layer.preview().is_none());
    }

    /// Previews and commits `draft`, whose word must be the script's in the preview, the journal, the note and the
    /// assistance summary.
    fn stays(&mut self, draft: Value, author: Author, block: &str, what: &str) {
        let origin = Origin::Script { document: Some(DOCUMENT.to_owned()), source: source(block) };
        self.preview(draft);
        let shown = self.layer.preview().expect(what);
        assert_eq!(shown.origin.as_ref(), Some(&origin), "{what}");
        assert_eq!(shown.block.as_deref(), Some(block), "{what}");
        let label = shown.source.as_ref().and_then(|label| label.get("author")).and_then(Value::as_str);
        assert_eq!(label, Some(author.name()), "{what}: the preview's label");
        committed(&self.execute());
        assert_eq!(self.last().block.as_deref(), Some(block), "{what}: the journal");
        let order = self.last().order;
        assert_eq!(self.layer.store().notes[&order].origin.as_ref(), Some(&origin), "{what}: the note");
        assert_eq!(self.entry(order).0.get("origin"), Some(&origin.to_json()), "{what}: the history");
        let own = self.commits().into_iter().find(|(_, producer, ..)| producer == "program").expect(what);
        assert_eq!((own.0.as_str(), &own.2[..]), (author.name(), &[author.name().to_owned()][..]), "{what}");
    }
}

/// The program classes whose word the solver may see: an own tool's becomes a preview, an imported one's is withheld.
const AUTHORS: [Author; 2] = [Author::Own, Author::Imported];

/// Whoever types a word that a run handed out gets the script's origin, class and assistance, whether a preview was made of
/// it or not: typed, pasted in another form, as a phase or as the parts of one. A word of an imported tool is admitted,
/// since the solver types it, and is named as what it is.
#[test]
fn a_runs_word_that_comes_back_stays_the_scripts() {
    for author in AUTHORS {
        let block = tool(&producer("first", "go", author), &[]);
        for way in [Way::Typed, Way::Pasted, Way::Phase, Way::Parts] {
            let mut f = fixture(Box::new(Reader::default()));
            f.hands_out(author, &block);
            let draft = back(&mut f, way);
            f.stays(draft, author, &block, &format!("{author:?} {way:?}"));
            // After an undo the word on the list is the same.
            f.step(Direction::Undo);
            f.stays(draft_args(&word()), author, &block, &format!("{author:?} {way:?}, after an undo"));
            assert_eq!(reopened(f.layer.store(), f.log().to_vec()).layer.recovery(), None);
        }
    }
}

/// A worker computes the preview of a long word, and its origin is the one that the word had when the solver entered it:
/// a run's word keeps the run's block whoever hands it out meanwhile, and a word that the solver typed first stays typed.
#[test]
fn a_word_that_a_worker_computes_keeps_the_origin_that_it_was_entered_with() {
    let computed = |f: &mut F, meanwhile: &str| {
        let receipt = f.invoke("operation.preview", draft_args(&word()));
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        let job = f.layer.take_preview_job(1).expect("the preview goes to the worker");
        f.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &WORD)], meanwhile, None);
        let ended = f.layer.finish_preview_job(job.run()).expect("the preview's receipt");
        let Status::Completed(completion) = &ended.status else { panic!("{:?}", ended.status) };
        let shown = f.layer.preview().expect("the preview");
        let summary = sha256_hex(shown.summary().canonical().as_bytes());
        assert_eq!(completion.result.as_ref().map(|result| result.digest.as_str()), Some(&*summary));
        (shown.origin.clone(), shown.block.clone(), shown.source.clone())
    };
    let other = tool(&producer("second", "again", Author::Own), &[]);
    for author in AUTHORS {
        let block = tool(&producer("first", "go", author), &[]);
        let mut f = fixture(Box::new(Reader::default()));
        f.hands_out(author, &block);
        let (origin, kept, label) = computed(&mut f, &other);
        let script = Origin::Script { document: Some(DOCUMENT.to_owned()), source: source(&block) };
        assert_eq!((origin, kept.as_deref()), (Some(script), Some(&*block)), "{author:?}");
        let label = label.as_ref().and_then(|label| label.get("author")).and_then(Value::as_str);
        assert_eq!(label, Some(author.name()));
        committed(&f.execute());
        assert_eq!(f.last().block.as_deref(), Some(&*block), "{author:?}: the journal");
        assert_eq!(reopened(f.layer.store(), f.log().to_vec()).layer.recovery(), None);
    }
    let mut f = fixture(Box::new(Reader::default()));
    assert_eq!(computed(&mut f, &other), (Some(Origin::Typed), None, None));
    committed(&f.execute());
    assert_eq!(f.last().block, None);
}

/// The list stands after a restart of the session, for a word that no action of the journal names too. A word of a run
/// that the journal names is known without the list.
#[test]
fn a_runs_word_that_comes_back_after_a_restart_stays_the_scripts() {
    for author in AUTHORS {
        let block = tool(&producer("first", "go", author), &[]);
        for way in [Way::Typed, Way::Pasted, Way::Phase, Way::Parts] {
            let mut f = fixture(Box::new(Reader::default()));
            f.hands_out(author, &block);
            for _ in 0..2 {
                f = reopened(f.layer.store(), f.log().to_vec());
            }
            let draft = back(&mut f, way);
            f.stays(draft, author, &block, &format!("{author:?} {way:?}, after a restart"));
        }
        let mut f = fixture(Box::new(Reader::default()));
        f.hands_out(author, &block);
        f.stays(draft_args(&word()), author, &block, "live");
        f.step(Direction::Undo);
        let mut store = f.layer.store().clone();
        store.handed.clear();
        let mut f = reopened(&store, f.log().to_vec());
        f.stays(draft_args(&word()), author, &block, "from the journal alone");
    }
}

/// A macro of a run's word keeps the word's block (BND.32), whether it was saved from the letters or from a phase. A draft
/// of it is the macro's, labelled as the script's, and an imported tool's macro is refused as any kept word of that tool is
/// (BND.84), while the letters themselves can still be typed. The journal replays with it.
#[test]
fn a_macro_of_a_runs_word_keeps_the_scripts_block() {
    for author in AUTHORS {
        let block = tool(&producer("first", "go", author), &[]);
        for (from, way) in [("inline", None), ("phase", Some(Way::Phase)), ("parts", Some(Way::Parts))] {
            let what = format!("{author:?} {from}");
            let mut f = fixture(Box::new(Reader::default()));
            f.hands_out(author, &block);
            let saved = match way {
                None => json::object([("recipe", word())]),
                Some(way) => {
                    back(&mut f, way);
                    json::object([("record", text("solving/draft/core"))])
                }
            };
            let args = [("confirm", Value::Bool(true)), ("name", text("flip")), ("word", saved)];
            let receipt = f.invoke(MACRO_SAVE_ROW, json::object(args));
            assert!(matches!(receipt.status, Status::Completed(_)), "{what}: {:?}", receipt.status);
            assert_eq!(f.layer.record("macro/flip").unwrap().provenance, block, "{what}");
            let mut f = reopened(f.layer.store(), f.log().to_vec());
            assert_eq!(f.layer.recovery(), None, "{what}: the journal replays");
            if way.is_some() {
                let empty = [("phase", text("Core")), ("word", json::object([("text", text("word[]"))]))];
                f.invoke(solving::EDIT_ROW, json::object(empty));
            }
            let flip = json::object([("record", text("macro/flip")), ("version", Value::Int(1))]);
            let added = f.invoke(MACRO_ADD_ROW, json::object([("macro", flip), ("phase", text("Core"))]));
            if author == Author::Imported {
                assert_eq!(added.status.code(), Some(code::NOT_GRANTED), "{what}");
                f.stays(draft_args(&word()), author, &block, &what);
                continue;
            }
            assert!(matches!(added.status, Status::Completed(_)), "{what}: {:?}", added.status);
            f.preview(json::object([("draft", solving::draft_ref())]));
            let shown = f.layer.preview().unwrap();
            assert!(matches!(shown.origin, Some(Origin::Macro { .. })), "{what}: {:?}", shown.origin);
            let label = shown.source.as_ref().and_then(|label| label.get("author")).and_then(Value::as_str);
            assert_eq!(label, Some("own"), "{what}");
            committed(&f.execute());
            assert_eq!(f.last().block.as_deref(), Some(&*block), "{what}");
        }
    }
}

/// A draft with a run's word among the solver's own turns is the solver's word that took in the script's: the block lists
/// it as a part, so the preview names the tool and the assistance counts its class, and a macro of the phase says the same.
#[test]
fn a_draft_over_a_runs_word_names_the_script_as_a_part() {
    for author in AUTHORS {
        let (block, other) =
            (tool(&producer("first", "go", author), &[]), tool(&producer("second", "again", author), &[]));
        let mut f = fixture(Box::new(Reader::default()));
        f.hands_out(author, &block);
        f.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &[5, 7])], &other, None);
        for (row, key, phase, letters) in [
            (solving::EDIT_ROW, "word", "Prepare", "word[+5, +7]"),
            (solving::EDIT_ROW, "word", "Core", "word[+1, +3]"),
            (MACRO_ADD_ROW, "macro", "Core", "word[+9, +11]"),
            (MACRO_ADD_ROW, "macro", "Core", "word[+5, +7]"),
        ] {
            let args = [("phase", text(phase)), (key, json::object([("text", text(letters))]))];
            let receipt = f.invoke(row, json::object(args));
            assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
        }
        let parts = |block: &str| {
            let read = provenance::read(block.as_bytes()).unwrap();
            provenance::field::parts(&read)
        };
        let args = [
            ("confirm", Value::Bool(true)),
            ("name", text("core")),
            ("word", json::object([("record", text("solving/draft/core"))])),
        ];
        let receipt = f.invoke(MACRO_SAVE_ROW, json::object(args));
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
        let saved = f.layer.record("macro/core").unwrap().provenance.clone();
        assert_eq!(parts(&saved), [sha256(block.as_bytes()), sha256(other.as_bytes())]);

        f.preview(json::object([("draft", solving::draft_ref())]));
        let shown = f.layer.preview().unwrap();
        assert_eq!(shown.origin, None, "neither the solver nor one script made all of it");
        let tools = shown.source.as_ref().and_then(|label| label.get("tools")?.as_array()).expect("the tools");
        assert_eq!(tools.len(), 2);
        committed(&f.execute());
        let kept = f.last().block.clone().expect("a block");
        assert_eq!(parts(&kept), [sha256(other.as_bytes()), sha256(block.as_bytes())]);
        let commit = f.commits().into_iter().find(|(_, producer, ..)| producer == "manual").unwrap();
        let mut classes = vec![author.name().to_owned(), "own".to_owned()];
        (classes.sort(), classes.dedup());
        assert_eq!((commit.0.as_str(), commit.1.as_str(), commit.2), ("own", "manual", classes));
        assert_eq!(reopened(f.layer.store(), f.log().to_vec()).layer.recovery(), None);
    }
}

/// Letters that the solver entered may name the block of a later macro of the same phase first. The replay reads only the
/// macros' blocks, in their own order, and still takes the macro that was saved of the phase.
#[test]
fn a_macro_of_a_phase_replays_whatever_order_its_blocks_have() {
    let [first, second] =
        [("first", "go"), ("second", "again")].map(|(module, entry)| tool(&producer(module, entry, Author::Own), &[]));
    let mut f = fixture(Box::new(Reader::default()));
    let words = [("flip", [1, 3], &first), ("turn", [5, 7], &second)];
    let save = |f: &mut F, name: &str, word: Value| {
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        let receipt = f.invoke(MACRO_SAVE_ROW, json::object(args));
        assert!(matches!(receipt.status, Status::Completed(_)), "{name}: {:?}", receipt.status);
        f.layer.record(&format!("macro/{name}")).unwrap().provenance.clone()
    };
    for (name, letters, block) in words {
        f.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &letters)], block, None);
        let recipe = json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap();
        assert_eq!(save(&mut f, name, json::object([("recipe", recipe)])), *block);
    }
    let kept = |name: &str| json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))]);
    for (row, key, value) in [
        (solving::EDIT_ROW, "word", json::object([("text", text("word[+5, +7]"))])),
        (MACRO_ADD_ROW, "macro", kept("flip")),
        (MACRO_ADD_ROW, "macro", kept("turn")),
    ] {
        let receipt = f.invoke(row, json::object([("phase", text("Core")), (key, value)]));
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }
    let saved = save(&mut f, "core", json::object([("record", text("solving/draft/core"))]));
    let parts = provenance::field::parts(&provenance::read(saved.as_bytes()).unwrap());
    assert_eq!(parts, [sha256(second.as_bytes()), sha256(first.as_bytes())]);
    let f = reopened(f.layer.store(), f.log().to_vec());
    assert_eq!(f.layer.recovery(), None);
    assert_eq!(f.layer.record("macro/core").unwrap().provenance, saved);
}

/// What a run gives counts as handed out only when the layer takes it: a refused word and a run that is void leave the
/// list as it was. A word that the layer hands out again without a block keeps the one that it has.
#[test]
fn only_a_word_that_was_handed_out_is_the_scripts() {
    let imported = tool(&producer("first", "go", Author::Imported), &[]);
    let mut f = fixture(Box::new(Reader::default()));
    let receipt = f.invoke(FIRST, json::object([]));
    assert!(matches!(receipt.status, Status::Running(_)));
    let job = f.layer.take_program_job().unwrap();
    let word_of = |block: &str| RunWord {
        command: job.command.clone(),
        revision: job.revision.clone(),
        profile: f.layer.profile(),
        letters: WORD.to_vec(),
        block: block.to_owned(),
        document: None,
    };
    let refused = word_of(&imported);
    assert!(f.layer.finish_run(job.job, Value::Null, refused).unwrap().preview.is_err());
    f.preview(draft_args(&word()));
    let shown = f.layer.preview().unwrap();
    assert_eq!((shown.origin.as_ref(), shown.block.as_ref()), (Some(&Origin::Typed), None));
    committed(&f.execute()); // 1
    f.step(Direction::Undo); // 2

    let own = tool(&producer("first", "go", Author::Own), &[]);
    f.hands_out(Author::Own, &own);
    // The letters of an entry that the solver typed are the solver's to copy, and the word stays on the list.
    let mut f = reopened(f.layer.store(), f.log().to_vec());
    f.again(1);
    f.stays(draft_args(&word()), Author::Own, &own, "handed out before");
}
