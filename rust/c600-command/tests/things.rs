//! The solver's things in a practice copy (wiring round 2, W4): what must never happen.
//!
//! 1. A name in the copy means another thing than in the solve: a macro, a set, a filter, a grip.
//! 2. A word that somebody else had a part in counts as the solver's in the copy, or one of the solver's own is refused.
//! 3. A journal brings something into a session that no practice copy took from its solve.
//! 4. A step takes back what came along, or a step in the copy leaves a name with another meaning than it had.
//! 5. Something stays behind without being told, or comes although the solver left it out.
//! 6. The solve is written.
//!
//! Source fixtures, the full kernel, the exact model and the pinned I_a menu; no Windows evidence.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::documents::{Opened, BOX_ROW};
use c600_command::layer::sockets::SET as SOCKETS;
use c600_command::layer::variants::CREATE as VARIANT;
use c600_command::macros::macro_record;
use c600_command::things::{Brought, Kind, Kinds, PREFIX, ROW};
use c600_command::{
    code, saved_set_record, Caller, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error,
    FilterComposition, FilterKind, HeadlessFrames, ImportPlan, JobOutput, LogFormat, MemoryStore, Overlay, Provenance,
    Receipt, RecordValue, RecordWrite, Reserved, Secret, Shell, Stands, Status, SyncFilterEvaluator, Table,
    Transaction, FILTER_APPLY_RECORD, FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW, FILTER_PREVIEW_ROW,
    FILTER_SAVE_ROW, GRIP_REBIND_ROW, MACRO_METADATA_ROW, MACRO_SAVE_ROW, RECORD_ROW, SET_SAVE_RECORD, SET_SAVE_ROW,
    SLOT_MAP_RECORD,
};
use c600_digest::sha256;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_run::boundary::{admit_preview, Pins, Store as Kept};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const SECRET: [u8; 32] = [7; 32];
const HAND: &str = "overlay/hand1";
const ALL: Kinds = Kinds { macros: true, filters: true, keys: true, layouts: true, scripts: true };

fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let assets = repo.join("assets");
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&assets).unwrap()), Arc::new(Context::load(&assets).unwrap()), menu)
    })
}

fn menu() -> Menu {
    Menu::from_record(&model().1, &model().2).unwrap()
}

// ----- the host's adapter -----

fn contract() -> Pin {
    Pin::of("fixture-1", b"w4 fixture capability contract 1\n")
}

fn block_text(block: &Json) -> String {
    String::from_utf8(provenance::canonical(block)).unwrap()
}

fn manual_over(parts: impl Iterator<Item = [u8; 32]>) -> String {
    let mut block = provenance::manual(&contract());
    if let Json::Object(fields) = &mut block {
        let refs = parts.map(|part| provenance::digest_ref("content", &part)).collect();
        fields.insert("parts".into(), Json::List(refs));
    }
    block_text(&block)
}

fn manual(parts: &[&str]) -> String {
    manual_over(parts.iter().map(|part| sha256(part.as_bytes())))
}

/// The block of a program's word: the built-in tools' is admitted, a stranger's is not.
fn program(author: Author) -> String {
    let (module, entry) = (sha256(b"a module"), "run".into());
    let producer = Producer { contract: contract(), checker: None, author, module, entry, profile: Profile::Solving };
    block_text(&provenance::program(&producer, false, &[]))
}

#[derive(Clone, Default)]
struct Reader(Arc<Mutex<Kept>>);

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "the block does not read"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = Kept::default();
        store.blocks.clone_from(&self.0.lock().unwrap().blocks);
        for part in kept.values() {
            store.keep(part.as_bytes());
        }
        admit_preview(block, &store, &Pins { contracts: vec![contract()], checkers: Vec::new() })
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.0.lock().unwrap();
        let (mut found, mut pending) = (Vec::new(), vec![block.to_vec()]);
        while let Some(block) = pending.pop() {
            let digests = provenance::read(&block).map(|read| provenance::field::parts(&read)).unwrap_or_default();
            for part in digests.iter().filter_map(|digest| kept.blocks.get(digest)) {
                found.push(String::from_utf8(part.clone()).unwrap());
                pending.push(part.clone());
            }
        }
        found
    }

    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        assert_eq!((target, source), ("draft", None));
        let mut kept = self.0.lock().unwrap();
        for part in parts {
            kept.keep(part.as_bytes());
        }
        Ok(manual(&parts.iter().map(String::as_str).collect::<Vec<_>>()))
    }
}

// ----- arguments -----

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(values.into_iter().collect())
}

fn numbers(moves: &[i64]) -> Value {
    list(moves.iter().copied().map(Value::Int))
}

fn word(moves: &[i64]) -> Value {
    json::object([("recipe", list([json::object([("kind", text("word")), ("moves", numbers(moves))])]))])
}

fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&macro_record(name))), ("version", Value::Int(version))])
}

// ----- the files -----

/// A document service that only knows which files are open.
struct Files(&'static [&'static str]);

