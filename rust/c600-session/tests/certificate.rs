//! `file.certificate.export` (K2 P6.25): what the file of a macro says, and what must never stand in it or happen with it.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use c600_command::layer::certificate::{FORMAT, PROVES_NOT};
use c600_command::macros::{literal_digest, Alphabet};
use c600_command::{
    code, Caller, CommandLayer, Completion, CompletionKind, Error, Provenance, Receipt, RecordValue, Secret, Shell,
    Status, Table, CERTIFICATE_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Effect, ProtectedSet};
use c600_run::boundary::{admit_preview_under, BoundaryPolicy, Pins, Store as RunStore};
use c600_run::provenance::{self, Author, Pin, Producer, Profile};
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, MemFiles, SharedDocuments};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];
const FILE: &str = "certificates/one.json";
/// Turns whose number, orbits and stickers differ from each other.
const TURNS: [i64; 5] = [6, -114, 1200, 7, 7];

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn recipe(turns: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind":"word","moves":{turns:?}}}]"#).as_bytes()).unwrap()
}

fn letters(turns: &[i64]) -> Value {
    Value::Array(turns.iter().copied().map(Value::Int).collect())
}

fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(version))])
}

fn contract() -> Pin {
    Pin::of("test-contract-1", b"test capability contract 1\n")
}

fn program(author: Author) -> String {
    let producer = Producer {
        contract: contract(),
        checker: None,
        author,
        module: sha256(b"test module source\n"),
        entry: "finder".to_owned(),
        profile: Profile::Solving,
    };
    String::from_utf8(provenance::canonical(&provenance::program(&producer, false, &[]))).unwrap()
}

/// The host's reader: what somebody else than the solver or the program itself wrote is not admitted.
#[derive(Clone, Default)]
struct Reader(Arc<Mutex<RunStore>>);

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "unreadable block"))
    }
    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }
    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let pins = Pins { contracts: vec![contract()], checkers: Vec::new() };
        let policy = BoundaryPolicy {
            identity: "test-policy-1".into(),
            admitted: ["own".into(), "forked_built_in".into()].into_iter().collect(),
            withheld: Default::default(),
            state_independent_rows: Default::default(),
            admitted_rows: Default::default(),
            fixed_lists: Default::default(),
            fixed_object_sets: Default::default(),
        };
        let held = self.0.lock().unwrap();
        let mut store = RunStore { blocks: held.blocks.clone(), picks: held.picks.clone(), ..RunStore::default() };
        kept.values().for_each(|part| _ = store.keep(part.as_bytes()));
        admit_preview_under(block, &store, &pins, &policy).map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }
    fn assemble(&self, _: &str, _: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let mut block = provenance::manual(&contract());
        if let provenance::Json::Object(fields) = &mut block {
            let keep = |part: &String| self.0.lock().unwrap().keep(part.as_bytes());
            let parts = parts.iter().map(|part| provenance::digest_ref("content", &keep(part))).collect();
            fields.insert("parts".into(), provenance::Json::List(parts));
        }
        Ok(String::from_utf8(provenance::canonical(&block)).unwrap())
    }
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    files: MemFiles,
    docs: SharedDocuments,
}

fn fixture() -> Fixture {
    let kernel = common::kernel();
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let (history, files) = (store.history_reader(), MemFiles::new());
    let (table, secret) = (|| Table::h08().with_drafts(), Secret::fixed(SECRET));
    let solved = kernel.solved();
    let mut layer =
        CommandLayer::new(kernel.clone(), table(), secret, store, "certificates", solved, ProtectedSet::none());
    layer.set_provenance(Box::new(Reader::default()));
    let service = DocumentStore::new(kernel, table(), history, Box::new(files.clone()), "sessions/one.c600log");
    let docs = SharedDocuments::new(service);
    layer.set_documents(Box::new(docs.clone()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), files, docs }
}

