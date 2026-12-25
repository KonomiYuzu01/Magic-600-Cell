//! Boundary tests for `c600-session`: FP.9 persistence/archive count fixtures, session journal 16 MiB frame limit,
//! `DocumentStore` refusals for MPUlt `.log` without a native profile, jumbling logs, legacy `.c600.json` caps, and
//! end-to-end 256/257 step import boundaries showing that refusals leave the live session unchanged.

mod common;

use std::sync::{Arc, Mutex, PoisonError};

use c600_command::{
    draft_args, Caller, CheckedFile, CommandLayer, Completion, DocumentKind, Documents, Error, Fate, HeadlessFrames,
    ImportPlan, LogFormat, Receipt, Reserved, Secret, Shell, Status, Store, Table, LOG_CHECK_ROW, LOG_EXPORT_ROW,
    LOG_IMPORT_ROW, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, ProtectedSet, Puzzle};
use c600_log::{c600, mpult, write as write_log, Log, Recorder};
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, MemFiles};
use c600_session::journal::{self, Tail, MAX_PAYLOAD};
use c600_session::persist::codec::{bounds, charge, Json, LIMITS};
use c600_session::persist::codes::{EXPANSION, SIZE};
use c600_session::persist::word;
use c600_session::JournalStore;

const SECRET: [u8; 32] = [11; 32];
const SESSION_FILE: &str = "sessions/live.c600log";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn word_recipe(letters: &[i64]) -> Value {
    Value::Array(vec![json::object([
        ("kind", text("word")),
        ("moves", Value::Array(letters.iter().map(|&m| Value::Int(m)).collect())),
    ])])
}

#[derive(Clone)]
struct Shared(Arc<Mutex<DocumentStore>>);

impl Shared {
    fn with<T>(&self, f: impl FnOnce(&mut DocumentStore) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Documents for Shared {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        self.with(|s| s.create(kind))
    }
    fn open(&mut self, file: &str) -> Result<Value, Error> {
        self.with(|s| s.open(file))
    }
    fn save(&mut self, document: &str) -> Result<Value, Error> {
        self.with(|s| s.save(document))
    }
    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
        self.with(|s| s.save_as(document, destination))
    }
    fn compile(&mut self, document: &str) -> Result<Value, Error> {
        self.with(|s| s.compile(document))
    }
    fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error> {
        self.with(|s| s.close(document, discard))
    }
    fn check(&mut self, file: &str) -> Result<Value, Error> {
        self.with(|s| s.check(file))
    }
    fn export(&mut self, format: LogFormat, destination: &str) -> Result<Value, Error> {
        self.with(|s| s.export(format, destination))
    }
    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        self.with(|s| s.reserve(format, destination))
    }
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        self.with(|s| s.export_reserved(reserved))
    }
    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        self.with(|s| s.import_plan(checked))
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        self.with(|s| s.checkpoint())
    }
    fn exit(&mut self) -> Result<Value, Error> {
        self.with(|s| s.exit())
    }
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    _docs: Shared,
}

fn fixture(files: &MemFiles) -> Fixture {
    let k = common::kernel();
    let store = JournalStore::create(Box::new(MemDisk::new())).expect("empty disk");
    let reader = store.history_reader();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        Secret::fixed(SECRET),
        store,
        "s-limits",
        k.solved(),
        ProtectedSet::none(),
    );
    let service = DocumentStore::new(k, Table::h08(), reader, Box::new(files.clone()), SESSION_FILE);
    let docs = Shared(Arc::new(Mutex::new(service)));
    layer.set_documents(Box::new(docs.clone()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new(), _docs: docs }
}

impl Fixture {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn commit(&mut self, letters: &[i64]) {
        let receipt = self.press("operation.preview", draft_args(&word_recipe(letters)));
        let Status::Running(id) = receipt.status else { panic!("preview refused: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let receipt = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn job_receipt(&mut self, row: &str, args: Value) -> Receipt {
        let started = self.press(row, args);
        assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
        assert_eq!(self.layer.run_jobs(), 1);
        self.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request)
    }