fn absent<T>() -> Result<T, Error> {
    Err(Error::new(code::ROW_NOT_BUILT, "not of these tests"))
}

impl Documents for Files {
    fn opened(&self) -> Vec<Opened> {
        let of = |file: &&str| {
            let kind = if file.ends_with(".6cs") { DocumentKind::Script } else { DocumentKind::Notebook };
            Opened { document: (*file).to_owned(), kind, file: Some((*file).to_owned()) }
        };
        self.0.iter().map(of).collect()
    }
    fn create(&mut self, _: DocumentKind) -> Result<Value, Error> {
        absent()
    }
    fn open(&mut self, _: &str) -> Result<Value, Error> {
        absent()
    }
    fn save(&mut self, _: &str) -> Result<Value, Error> {
        absent()
    }
    fn save_as(&mut self, _: &str, _: &str) -> Result<Value, Error> {
        absent()
    }
    fn compile(&mut self, _: &str) -> Result<Value, Error> {
        absent()
    }
    fn close(&mut self, _: &str, _: bool) -> Result<Value, Error> {
        absent()
    }
    fn check(&mut self, _: &str) -> Result<Value, Error> {
        absent()
    }
    fn reserve(&mut self, _: LogFormat, _: &str) -> Result<Reserved, Error> {
        absent()
    }
    fn export_reserved(&mut self, _: &Reserved) -> Result<Value, Error> {
        absent()
    }
    fn import_plan(&mut self, _: &CheckedFile) -> Result<ImportPlan, Error> {
        absent()
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        absent()
    }
    fn exit(&mut self) -> Result<Value, Error> {
        absent()
    }
}

// ----- the session -----

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    reader: Reader,
    generation: u64,
}

/// What a host does at every opening. Its reader keeps no block of an earlier one.
fn fixture(mut layer: CommandLayer, prefix: &str) -> Fixture {
    let reader = Reader::default();
    layer.set_provenance(Box::new(reader.clone()));
    layer.set_filter_context(model().1.clone()).unwrap();
    layer.set_filter_evaluator(Box::new(evaluator()));
    for row in [SET_SAVE_ROW, FILTER_SAVE_ROW, FILTER_PREVIEW_ROW, FILTER_APPLY_ROW, FILTER_EDIT_ROW] {
        layer.serve_row(row, Overlay { module: "tools/representations".into(), entry: row.into() }).unwrap();
    }
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), prefix), reader, generation: 0 }
}

fn evaluator() -> SyncFilterEvaluator {
    SyncFilterEvaluator::new(model().0.clone(), model().1.clone()).unwrap()
}

fn new(session: &str, prefix: &str) -> Fixture {
    let kernel = model().0.clone();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel, table, Secret::fixed(SECRET), store, session, start, protected);
    layer.pin_menu(model().1.clone(), menu()).unwrap();
    fixture(layer, prefix)
}

fn open(store: MemoryStore) -> CommandLayer {
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    CommandLayer::open_with_menu(model().0.clone(), table, secret, store, model().1.clone(), menu()).unwrap()
}