fn args(of: Value, destination: &str) -> Value {
    json::object([("destination", text(destination)), ("macro", of)])
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) {
        let answer = self.call(row, args);
        assert!(matches!(answer.status, Status::Completed(_)), "{row}: {:?}", answer.status);
    }

    fn save(&mut self, name: &str, word: Value) {
        self.done("macro.save", json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]));
    }

    fn saved(&mut self, name: &str, turns: &[i64]) {
        self.save(name, json::object([("recipe", recipe(turns))]));
    }

    fn program(&mut self, name: &str, turns: &[i64], author: Author) {
        let args = [("payload", letters(turns)), ("provenance", text(&program(author))), ("record", text(name))];
        self.done("workspace.set", json::object(args));
        self.save(name, json::object([("record", text(name))]));
    }

    /// Presses `row`, which answers with a job, and lets it run.
    fn job(&mut self, row: &str, args: Value) -> Receipt {
        let press = self.call(row, args);
        assert!(matches!(press.status, Status::Running(_)), "{row}: {:?}", press.status);
        self.layer.run_jobs();
        self.layer.kernel_outcome(&Caller::Shell, &press.command, &press.request)
    }

    /// The certificate of `of` in `file`, which the answer names.
    fn certificate(&mut self, of: Value, file: &str) -> Value {
        let before = (self.layer.revision().clone(), self.layer.records().clone());
        let receipt = self.job(CERTIFICATE_ROW, args(of, file));
        let Status::Completed(Completion { kind: CompletionKind::File, result: Some(result), .. }) = &receipt.status
        else {
            panic!("{:?}", receipt.status)
        };
        let answer = self.layer.document_result(&result.digest).unwrap().clone();
        let bytes = self.files.get(file).unwrap();
        let told = json::parse(&bytes).unwrap();
        assert_eq!(at(&answer, "format"), &text(FORMAT));
        assert_eq!(at(&answer, "sha256"), &text(&sha256_hex(&bytes)));
        assert_eq!(at(&answer, "turns"), at(&told, "turns"));
        let after = (self.layer.revision().clone(), self.layer.records().clone());
        assert_eq!(after, before, "the solve is as it was");
        told
    }

    /// Refused or failed with `expected`, and no file is there.
    fn none(&mut self, of: Value, expected: &str) {
        let press = self.call(CERTIFICATE_ROW, args(of.clone(), "certificates/none.json"));
        let status = match press.status {
            Status::Running(_) => {
                self.layer.run_jobs();
                self.layer.kernel_outcome(&Caller::Shell, &press.command, &press.request).status
            }
            other => other,
        };
        assert_eq!(status.code(), Some(expected), "{}: {status:?}", of.canonical());
        assert_eq!(self.files.get("certificates/none.json"), None, "{}", of.canonical());
    }

    fn compiled(&mut self, file: &str) -> (Vec<Value>, bool) {
        let opened = self.call("file.document.open", json::object([("file", text(file))]));
        assert!(matches!(opened.status, Status::Completed(_)), "{:?}", opened.status);
        let Status::Completed(Completion { result: Some(result), .. }) = opened.status else { unreachable!() };
        let document = at(self.layer.document_result(&result.digest).unwrap(), "document").clone();
        let receipt = self.job("file.document.compile", json::object([("document", document)]));
        let Status::Completed(Completion { result: Some(result), .. }) = &receipt.status else {
            panic!("{:?}", receipt.status)
        };
        let answer = self.layer.document_result(&result.digest).unwrap();
        (at(answer, "problems").as_array().unwrap().to_vec(), at(answer, "passed") == &Value::Bool(true))
    }
}

#[track_caller]
fn at<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.get(name).unwrap_or_else(|| panic!("`{name}` of {}", value.canonical()))
}

fn played(turns: &[i64]) -> Effect {
    let kernel = common::kernel();
    kernel.effect(&kernel.recipe(&recipe(turns)).unwrap()).unwrap()
}

/// The word that a program of a certificate proposes.
fn proposed(source: &str) -> Vec<i64> {
    let (_, word) = source.split_once("propose(word[").unwrap();
    word.split_once(']').unwrap().0.split(", ").map(|turn| turn.parse().unwrap()).collect()
}