    fn answer(&self, receipt: &Receipt) -> Value {
        let Status::Completed(Completion { result: Some(result), .. }) = &receipt.status else {
            panic!("not completed: {:?}", receipt.status)
        };
        self.layer.document_result(&result.digest).expect("answer kept").clone()
    }

    fn state_snapshot(&self) -> (String, c600_command::Revision, usize, Option<String>) {
        let txs = self.layer.store().history_reader().history().unwrap().transactions.len();
        (
            self.layer.snapshot().digest().to_owned(),
            self.layer.revision().clone(),
            txs,
            self.layer.import_checkpoint().map(str::to_owned),
        )
    }
}

#[test]
fn fp9_legacy_archive_and_record_count_fixtures_enforce_inclusive_bounds_and_one_over() {
    // Every FP.9 row in c600-limits-1: inclusive [low, high], refused at low - 1 (when low > 0) and high + 1.
    for &(row, low, high) in &LIMITS {
        assert_eq!(bounds(row), (low, high));
        assert!(charge(row, low as u128).is_ok(), "{row} at low={low}");
        assert!(charge(row, high as u128).is_ok(), "{row} at high={high}");
        if low > 0 {
            let err = charge(row, (low - 1) as u128).unwrap_err();
            assert_eq!(err.code, SIZE, "{row} below low");
            let limit = err.limit.expect("limit metadata");
            assert_eq!(limit.row, row);
            assert_eq!(limit.max, high);
            assert_eq!(limit.attempted, (low - 1).to_string());
        }
        let err = charge(row, high as u128 + 1).unwrap_err();
        assert_eq!(err.code, SIZE, "{row} above high");
        let limit = err.limit.expect("limit metadata");
        assert_eq!(limit.row, row);
        assert_eq!(limit.max, high);
        assert_eq!(limit.attempted, (high as u128 + 1).to_string());
    }

    // Explicitly pin the key legacy and archive count fixtures named in P9-02:
    assert_eq!(bounds("legacy_log_stored"), (1, 16_777_216));
    assert_eq!(bounds("legacy_log_decoded"), (1, 25_165_824));
    assert_eq!(bounds("legacy_log_events"), (0, 10_000));
    assert_eq!(bounds("legacy_log_primitives"), (0, 2_000_000));
    assert_eq!(bounds("archive_events"), (0, 1_000_000));
    assert_eq!(bounds("archive_replay"), (0, 100_000_000));
    assert_eq!(bounds("bundle_members"), (0, 60_000));
    assert_eq!(bounds("bundle_stored"), (0, 2_147_483_648));
    assert_eq!(bounds("bundle_decoded"), (0, 4_294_967_296));
    assert_eq!(bounds("record_stored"), (0, 71_303_168));
    assert_eq!(bounds("record_decoded"), (0, 67_108_864));

    // Word stored_bytes & expand count fixtures: 2,147,483,648 letters (4 GiB) passes stored_bytes; +1 refuses;
    // expand refuses at bound + 1 with exact decimal length and never truncates.
    let word_rec = |len: u128| {
        Json::object([
            ("format", Json::text("c600-word")),
            ("version", Json::Int(1)),
            ("payload", Json::object([("length", Json::text(&len.to_string()))])),
        ])
    };
    assert_eq!(word::stored_bytes(&word_rec(2_147_483_648)).unwrap(), 4_294_967_296);
    let err = word::stored_bytes(&word_rec(2_147_483_649)).unwrap_err();
    assert_eq!(err.code, SIZE);
    assert_eq!(err.limit.unwrap().row, "bundle_decoded");

    let empty_blobs = std::collections::BTreeMap::new();
    let empty_records = std::collections::BTreeMap::new();
    let empty_inv = std::collections::BTreeMap::new();
    let menu = word::Menu { id: "a".repeat(64), order: "b".repeat(64) };
    let store = word::Store { blobs: &empty_blobs, records: &empty_records, inverse: &empty_inv, menu: &menu };
    let err = word::expand(&word_rec(15_800_001), &store, 15_800_000).unwrap_err();
    assert_eq!(err.code, EXPANSION);
    assert_eq!(err.length.as_deref(), Some("15800001"));
}

#[test]
fn journal_frame_16mib_limit_passes_at_bound_and_rolls_back_one_over_unchanged() {
    // Low-level frame scan at exact MAX_PAYLOAD passes; MAX_PAYLOAD + 1 header is rejected as Damaged.
    let max_payload = vec![b'x'; MAX_PAYLOAD];
    let framed = journal::frame(&max_payload);
    let scanned = journal::scan(&framed);
    assert_eq!(scanned.tail, Tail::Clean);
    assert_eq!(scanned.payloads.len(), 1);
    assert_eq!(scanned.payloads[0].len(), MAX_PAYLOAD);

    let over_len = (MAX_PAYLOAD as u32) + 1;
    let mut bad_header = Vec::with_capacity(8);
    bad_header.extend_from_slice(&over_len.to_le_bytes());
    bad_header.extend_from_slice(&(!over_len).to_le_bytes());
    let scanned_bad = journal::scan(&bad_header);
    assert_eq!(scanned_bad.payloads.len(), 0);
    assert_eq!(scanned_bad.tail, Tail::Damaged(0));

    // JournalStore::transact refuses a transaction whose canonical JSON exceeds MAX_PAYLOAD, leaving journal unchanged.
    let k = common::kernel();
    let disk = MemDisk::new();
    let store = JournalStore::create(Box::new(disk.clone())).unwrap();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        Secret::fixed(SECRET),
        store,
        "s-frame",
        k.solved(),
        ProtectedSet::none(),
    );
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let mut frames = HeadlessFrames::new();
    let prev = shell.invoke(&mut layer, "operation.preview", draft_args(&word_recipe(&[1]))).unwrap();
    let Status::Running(id) = prev.status else { panic!("{:?}", prev.status) };
    assert_eq!(layer.run_jobs(), 1);
    frames.present(&mut shell, &mut layer, id).unwrap();
    let exec =
        shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))])).unwrap();
    assert!(matches!(exec.status, Status::Committed(_)));

    let mut tx = layer.store().history_reader().history().unwrap().transactions[0].clone();
    tx.order = 2;
    tx.event = "e-huge".into();
    tx.recipe = Value::String("a".repeat(MAX_PAYLOAD));
    drop(layer);

    disk.end_holder();
    let mut store = JournalStore::open(Box::new(disk.clone())).unwrap();
    let journal_before = c600_session::disk::Disk::read(&mut disk.clone(), "journal").unwrap().unwrap();
    let count_before = store.history_reader().history().unwrap().transactions.len();
    match store.transact(&tx) {
        Fate::RolledBack(err) => assert_eq!(err.code, "PS1:resource_limit.record_too_large"),
        other => panic!("expected RolledBack(record_too_large), got {other:?}"),
    }
    let journal_after = c600_session::disk::Disk::read(&mut disk.clone(), "journal").unwrap().unwrap();
    assert_eq!(journal_before, journal_after, "refused oversized frame must not modify journal");
    assert_eq!(store.history_reader().history().unwrap().transactions.len(), count_before);
}