/// A reopening reads each action in the form that a journal has it in.
fn reopened(mut store: MemoryStore) -> Fixture {
    for action in &mut store.log {
        let read =
            Transaction::from_json(&action.to_json()).unwrap_or_else(|| panic!("no journal takes {}", action.row));
        assert_eq!(read, *action);
        *action = read;
    }
    let layer = open(store);
    assert_eq!(layer.recovery(), None);
    fixture(layer, "again")
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn ok(&mut self, row: &str, args: Value) {
        let status = self.call(row, args).status;
        assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
    }

    /// A row that an entry serves, which writes `payload` into `record`.
    fn served(&mut self, row: &str, args: Value, record: &str, payload: Value) {
        let status = self.call(row, args).status;
        let Status::Running(job) = status else { panic!("{row}: {status:?}") };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        let value = RecordValue { payload, provenance: manual(&[]) };
        let output = JobOutput { value: Value::Null, views: Vec::new(), records: [(record.to_owned(), value)].into() };
        let done = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{row}: {:?}", done.status);
    }

    fn save_set(&mut self, name: &str, members: &[i64]) {
        let of = |members| json::object([("kind", text("identity")), ("members", members), ("name", text(name))]);
        let mut args = of(numbers(members));
        if let (true, Value::Object(fields)) = (self.layer.record(&saved_set_record(name)).is_some(), &mut args) {
            fields.insert("replace".into(), Value::Bool(true));
        }
        let members = members.iter().map(|n| json::object([("int", text(&n.to_string()))]));
        self.served(SET_SAVE_ROW, args, SET_SAVE_RECORD, of(list(members)));
    }

    fn staged(&mut self, filter: &str, kind: FilterKind) -> c600_command::FilterRef {
        self.generation += 1;
        self.layer.prepare_filter(filter, None, kind, FilterComposition::Replace, self.generation).unwrap()
    }

    fn apply(&mut self, filter: &str) {
        self.apply_as(filter, FilterKind::Query);
    }

    fn apply_as(&mut self, filter: &str, kind: FilterKind) {
        let staged = self.staged(filter, kind);
        let args = json::object([("predicate", staged.to_json()), ("revision", self.layer.revision().to_json())]);
        let Status::Running(job) = self.call(FILTER_PREVIEW_ROW, args).status else { panic!("no count of {filter}") };
        self.layer.take_program_job().unwrap();
        assert!(matches!(self.layer.run_filter_preview(job).unwrap().status, Status::Completed(_)));
        let preview = self.layer.filter_preview(job).unwrap().reference();
        let args = json::object([("preview", preview.clone())]);
        self.served(FILTER_APPLY_ROW, args, FILTER_APPLY_RECORD, preview);
    }

    fn save_filter(&mut self, name: &str) {
        let applied = self.layer.applied_filter_ref().expect("an applied filter").to_json();
        self.served(
            FILTER_SAVE_ROW,
            json::object([("name", text(name)), ("predicate", applied)]),
            FILTER_SAVE_ROW,
            Value::Null,
        );
    }

    fn save_macro(&mut self, name: &str, word: Value) {
        let args = json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]);
        self.ok(MACRO_SAVE_ROW, args);
    }

    /// Keeps a word with `block` in a free record, as a program's result.
    fn keep(&mut self, record: &str, moves: &[i64], block: &str) {
        let args = [("payload", numbers(moves)), ("provenance", text(block)), ("record", text(record))];
        self.ok(RECORD_ROW, json::object(args));
    }

    /// Puts the open `file` on a shelf of the box, pinned or not.
    fn shelve(&mut self, file: &str, shelf: &str, pinned: bool) {
        let args = [("document", text(file)), ("pinned", Value::Bool(pinned)), ("shelf", text(shelf))];
        self.ok(BOX_ROW, json::object(args));
    }

    fn desk(&mut self, direction: Direction) {
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let hint = self.layer.desk_hint(direction).expect("a step").to_json();
        let status = self.call(row, json::object([("hint", hint)])).status;
        assert_eq!(status.code(), None, "{row}: {status:?}");
    }

    /// How `operation.preview` of the macro `name` is answered: the turns, or the refusal.
    fn previewed(&mut self, name: &str) -> Result<Vec<i64>, Error> {
        let version = self.layer.records()[&macro_record(name)].version as i64;
        let draft = json::object([("draft", json::object([("macro", revision(name, version))]))]);
        match self.call("operation.preview", draft).status {
            Status::Running(_) => {
                assert_eq!(self.layer.run_jobs(), 1);
                Ok(self.layer.preview().unwrap().resolved.as_ref().unwrap().letters.clone())
            }
            Status::Refused(error) => Err(error),
            status => panic!("{name}: {status:?}"),
        }
    }

    fn bring(&mut self, solve: &Fixture, kinds: Kinds) -> Result<Brought, Error> {
        self.shell.bring(&mut self.layer, &solve.layer.things(kinds))
    }

    /// The saved filters, each with its reference or why it cannot be used.
    fn filters(&self) -> Vec<(String, Result<Value, Error>)> {
        let told =
            |(name, one): (String, Result<c600_command::SavedFilterRef, Error>)| (name, one.map(|r| r.to_json()));
        self.layer.saved_filters().into_iter().map(told).collect()
    }
}

const ARRANGED: &str = "AAAAcGFuZWxz";