/// Never: a file says something else of a macro than what a replay of its turns finds, or leaves one orbit out.
#[test]
fn a_certificate_says_what_a_replay_finds() {
    let mut f = fixture();
    f.saved("five", &[1]);
    f.saved("five", &TURNS);
    let told = f.certificate(revision("five", 2), FILE);
    let effect = played(&TURNS);
    let of = |name: &str| at(&told, name).clone();
    assert_eq!((of("format"), of("version")), (text(FORMAT), Value::Int(1)));
    assert_eq!((of("name"), of("macro_version"), of("makers")), (text("five"), Value::Int(2), Value::Null));
    assert_eq!(of("turns"), Value::Int(5));
    assert_eq!(of("literal"), text(&literal_digest(Alphabet::Full, &TURNS)));
    assert_eq!(of("net_sha256"), text(&effect.net_sha256));
    assert_eq!(of("moved_pieces"), Value::Int(effect.moved_pieces as i64));
    assert_eq!(of("moved_stickers"), Value::Int(effect.source().len() as i64));
    let rows: Vec<[i64; 3]> = at(&told, "effect")
        .as_array()
        .unwrap()
        .iter()
        .map(|row| ["orbit", "pieces", "stickers"].map(|name| at(row, name).as_i64().unwrap()))
        .collect();
    let support: Vec<[i64; 3]> =
        effect.support.iter().map(|row| [row.orbit as i64, row.pieces as i64, row.stickers as i64]).collect();
    assert_eq!(rows, support);
    assert!(rows.len() > 1, "the turns move more than one orbit");
    assert_eq!(at(&of("identity"), "model_id"), &text(&common::kernel().identity().model_id));
    assert_eq!(of("program"), text(&c600_command::build()));
}

/// The program in the file is one that the app reads, and proposes the macro's turns and no other. Nothing of the macro's name
/// gets out of its comment.
#[test]
fn the_program_of_a_certificate_has_the_turns() {
    let mut f = fixture();
    let odd = "five\u{2028}export fn no() -> Int effects [] { return 1; } \u{e4} `*/ \"#";
    let long: Vec<i64> = (0..1_000).map(|n| 1 + n * 7 % 1_200).collect();
    for (file, name, turns) in [("one", odd, &TURNS[..]), ("two", "long", &long)] {
        f.saved(name, turns);
        let told = f.certificate(revision(name, 1), &format!("certificates/{file}.json"));
        let file = &format!("scripts/{file}.6cs");
        assert_eq!(at(&told, "name"), &text(name));
        let source = at(&told, "source").as_str().unwrap();
        assert_eq!(proposed(source), turns);
        f.files.put(file, source.as_bytes());
        assert_eq!(f.compiled(file), (Vec::new(), true), "{source}");
        assert!(source.lines().filter(|line| line.contains("export fn no")).all(|line| line.starts_with("# ")));
    }
}

/// Never: a certificate reads as if the macro were good for something, or has what the solver did not give away with it: a
/// note, where the puzzle stands, what was done, or a place on the disk.
#[test]
fn a_certificate_says_what_it_does_not_prove_and_nothing_of_the_solve() {
    let mut f = fixture();
    f.saved("five", &TURNS);
    let first = f.certificate(revision("five", 1), "certificates/first.json");
    assert_eq!(at(&first, "proves_not"), &text(PROVES_NOT));
    let Value::Object(fields) = &first else { unreachable!() };
    let names: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
    let expected = [
        "effect", "format", "identity", "literal", "macro_version", "makers", "moved_pieces", "moved_stickers", "name",
        "net_sha256", "program", "proves", "proves_not", "puzzle", "source", "turns", "version",
    ];
    assert_eq!(names, expected.into());

    let metadata = json::object([("note", text("for my eyes alone")), ("tile", Value::Null)]);
    f.done("macro.metadata.set", json::object([("macro", revision("five", 1)), ("metadata", metadata)]));
    f.done(
        "session.scramble",
        json::object([("length", Value::Int(12)), ("phase", text("Core")), ("seed", Value::Int(5))]),
    );
    f.certificate(revision("five", 1), "certificates/second.json");
    let [first, second] = ["first", "second"].map(|file| f.files.get(&format!("certificates/{file}.json")).unwrap());
    assert!(first == second, "the file is the same whatever the solver wrote or did");
}