#[test]
fn mpult_log_without_native_profile_is_refused_on_check_and_export_without_changing_session() {
    let files = MemFiles::new();
    let mut f = fixture(&files);
    f.commit(&[1, 2]);
    let before = f.state_snapshot();

    // Any syntactically valid-looking .log file without a native profile installed on DocumentStore:
    files.put("logs/game.log", b"MPUltimate v1 600-cell-Full 0 0 0\n");

    let check_receipt = f.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/game.log"))]));
    let answer = f.answer(&check_receipt);
    assert_eq!(answer.get("passed"), Some(&Value::Bool(false)));
    let problems = answer.get("problems").and_then(Value::as_array).unwrap();
    assert_eq!(problems[0].get("code").and_then(Value::as_str), Some(c600_command::code::ROW_NOT_BUILT));
    assert_eq!(f.state_snapshot(), before);

    // Attempting to import that failed check is also refused, changing nothing.
    let sha = answer.get("sha256").and_then(Value::as_str).unwrap().to_owned();
    let import_receipt = f.press(
        LOG_IMPORT_ROW,
        json::object([
            ("checked", json::object([("file", text("logs/game.log")), ("sha256", text(&sha))])),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(import_receipt.status.code(), Some(c600_command::code::ROW_NOT_BUILT));
    assert_eq!(f.state_snapshot(), before);

    // An export as MPUlt without a native profile is refused where it is asked: no job, no file.
    let export_receipt = f.press(
        LOG_EXPORT_ROW,
        json::object([
            ("destination", text("logs/out.log")),
            ("format", text(LogFormat::Mpult.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
    );
    assert_eq!(export_receipt.status.code(), Some(c600_command::code::ROW_NOT_BUILT));
    assert_eq!(f.layer.run_jobs(), 0);
    assert!(files.get("logs/out.log").is_none());
    assert_eq!(f.state_snapshot(), before);
}

#[test]
fn jumbling_legacy_and_native_logs_are_refused_by_document_store_without_changing_session() {
    let files = MemFiles::new();
    let mut f = fixture(&files);
    f.commit(&[1]);
    let before = f.state_snapshot();
    let k = common::kernel();
    let solved = k.solved().digest().to_owned();

    // 1) Legacy 0.4 proof log with jumbling model_id
    let jumble_legacy = json::object([
        ("events", Value::Array(vec![])),
        ("final_state", Value::String(solved.clone())),
        ("format", Value::String(c600::FORMAT.into())),
        ("model_id", Value::String("jumbling-model-id".into())),
        ("native_windows_equivalence", Value::Bool(false)),
        ("prefs", json::object([])),
        ("root", Value::String("labelled_identity".into())),
    ]);
    files.put("logs/jumble.c600.json", jumble_legacy.canonical().as_bytes());
    let receipt = f.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/jumble.c600.json"))]));
    let answer = f.answer(&receipt);
    assert_eq!(answer.get("passed"), Some(&Value::Bool(false)));
    let problems = answer.get("problems").and_then(Value::as_array).unwrap();
    assert_eq!(problems[0].get("code").and_then(Value::as_str), Some(c600_kernel::codes::IDENTITY_MISMATCH));
    assert_eq!(f.state_snapshot(), before);

    // 2) Native .c600log with Puzzle::Jumbling identity
    let jumble_id = IdentityBlock {
        puzzle: Puzzle::Jumbling,
        model_id: k.identity().model_id,
        menu_id: Some("a".repeat(64)),
        menu_order: Some("b".repeat(64)),
        contract_rev: Some("jumble-1".into()),
    };
    let bytes = write_log(&Log::new(jumble_id, &solved)).unwrap();
    files.put("logs/jumble.c600log", &bytes);
    let receipt = f.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/jumble.c600log"))]));
    let answer = f.answer(&receipt);
    assert_eq!(answer.get("passed"), Some(&Value::Bool(false)));
    let problems = answer.get("problems").and_then(Value::as_array).unwrap();
    assert_eq!(problems[0].get("code").and_then(Value::as_str), Some(c600_kernel::codes::IDENTITY_MISMATCH));
    assert_eq!(f.state_snapshot(), before);

    // Confirm mpult::FORMAT is imported without unused warnings
    assert_eq!(mpult::FORMAT, "MPUltimate-v1");
}

#[test]
fn end_to_end_native_log_import_256_and_257_steps_from_genesis_and_after_history() {
    let k = common::kernel();

    let make_log_bytes = |commits: usize| -> Vec<u8> {
        let mut rec = Recorder::new(&k);
        for i in 0..commits {
            let letter = if i % 2 == 0 { 1 } else { 2 };
            rec.commit(&word_recipe(&[letter]), "hand", "", None).unwrap();
        }
        write_log(&rec.finish()).unwrap()
    };

    // From genesis: 256 commits succeeds; 257 commits passes check (valid .c600log!) and refuses on import unchanged.
    let files = MemFiles::new();
    files.put("logs/c256.c600log", &make_log_bytes(256));
    files.put("logs/c257.c600log", &make_log_bytes(257));

    let mut f = fixture(&files);
    let r = f.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/c257.c600log"))]));
    let chk_257 = f.answer(&r);
    assert_eq!(chk_257.get("passed"), Some(&Value::Bool(true)), "257-commit .c600log compiles cleanly");
    let sha_257 = chk_257.get("sha256").and_then(Value::as_str).unwrap().to_owned();
    let before = f.state_snapshot();
    let imp_257 = f.press(
        LOG_IMPORT_ROW,
        json::object([
            ("checked", json::object([("file", text("logs/c257.c600log")), ("sha256", text(&sha_257))])),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(imp_257.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(f.state_snapshot(), before, "refused 257-step import changed nothing");

    let r = f.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/c256.c600log"))]));
    let chk_256 = f.answer(&r);
    assert_eq!(chk_256.get("passed"), Some(&Value::Bool(true)));
    let sha_256 = chk_256.get("sha256").and_then(Value::as_str).unwrap().to_owned();
    let imp_256 = f.press(
        LOG_IMPORT_ROW,
        json::object([
            ("checked", json::object([("file", text("logs/c256.c600log")), ("sha256", text(&sha_256))])),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert!(matches!(imp_256.status, Status::Committed(_)), "{:?}", imp_256.status);
    assert_eq!(f.layer.snapshot().digest(), chk_256.get("state").and_then(Value::as_str).unwrap());

    // After a 10-commit history: 246 commits (10 + 246 = 256) succeeds; 247 commits (10 + 247 = 257) refuses unchanged.
    let files2 = MemFiles::new();
    files2.put("logs/c246.c600log", &make_log_bytes(246));
    files2.put("logs/c247.c600log", &make_log_bytes(247));
    let mut f2 = fixture(&files2);
    for i in 0..10 {
        f2.commit(&[if i % 2 == 0 { 3 } else { 4 }]);
    }
    let before2 = f2.state_snapshot();
    let r = f2.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/c247.c600log"))]));
    let chk_247 = f2.answer(&r);
    assert_eq!(chk_247.get("passed"), Some(&Value::Bool(true)));
    let sha_247 = chk_247.get("sha256").and_then(Value::as_str).unwrap().to_owned();
    let imp_247 = f2.press(
        LOG_IMPORT_ROW,
        json::object([
            ("checked", json::object([("file", text("logs/c247.c600log")), ("sha256", text(&sha_247))])),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(imp_247.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(f2.state_snapshot(), before2, "refused 10+247 import changed nothing");

    let r = f2.job_receipt(LOG_CHECK_ROW, json::object([("file", text("logs/c246.c600log"))]));
    let chk_246 = f2.answer(&r);
    assert_eq!(chk_246.get("passed"), Some(&Value::Bool(true)));
    let sha_246 = chk_246.get("sha256").and_then(Value::as_str).unwrap().to_owned();
    let imp_246 = f2.press(
        LOG_IMPORT_ROW,
        json::object([
            ("checked", json::object([("file", text("logs/c246.c600log")), ("sha256", text(&sha_246))])),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert!(matches!(imp_246.status, Status::Committed(_)), "{:?}", imp_246.status);
    assert_eq!(f2.layer.snapshot().digest(), chk_246.get("state").and_then(Value::as_str).unwrap());
}