/// A solve with things of every kind: a set of the second version, filters on it and on each other, one that lost its
/// set, macros typed, taken from the history, from a stranger's word, from a word made of others and turned into a variant.
fn solve() -> Fixture {
    static SOLVE: OnceLock<MemoryStore> = OnceLock::new();
    let store = SOLVE.get_or_init(|| {
        let mut f = new("solve", "shell");
        f.save_set("Mine", &[1000]);
        f.save_set("Mine", &[1000, 1001]);
        f.save_set("Gone", &[1002]);
        f.apply("set(\"Gone\")");
        f.save_filter("old");
        f.apply_as("O30 & cell(C3)", FilterKind::Identity);
        f.save_filter("frozen");
        f.apply("O30 & !set(\"Mine\")");
        f.save_filter("inner");
        f.apply("set(\"inner\") | cell(C3)");
        f.save_filter("outer");
        f.save_set("Gone", &[1002]);

        let turn = f.call("operation.preview", json::object([("draft", word(&[1, 2]))]));
        let Status::Running(id) = turn.status else { panic!("{turn:?}") };
        f.layer.run_jobs();
        HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
        let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{done:?}");
        let entry = f.layer.revision().head.trim_start_matches('e').parse().unwrap();
        let entries = json::object([("first", Value::Int(entry)), ("last", Value::Int(entry))]);
        f.save_macro("played", json::object([("history", entries)]));

        f.save_macro("m", word(&[3, 4]));
        f.ok(VARIANT, json::object([("macro", revision("m", 1)), ("transform", text("inverse"))]));
        f.save_macro("m", word(&[3, 4, 5]));
        let tile = json::object([("colour", Value::Int(2)), ("lit", Value::Int(9))]);
        let metadata = json::object([("note", text("for the last orbit")), ("tile", tile)]);
        f.ok(MACRO_METADATA_ROW, json::object([("macro", revision("m", 2)), ("metadata", metadata)]));
        let role = list([json::object([("slot", text("target"))])]);
        f.ok(SOCKETS, json::object([("macro", revision("m", 2)), ("sockets", role)]));
        let values = r#"{"family": "transfer", "parameters": {"q": [4, 3, 0, 2, 1], "x": 4242}}"#;
        f.ok("endgame.configure", json::parse(values.as_bytes()).unwrap());
        f.ok("reference.set", json::object([("word", revision("m", 2))]));

        let (stranger, built_in) = (program(Author::Imported), program(Author::BuiltIn));
        f.keep("run/a", &[6, 7], &stranger);
        f.keep("run/b", &[8, 9], &built_in);
        for (part, name) in [(&stranger, "run/c"), (&built_in, "run/d")] {
            f.reader.0.lock().unwrap().keep(part.as_bytes());
            let inner = manual(&[part]);
            f.reader.0.lock().unwrap().keep(inner.as_bytes());
            f.keep(name, &[10, 11], &manual(&[&inner]));
        }
        for (name, record) in
            [("theirs", "run/a"), ("a tool's", "run/b"), ("over theirs", "run/c"), ("over a tool's", "run/d")]
        {
            f.save_macro(name, json::object([("record", text(record))]));
        }
        let map = list([json::object([("cap", Value::Int(3)), ("frame", text("f0"))])]);
        let args = [("anchor", Value::Int(17)), ("expected_map", text(&f.layer.slot_map_digest())), ("map", map)];
        f.ok(GRIP_REBIND_ROW, json::object(args));
        f.ok("work.layout.set", json::object([("layout", json::object([("hand1", text(ARRANGED))]))]));
        f.layer.set_documents(Box::new(Files(&["scripts/a.6cs", "scripts/old/b.6cs"])));
        f.shelve("scripts/a.6cs", "trials", true);
        f.shelve("scripts/old/b.6cs", "tools", false);
        f.shelve("scripts/old/b.6cs", "notes", false);
        f.layer.store().clone()
    });
    reopened(store.clone())
}

/// A practice copy that has only begun.
fn begun() -> Fixture {
    let mut copy = new("copy", "start");
    let args = [("confirm", Value::Bool(true)), ("fixture", text("start")), ("session", text("copy"))];
    copy.ok("session.practice", json::object(args));
    copy
}

fn is_thing(name: &str) -> bool {
    ["macro/", "macro-note/", "macro-socket/", "endgame/", "reference/", "set/", "filter/saved/", "box/"]
        .iter()
        .any(|kind| name.starts_with(kind))
        || [FILTER_APPLY_RECORD, SLOT_MAP_RECORD, HAND].contains(&name)
}

/// The things of a session: the version and the value of each.
fn things(layer: &CommandLayer) -> BTreeMap<String, (u64, Option<RecordValue>)> {
    let of = |(name, held): (&String, &c600_command::WorkspaceRecord)| {
        (name.clone(), (held.version, held.value.as_deref().cloned()))
    };
    layer.records().iter().filter(|(name, _)| is_thing(name)).map(of).collect()
}

// ----- 1, 5, 6 -----