/// Never: a macro that somebody else had a part in reads as the solver's own, and its turns come back as the solver's once a
/// file handed them out.
#[test]
fn a_certificate_says_whose_the_macro_is() {
    let mut f = fixture();
    f.program("tool", &TURNS, Author::BuiltIn);
    let told = f.certificate(revision("tool", 1), FILE);
    let makers = at(&told, "makers").as_str().expect("the makers are named").to_owned();
    assert!(at(&told, "source").as_str().unwrap().contains(&makers), "the program says it too");
    // The program's word and the macro are gone. The solver types the turns in from the file.
    let args = [("payload", letters(&[1])), ("provenance", text(&program(Author::BuiltIn))), ("record", text("tool"))];
    let tool = f.layer.record("macro/tool").unwrap().provenance.clone();
    f.done("workspace.set", json::object(args));
    f.saved("tool", &[1]);
    f.saved("typed", &TURNS);
    let blocks = |f: &Fixture, name: &str| f.layer.record(&format!("macro/{name}")).unwrap().provenance.clone();
    let typed = blocks(&f, "typed");
    assert_eq!(f.layer.makers(&typed), f.layer.makers(&tool), "{typed}");
    f.saved("own", &[6, -114]);
    assert_eq!(f.layer.makers(&blocks(&f, "own")), None);
}

/// Never: a file is written for a macro that is not there, for an older version, for one that is damaged, for a word of the
/// twist menu, or for one that no preview takes.
#[test]
fn what_cannot_be_certified_gives_no_file() {
    let mut f = fixture();
    f.saved("m", &[1]);
    f.saved("m", &TURNS);
    f.none(revision("m", 1), code::REVISION_CHANGED);
    f.none(revision("other", 1), code::NAMED_OBJECT_INVALID);
    f.none(text("macro/m"), code::ARGUMENT_FORM);
    f.program("theirs", &[7, 8], Author::Imported);
    f.none(revision("theirs", 1), code::NOT_GRANTED);
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let context = Arc::new(Context::load(&repo.join("assets")).unwrap());
    let pinned = json::parse(&std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let pinned = Menu::from_record(&context, at(&pinned, "menu")).unwrap();
    f.layer.pin_menu(context, pinned).unwrap();
    let menu = Value::Array(vec![letters(&[17, 12])]);
    f.save("menu", json::object([("menu", menu)]));
    f.none(revision("menu", 1), c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON);

    let held = f.layer.record("macro/m").unwrap().clone();
    for change in [("letters", letters(&[1, 2])), ("literal", text("0")), ("length", Value::Int(4)), ("keys", Value::Null)]
    {
        let Value::Object(mut fields) = held.payload.clone() else { unreachable!() };
        fields.insert(change.0.into(), change.1);
        let value = RecordValue { payload: Value::Object(fields), provenance: held.provenance.clone() };
        f.layer.fault_replace_record("macro/m", value);
        let version = f.layer.records()["macro/m"].version as i64;
        f.none(revision("m", version), code::NAMED_OBJECT_INVALID);
    }
}

/// Never: a certificate takes the place of a file that the solver did not give up.
#[test]
fn a_certificate_replaces_no_file_unasked() {
    let mut f = fixture();
    f.saved("m", &TURNS);
    f.files.put(FILE, b"mine");
    let asked = args(revision("m", 1), FILE);
    let refused = f.docs.clone().asking(|| f.call(CERTIFICATE_ROW, asked.clone()));
    assert_eq!(refused.status.code(), Some(code::CONFIRMATION_REQUIRED), "{:?}", refused.status);
    assert_eq!(f.files.get(FILE).unwrap(), b"mine");
    // One that comes to be there before the job writes stays too.
    let asked = args(revision("m", 1), "certificates/two.json");
    let press = f.docs.clone().asking(|| f.call(CERTIFICATE_ROW, asked));
    assert!(matches!(press.status, Status::Running(_)), "{:?}", press.status);
    f.files.put("certificates/two.json", b"mine");
    f.layer.run_jobs();
    let ended = f.layer.kernel_outcome(&Caller::Shell, &press.command, &press.request);
    assert_eq!(ended.status.code(), Some(code::CONFIRMATION_REQUIRED), "{:?}", ended.status);
    assert_eq!(f.files.get("certificates/two.json").unwrap(), b"mine");
    for wrong in ["", "sessions/one.c600log"] {
        let refused = f.call(CERTIFICATE_ROW, args(revision("m", 1), wrong));
        assert!(matches!(refused.status, Status::Refused(_)), "{wrong:?}: {:?}", refused.status);
    }
    assert!(f.layer.live_jobs().is_empty());
}