/// Every thing is in the copy what it is in the solve, at once and after a reopening, and the solve is not written.
#[test]
fn everything_comes_as_it_stands() {
    let mut f = solve();
    let (log, before) = (f.layer.store().log.len(), f.layer.revision().clone());
    let mut copy = begun();
    let brought = copy.bring(&f, ALL).unwrap();
    assert_eq!(brought.left, []);
    let came = |kind| brought.came(kind);
    assert_eq!((came(Kind::Macro), came(Kind::MacroNote), came(Kind::MacroSockets)), (7, 1, 1));
    assert_eq!((came(Kind::LastBuffer), came(Kind::Reference)), (1, 1));
    assert_eq!((came(Kind::Set), came(Kind::SavedFilter), came(Kind::AppliedFilter)), (2, 4, 1));
    assert_eq!((came(Kind::GripMap), came(Kind::Arrangement), came(Kind::Script)), (1, 1, 2));
    assert_eq!((f.layer.store().log.len(), f.layer.revision()), (log, &before), "the solve is written");

    let solves = things(&f.layer);
    assert_eq!(solves.len(), 22);
    let mut again = reopened(copy.layer.store().clone());
    for of in [&mut copy, &mut again] {
        assert_eq!(things(&of.layer), solves);
        assert_eq!(of.layer.slot_map(), f.layer.slot_map());
        assert_eq!(of.layer.endgame_values(), f.layer.endgame_values());
        assert_eq!(of.layer.reference_word(), f.layer.reference_word());
        let word = of.layer.reference_word();
        assert_eq!(word.get("reference").and_then(|kept| kept.get("turns")), Some(&Value::Int(3)));
        assert!(of.layer.in_the_box().eq(f.layer.in_the_box()));

        // The same filters can be used, with the same references, and the same one cannot, for the same reason.
        assert_eq!(of.filters(), f.filters());
        let unusable: Vec<String> =
            of.filters().into_iter().filter(|(_, one)| one.is_err()).map(|(name, _)| name).collect();
        assert_eq!(unusable, ["old"]);
        assert_eq!(of.layer.applied_filter().unwrap(), f.layer.applied_filter().unwrap());

        // The library reads the same, but for the entries of the solve's history, which are none of the copy's.
        let (theirs, ours) = (of.layer.macro_library(), f.layer.macro_library());
        assert_eq!(theirs.len(), 7);
        for (theirs, ours) in theirs.into_iter().zip(ours) {
            let mut ours = ours;
            if ours.name == "played" {
                assert_eq!(ours.origin.get("kind"), Some(&text("history")));
                let Value::Object(told) = &mut ours.origin else { unreachable!() };
                told.insert("kind".into(), text("solve_history"));
            }
            // What is read of the state has the copy's own state, which is not that of the solve yet.
            assert_eq!(theirs, ours);
        }
        for name in ["m", "m inverse", "played", "a tool's", "over a tool's"] {
            let ours = f.previewed(name).unwrap();
            assert_eq!(of.previewed(name).unwrap(), ours, "{name}");
        }
    }
}

/// What the solver leaves out does not come, and nothing else stays.
#[test]
fn a_kind_that_is_left_out_stays() {
    let f = solve();
    let of = |name: &str| match name {
        SLOT_MAP_RECORD => 2,
        HAND => 3,
        _ if ["macro", "endgame/", "reference/"].iter().any(|kind| name.starts_with(kind)) => 0,
        _ if name.starts_with("box/") => 4,
        _ => 1,
    };
    for taken in 0..32_u32 {
        let has = |kind: u32| taken & (1 << kind) != 0;
        let kinds = Kinds { macros: has(0), filters: has(1), keys: has(2), layouts: has(3), scripts: has(4) };
        let mut copy = begun();
        let brought = copy.bring(&f, kinds).unwrap();
        assert_eq!(brought.left, [], "nothing of a kind that is left out is told by its name");
        let mut expected = things(&f.layer);
        expected.retain(|name, _| has(of(name)));
        assert_eq!(things(&copy.layer), expected, "{kinds:?}");
        assert_eq!(brought.came.values().sum::<usize>(), expected.len());
        let out = [
            (0, Kind::Macro, 7),
            (1, Kind::SavedFilter, 4),
            (2, Kind::GripMap, 1),
            (3, Kind::Arrangement, 1),
            (4, Kind::Script, 2),
        ];
        for (kind, one, count) in out {
            assert_eq!(brought.out.get(&one), (!has(kind)).then_some(&count), "{kinds:?}");
        }
        assert_eq!(brought.out.values().sum::<usize>() + expected.len(), 22);
        // A copy that takes nothing has no action for it.
        assert_eq!(copy.layer.store().log.len(), 1 + usize::from(taken != 0));
    }
}

// ----- 1, 4: names after the start -----

/// In the copy a filter follows its set as in the solve: written again it is another one, and taken back it is the one
/// that came along.
#[test]
fn a_filter_keeps_to_the_set_that_it_was_made_with() {
    let f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    let usable = |f: &Fixture, name: &str| f.filters().into_iter().any(|(of, one)| of == name && one.is_ok());
    for members in [&[1000, 1001][..], &[1003]] {
        assert!(usable(&copy, "inner") && usable(&copy, "outer"));
        copy.save_set("Mine", members);
        assert!(!usable(&copy, "inner") && !usable(&copy, "outer"), "{members:?}");
        assert_eq!(copy.layer.applied_filter_ref(), None);
        copy.desk(Direction::Undo);
        assert!(usable(&copy, "inner") && usable(&copy, "outer"), "{members:?}");
        let again = reopened(copy.layer.store().clone());
        assert_eq!(again.filters(), copy.filters());
    }
    assert!(usable(&f, "inner"), "the solve has its own set");
}

/// The applied filter can be saved and built on in the copy, and its reference names nothing of the solve's jobs.
#[test]
fn the_applied_filter_can_be_used_on() {
    let f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    let reference = copy.layer.applied_filter_ref().expect("it is applied");
    assert_ne!(Some(&reference), f.layer.applied_filter_ref().as_ref());
    copy.save_filter("another");
    copy.apply("set(\"another\") & set(\"Mine\")");
    copy.save_filter("on it");
    let mut again = reopened(copy.layer.store().clone());
    assert_eq!(again.filters(), copy.filters());
    again.save_filter("after");
}

/// A new version of a macro in the copy follows the one of the solve, so that no version is two macros, and a variant
/// names the one that it was made from.
#[test]
fn versions_go_on() {
    let f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    copy.save_macro("m", word(&[20]));
    assert_eq!(copy.layer.records()[&macro_record("m")].version, 3);
    let refused = copy.call("macro.select", json::object([("macro", revision("m", 2))])).status;
    assert_eq!(refused.code(), Some(code::REVISION_CHANGED));
    copy.desk(Direction::Undo);
    assert_eq!(copy.layer.record(&macro_record("m")), f.layer.record(&macro_record("m")));
    let origin = |f: &Fixture, name: &str| f.layer.macro_library().into_iter().find(|m| m.name == name).unwrap();
    assert_eq!(origin(&copy, "m").saved, origin(&f, "m").saved);
    let variant = origin(&copy, "m inverse").origin.get("variant").cloned();
    assert_eq!(variant.as_ref().and_then(|v| v.get("version")), Some(&Value::Int(1)));
}

/// No step of any history reaches what came along.
#[test]
fn no_step_takes_them_back() {
    let f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    let mut again = reopened(copy.layer.store().clone());
    for of in [&mut copy, &mut again] {
        for direction in [Direction::Undo, Direction::Redo] {
            assert!(of.layer.desk_hint(direction).is_none() && of.layer.layout_hint(direction).is_none());
        }
        assert_eq!(of.layer.undo_hint(Direction::Redo), None);
        assert_eq!(of.layer.undo_hint(Direction::Undo).map(|hint| hint.target), Some(1), "the beginning of the copy");
    }
}

// ----- 2 -----

/// The copy admits and refuses what the solve does, also behind two levels of parts, and after a reopening by a host that
/// has never seen a block of it.
#[test]
fn a_strangers_word_stays_a_strangers() {
    let mut f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    let mut again = reopened(copy.layer.store().clone());
    for name in ["theirs", "over theirs"] {
        let ours = f.previewed(name).unwrap_err();
        assert_eq!(ours.code, code::NOT_GRANTED, "{name}");
        for of in [&mut copy, &mut again] {
            assert_eq!(of.previewed(name).unwrap_err(), ours, "{name}");
        }
    }
    // Its maker is told as in the solve.
    let source = |f: &Fixture, name: &str| {
        let block = &f.layer.record(&macro_record(name)).unwrap().provenance;
        (f.layer.makers(block), block.clone())
    };
    for name in ["theirs", "over theirs", "a tool's", "over a tool's", "m"] {
        assert_eq!(source(&copy, name), source(&f, name), "{name}");
        assert_eq!(source(&again, name), source(&f, name), "{name}");
    }
}

// ----- 3 -----

/// The write is taken only where a copy begins, once for each name, and a refusal writes nothing.
#[test]
fn only_a_copy_that_begins_takes_them() {
    let f = solve();
    let refused = |of: &mut Fixture, why: &str| {
        let before = (of.layer.store().log.len(), of.layer.records().clone());
        of.bring(&f, ALL).unwrap_err();
        assert_eq!((of.layer.store().log.len(), of.layer.records().clone()), before, "{why}");
    };
    refused(&mut new("other", "start"), "another solve");
    let mut other = new("other", "start");
    other.ok("session.new", json::object([("confirm", Value::Bool(true)), ("session", text("other"))]));
    refused(&mut other, "a new solve");
    let mut copy = begun();
    copy.keep("free", &[1], &manual(&[]));
    refused(&mut copy, "a copy that the solver works in");
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    refused(&mut copy, "a second time");
    // One kind after the other is as good as all at once.
    let mut copy = begun();
    copy.bring(&f, Kinds { filters: false, ..ALL }).unwrap();
    copy.bring(&f, Kinds { macros: false, keys: false, layouts: false, scripts: false, ..ALL }).unwrap();
    assert_eq!(things(&copy.layer), things(&f.layer));
    assert_eq!(things(&reopened(copy.layer.store().clone()).layer), things(&f.layer));
}

/// A name of the index is nobody's to write.
#[test]
fn nobody_else_writes_the_index() {
    let mut f = new("solve", "shell");
    let args =
        [("payload", numbers(&[1])), ("provenance", text(&manual(&[]))), ("record", text(&format!("{PREFIX}1")))];
    assert_eq!(f.call(RECORD_ROW, json::object(args)).status.code(), Some(code::ARGUMENT_FORM));
}

/// A journal with such a write that no copy made does not open for work.
#[test]
fn a_forged_write_is_not_admitted() {
    let f = solve();
    let mut copy = begun();
    copy.bring(&f, ALL).unwrap();
    let store = copy.layer.store().clone();
    assert!(open(store.clone()).recovery().is_none());
    let digest = |t: &mut Transaction| {
        let records = Value::Array(t.records.iter().map(|write| write.to_json()).collect());
        t.result = Some(c600_command::digest(&records));
    };
    fn a_macro(t: &mut Transaction) -> &mut RecordWrite {
        t.records.iter_mut().find(|write| write.name == "macro/m").unwrap()
    }
    type Forged = (&'static str, fn(&mut Transaction));
    let forged: [Forged; 11] = [
        ("a program's", |t| t.caller = Caller::Runtime { run: "r1".into() }),
        ("the solver's own later press", |t| t.command = "shell/2".into()),
        ("a step of the desk", |t| t.history = Some(Stands::Desk)),
        ("without what they were", |t| t.records.retain(|write| !write.name.starts_with(PREFIX))),
        ("without one that it names", |t| drop(t.records.pop())),
        ("with one more", |t| {
            let mut more = a_macro(t).clone();
            more.name = "macro/more".into();
            t.records.push(more);
        }),
        ("with one twice", |t| {
            let twice = a_macro(t).clone();
            t.records.push(twice);
        }),
        ("a macro of other letters than it says", |t| {
            let value = a_macro(t).value.as_mut().unwrap();
            let Value::Object(fields) = &mut value.payload else { unreachable!() };
            fields.insert("letters".into(), numbers(&[1]));
        }),
        ("a name taken away", |t| a_macro(t).value = None),
        ("a place that is none", |t| {
            let write = t.records.iter_mut().find(|write| write.name == "box/scripts/a.6cs").unwrap();
            let Value::Object(fields) = &mut write.value.as_mut().unwrap().payload else { unreachable!() };
            fields.insert("shelf".into(), text("attic"));
        }),
        ("the place of a file that is no script", |t| {
            let forged = |name: &str| name.replace("box/scripts/a.6cs", "box/scripts/a.6nb");
            for write in &mut t.records {
                let Some(value) = &mut write.value else { continue };
                value.provenance = forged(&value.provenance);
                if let (true, Value::Object(fields)) = (write.name.starts_with(PREFIX), &mut value.payload) {
                    let Some(Value::Object(things)) = fields.get_mut("things") else { unreachable!() };
                    let was = things.remove("box/scripts/a.6cs").unwrap();
                    things.insert("box/scripts/a.6nb".into(), was);
                    value.provenance = format!("{ROW}/{}", c600_command::digest(&value.payload));
                }
                write.name = forged(&write.name);
            }
        }),
    ];
    for (what, forge) in forged {
        let mut store = store.clone();
        forge(&mut store.log[1]);
        digest(&mut store.log[1]);
        let refused = open(store).recovery().cloned().unwrap_or_else(|| panic!("{what} is admitted"));
        assert_eq!(refused.code, code::UNADMITTED_JOURNAL_ACTION, "{what}: {}", refused.detail);
    }
    let mut lies = store.clone();
    lies.log[1].result = Some("0".repeat(64));
    assert!(open(lies).recovery().is_some(), "a result of something else");
    let mut elsewhere = f.layer.store().clone();
    let mut moved = store.log[1].clone();
    let last = elsewhere.log.last().unwrap();
    (moved.order, moved.event) = (last.order + 1, format!("e{}", last.order + 1));
    (moved.pre, moved.post, moved.revision) = (last.post.clone(), last.post.clone(), last.revision.clone());
    moved.revision.workspace += 1;
    elsewhere.log.push(moved);
    assert!(open(elsewhere).recovery().is_some(), "a solve takes no things");
    assert!(store.log.iter().all(|t| t.row != ROW || t.command.starts_with("start/")));
}

// ----- 5 -----

/// An applied filter from before its definition was kept names a count of that session. It stays and is told.
#[test]
fn what_cannot_come_is_told() {
    let f = solve();
    let mut store = f.layer.store().clone();
    let applies = |t: &&mut Transaction| t.row == FILTER_APPLY_ROW;
    let last = store.log.iter_mut().filter(applies).last().unwrap();
    let number = |n: u64| json::object([("int", text(&n.to_string()))]);
    let (epoch, job) = (number(1), number(last.job.unwrap()));
    last.records[0].value.as_mut().unwrap().payload = json::object([("epoch", epoch), ("job", job)]);
    // The last saved filter was made of it.
    let at = store.log.iter().rposition(|t| t.row == FILTER_SAVE_ROW).unwrap();
    let solve = {
        store.log.truncate(at);
        reopened(store)
    };
    let mut copy = begun();
    let brought = copy.bring(&solve, ALL).unwrap();
    assert_eq!((brought.came(Kind::AppliedFilter), brought.came(Kind::SavedFilter)), (0, 3));
    let [left] = &brought.left[..] else { panic!("{:?}", brought.left) };
    assert_eq!((left.kind, &*left.name), (Kind::AppliedFilter, ""));
    assert!(left.why.contains("the session in which it was applied"), "{}", left.why);
    assert_eq!(copy.layer.record(FILTER_APPLY_RECORD), None);
}

/// What belongs to the solve alone is told as well, whatever the solver chooses: a marked place names one of its turns, and
/// the filter in the editor is not saved.
#[test]
fn what_stays_with_its_solve_is_told() {
    let mut f = new("solve", "shell");
    let args = [("name", text("before the fork")), ("revision", f.layer.revision().to_json())];
    f.ok("session.checkpoint.save", json::object(args));
    let staged = f.staged("O30", FilterKind::Query).to_json();
    f.served(FILTER_EDIT_ROW, json::object([("predicate", staged)]), FILTER_DRAFT_RECORD, Value::Null);
    f.layer.set_documents(Box::new(Files(&["notes/plan.6nb"])));
    f.shelve("notes/plan.6nb", "notes", true);
    for of in [true, false] {
        let mut copy = begun();
        let kinds = Kinds { macros: of, filters: of, keys: of, layouts: of, scripts: of };
        let brought = copy.bring(&f, kinds).unwrap();
        let told: Vec<_> = brought.left.iter().map(|left| (left.kind, &*left.name, &*left.why)).collect();
        let [(Kind::BoxedFile, "notes/plan.6nb", file), (Kind::StagedFilter, "", editor), (Kind::MarkedPlace, "before the fork", turn)] =
            told[..]
        else {
            panic!("{told:?}")
        };
        assert!(editor.contains("not saved") && turn.contains("a turn of the solve"));
        assert!(file.contains("only the scripts of the box"));
        assert_eq!((brought.came.len(), brought.out.len(), brought.receipts.len()), (0, 0, 0));
        assert_eq!(copy.layer.store().log.len(), 1);
    }
}

/// A script whose file does not come along has no place in the copy's box, and it is told with the reason of the host.
#[test]
fn a_script_without_its_file_stays() {
    let f = solve();
    let things = f.layer.things(ALL);
    assert_eq!(things.scripts().collect::<Vec<_>>(), ["scripts/a.6cs", "scripts/old/b.6cs"]);
    let stay = [("scripts/a.6cs".to_owned(), "its file is not there".to_owned())].into();
    let mut copy = begun();
    let brought = copy.shell.bring(&mut copy.layer, &things.without(&stay)).unwrap();
    let [left] = &brought.left[..] else { panic!("{:?}", brought.left) };
    assert_eq!((left.kind, &*left.name, &*left.why), (Kind::Script, "scripts/a.6cs", "its file is not there"));
    assert_eq!(brought.came(Kind::Script), 1);
    assert_eq!(copy.layer.in_the_box().map(|(file, _)| file.to_owned()).collect::<Vec<_>>(), ["scripts/old/b.6cs"]);
    // In the copy its own row goes on with it.
    copy.layer.set_documents(Box::new(Files(&[])));
    copy.shelve("scripts/old/b.6cs", "results", true);
    assert_eq!(copy.layer.records()["box/scripts/old/b.6cs"].version, 3);
    let again = reopened(copy.layer.store().clone());
    assert!(again.layer.in_the_box().eq(copy.layer.in_the_box()));
}

// ----- the size of a write -----

/// Words that are made of very many parts go into several writes, none of them larger than a frame of the journal takes,
/// and each word has its parts.
#[test]
fn many_parts_go_into_several_writes() {
    let mut f = new("solve", "shell");
    let mut large = BTreeSet::new();
    for n in 0..5_u32 {
        let digests = (0..12_000_u32).map(|i| sha256(&[n.to_le_bytes(), i.to_le_bytes()].concat()));
        let part = manual_over(digests);
        f.reader.0.lock().unwrap().keep(part.as_bytes());
        f.keep(&format!("run/{n}"), &[1 + i64::from(n)], &manual(&[&part]));
        f.save_macro(&format!("n{n}"), json::object([("record", text(&format!("run/{n}")))]));
        large.insert(part);
    }
    let all: usize = large.iter().map(String::len).sum();
    assert!(all > 4 << 20, "{all} bytes go into one write");
    let mut copy = begun();
    let brought = copy.bring(&f, ALL).unwrap();
    let writes: Vec<&Transaction> = copy.layer.store().log.iter().filter(|t| t.row == ROW).collect();
    assert!(writes.len() > 1);
    // Each write has its answer, and every one is an action of its own.
    let command = |receipt: &Receipt| receipt.command.clone();
    assert_eq!(
        brought.receipts.iter().map(command).collect::<Vec<_>>(),
        writes.iter().map(|t| t.command.clone()).collect::<Vec<_>>()
    );
    for receipt in &brought.receipts {
        assert_eq!(copy.layer.outcome(&receipt.command, &receipt.request).as_ref(), Some(receipt));
    }
    for write in &writes {
        assert!(write.blocks.iter().map(String::len).sum::<usize>() <= 4 << 20);
    }
    let kept: BTreeSet<String> = writes.iter().flat_map(|write| write.blocks.iter().cloned()).collect();
    assert_eq!(kept, large);
    let again = reopened(copy.layer.store().clone());
    assert_eq!(things(&again.layer), things(&f.layer));
}
