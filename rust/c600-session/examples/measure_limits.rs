//! Measures journal, reopening, native `.c600log` export and `file.log.import` across solve sizes and shapes.
//!
//! Usage:
//!   measure_limits <phase> <turns> <commits> <work_dir>
//! Phases:
//!   journal  Create a new session in `<work_dir>/session` and commit `<turns>` legal turns across `<commits>` commits.
//!   reopen   Reopen `<work_dir>/session` through `JournalStore::open` and `CommandLayer::open`.
//!   export   Open `<work_dir>/session` and run `file.log.export` to `<work_dir>/files/export.c600log`.
//!   import   Create a fresh session in `<work_dir>/import_session` and run `file.log.check` + `file.log.import` on
//!            `<work_dir>/files/export.c600log`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use c600_command::{
    draft_args, Caller, CommandLayer, Completion, Direction, HeadlessFrames, LogFormat, Receipt, Secret, Shell, Status,
    Table, LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW, WHOLE_SESSION,
};
use c600_kernel::archive::gunzip;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectedSet, GENERATORS};
use c600_session::disk::FsDisk;
use c600_session::documents::{session_log, DocumentStore, FsFiles};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [9; 32];
const SESSION_FILE: &str = "live.c600log";
const EXPORT_FILE: &str = "export.c600log";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets")
}

/// Deterministic PRNG (xorshift64) producing legal 600-cell-Full turns in ±1..±1200 without immediate cancellation.
struct LegalTurns {
    state: u64,
    prev: i64,
}

impl LegalTurns {
    fn new(seed: u64) -> Self {
        Self { state: if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed }, prev: 0 }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn next_turn(&mut self) -> i64 {
        let max_gen = GENERATORS as u64; // 1200 positive generators, ±1..±1200
        loop {
            let r = self.next_u64();
            let mag = (r % max_gen) as i64 + 1;
            let sign = if (r >> 32) & 1 == 0 { 1 } else { -1 };
            let turn = mag * sign;
            if turn != -self.prev {
                self.prev = turn;
                return turn;
            }
        }
    }

    fn word_recipe(&mut self, count: usize) -> Value {
        let mut moves = Vec::with_capacity(count);
        for _ in 0..count {
            moves.push(Value::Int(self.next_turn()));
        }
        Value::Array(vec![json::object([("kind", text("word")), ("moves", Value::Array(moves))])])
    }
}

fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total += dir_bytes(&path);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn journal_payload_bytes(journal_path: &Path) -> u64 {
    let Ok(bytes) = fs::read(journal_path) else {
        return 0;
    };
    let mut at = 0usize;
    let mut decoded = 0u64;
    while at + 8 <= bytes.len() {
        let len = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let comp = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        if comp != !len || at + 8 + len as usize + 32 > bytes.len() {
            break;
        }
        decoded += len as u64;
        at += 8 + len as usize + 32;
    }
    decoded
}

fn run_doc_job(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, row: &str, args: Value) -> Receipt {
    let started = shell.invoke(layer, row, args).expect("job row invokes");
    match started.status {
        Status::Running(_) => {
            assert_eq!(layer.run_jobs(), 1);
            layer.kernel_outcome(&Caller::Shell, &started.command, &started.request)
        }
        _ => started,
    }
}

fn doc_answer(layer: &CommandLayer<JournalStore>, receipt: &Receipt) -> Option<Value> {
    match &receipt.status {
        Status::Completed(Completion { result: Some(result), .. }) => layer.document_result(&result.digest).cloned(),
        _ => None,
    }
}

fn phase_journal(kernel: Arc<Kernel>, turns: usize, commits: usize, work_dir: &Path) {
    let session_dir = work_dir.join("session");
    if session_dir.exists() {
        fs::remove_dir_all(&session_dir).expect("clean session dir");
    }
    let store =
        JournalStore::create(Box::new(FsDisk::new(&session_dir).expect("create FsDisk"))).expect("create JournalStore");
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08(),
        Secret::fixed(SECRET),
        store,
        "measure",
        kernel.solved(),
        ProtectedSet::none(),
    );
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let mut frames = HeadlessFrames::new();
    let mut gen = LegalTurns::new(0xC600_600_C311u64 ^ (turns as u64) ^ ((commits as u64) << 20));

    let base = turns / commits;
    let rem = turns % commits;

    let t0 = Instant::now();
    for i in 0..commits {
        let len = base + usize::from(i < rem);
        let recipe = gen.word_recipe(len);
        let preview = shell.invoke(&mut layer, "operation.preview", draft_args(&recipe)).expect("preview");
        let Status::Running(id) = preview.status else {
            eprintln!("PHASE=journal STATUS=refused_preview DETAIL={:?}", preview.status);
            return;
        };
        assert_eq!(layer.run_jobs(), 1);
        frames.present(&mut shell, &mut layer, id).expect("present");
        let exec = shell
            .invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
            .expect("execute");
        if !matches!(exec.status, Status::Committed(_)) {
            eprintln!("PHASE=journal STATUS=refused_execute COMMIT={i} DETAIL={:?}", exec.status);
            return;
        }
    }
    let elapsed_ms = t0.elapsed().as_millis();
    let _ = Direction::Undo; // keep import clean
    drop(layer);

    let disk_bytes = dir_bytes(&session_dir);
    let journal_file_bytes = fs::metadata(session_dir.join("journal")).map(|m| m.len()).unwrap_or(0);
    let decoded_bytes = journal_payload_bytes(&session_dir.join("journal"));
    println!(
        "PHASE=journal TURNS={turns} COMMITS={commits} STATUS=ok DISK_BYTES={disk_bytes} JOURNAL_BYTES={journal_file_bytes} DECODED_BYTES={decoded_bytes} TIME_MS={elapsed_ms}"
    );
}

fn phase_reopen(kernel: Arc<Kernel>, turns: usize, commits: usize, work_dir: &Path) {
    let session_dir = work_dir.join("session");
    let t0 = Instant::now();
    let store =
        JournalStore::open(Box::new(FsDisk::new(&session_dir).expect("open FsDisk"))).expect("open JournalStore");
    let layer = CommandLayer::open(kernel, Table::h08(), Secret::fixed(SECRET), store).expect("reopen CommandLayer");
    let elapsed_ms = t0.elapsed().as_millis();
    let head = layer.revision().head.clone();
    let digest = layer.snapshot().digest().to_owned();
    drop(layer);

    let disk_bytes = dir_bytes(&session_dir);
    let decoded_bytes = journal_payload_bytes(&session_dir.join("journal"));
    println!(
        "PHASE=reopen TURNS={turns} COMMITS={commits} STATUS=ok HEAD={head} DIGEST={digest} DISK_BYTES={disk_bytes} DECODED_BYTES={decoded_bytes} TIME_MS={elapsed_ms}"
    );
}

fn phase_export(kernel: Arc<Kernel>, turns: usize, commits: usize, work_dir: &Path) {
    let session_dir = work_dir.join("session");
    let files_dir = work_dir.join("files");
    fs::create_dir_all(&files_dir).expect("create files dir");

    let store =
        JournalStore::open(Box::new(FsDisk::new(&session_dir).expect("open FsDisk"))).expect("open JournalStore");
    let reader = store.history_reader();
    let reader2 = store.history_reader();
    let mut layer =
        CommandLayer::open(kernel.clone(), Table::h08(), Secret::fixed(SECRET), store).expect("open CommandLayer");
    let service = DocumentStore::new(
        kernel.clone(),
        Table::h08(),
        reader,
        Box::new(FsFiles::new(&files_dir).expect("the files folder opens")),
        SESSION_FILE,
    );
    layer.set_documents(Box::new(service));
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");

    let t0 = Instant::now();
    let receipt = run_doc_job(
        &mut layer,
        &mut shell,
        LOG_EXPORT_ROW,
        json::object([
            ("destination", text(EXPORT_FILE)),
            ("format", text(LogFormat::Log.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
    );
    let elapsed_ms = t0.elapsed().as_millis();

    match &receipt.status {
        Status::Completed(_) => {
            let export_path = files_dir.join(EXPORT_FILE);
            let stored = fs::read(&export_path).expect("read exported file");
            let decoded_len = if stored.starts_with(&[0x1f, 0x8b]) {
                gunzip(&stored, c600_log::wire::RECORD_DECODED).expect("gunzip exported").len()
            } else {
                stored.len()
            };
            println!(
                "PHASE=export TURNS={turns} COMMITS={commits} STATUS=ok DISK_BYTES={} DECODED_BYTES={} TIME_MS={elapsed_ms}",
                stored.len(),
                decoded_len
            );
        }
        Status::Failed(err) | Status::Refused(err) => {
            // Also measure exact decoded JSON bytes of the log record when refused for size.
            let decoded_len = reader2
                .history()
                .ok()
                .and_then(|h| session_log(&kernel, &Table::h08(), &h).ok())
                .and_then(|log| c600_log::record(&log).ok())
                .and_then(|val| c600_log::wire::json_bytes(&val).ok())
                .map(|b| b.len())
                .unwrap_or(0);
            println!(
                "PHASE=export TURNS={turns} COMMITS={commits} STATUS=refused CODE={} DETAIL={:?} DISK_BYTES=0 DECODED_BYTES={decoded_len} TIME_MS={elapsed_ms}",
                err.code, err.detail
            );
        }
        other => {
            println!("PHASE=export TURNS={turns} COMMITS={commits} STATUS=other DETAIL={other:?} TIME_MS={elapsed_ms}");
        }
    }
}

fn phase_import(kernel: Arc<Kernel>, turns: usize, commits: usize, work_dir: &Path) {
    let files_dir = work_dir.join("files");
    let export_path = files_dir.join(EXPORT_FILE);
    if !export_path.exists() {
        println!("PHASE=import TURNS={turns} COMMITS={commits} STATUS=skipped REASON=no_export_file");
        return;
    }
    let stored = fs::read(&export_path).expect("read export");
    let disk_bytes = stored.len();
    let decoded_bytes = if stored.starts_with(&[0x1f, 0x8b]) {
        gunzip(&stored, c600_log::wire::RECORD_DECODED).map(|b| b.len()).unwrap_or(0)
    } else {
        stored.len()
    };
    drop(stored);

    let import_dir = work_dir.join("import_session");
    if import_dir.exists() {
        fs::remove_dir_all(&import_dir).expect("clean import session dir");
    }
    let store =
        JournalStore::create(Box::new(FsDisk::new(&import_dir).expect("create FsDisk"))).expect("create JournalStore");
    let reader = store.history_reader();
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08(),
        Secret::fixed(SECRET),
        store,
        "import_target",
        kernel.solved(),
        ProtectedSet::none(),
    );
    let service = DocumentStore::new(
        kernel,
        Table::h08(),
        reader,
        Box::new(FsFiles::new(&files_dir).expect("the files folder opens")),
        SESSION_FILE,
    );
    layer.set_documents(Box::new(service));
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");

    let t_check = Instant::now();
    let check_receipt = run_doc_job(&mut layer, &mut shell, LOG_CHECK_ROW, json::object([("file", text(EXPORT_FILE))]));
    let check_ms = t_check.elapsed().as_millis();
    let Some(answer) = doc_answer(&layer, &check_receipt) else {
        println!(
            "PHASE=import TURNS={turns} COMMITS={commits} STATUS=check_failed DETAIL={:?} DISK_BYTES={disk_bytes} DECODED_BYTES={decoded_bytes} CHECK_MS={check_ms}",
            check_receipt.status
        );
        return;
    };
    let passed = answer.get("passed") == Some(&Value::Bool(true));
    let sha256 = answer.get("sha256").and_then(Value::as_str).unwrap_or("").to_owned();
    if !passed {
        println!(
            "PHASE=import TURNS={turns} COMMITS={commits} STATUS=check_not_passed PROBLEMS={:?} DISK_BYTES={disk_bytes} DECODED_BYTES={decoded_bytes} CHECK_MS={check_ms}",
            answer.get("problems")
        );
        return;
    }

    let t_imp = Instant::now();
    let imp_receipt = shell
        .invoke(
            &mut layer,
            LOG_IMPORT_ROW,
            json::object([
                ("checked", json::object([("file", text(EXPORT_FILE)), ("sha256", text(&sha256))])),
                ("confirm", Value::Bool(true)),
            ]),
        )
        .expect("import invoke");
    let imp_ms = t_imp.elapsed().as_millis();
    let total_ms = check_ms + imp_ms;
    match &imp_receipt.status {
        Status::Committed(_) => {
            println!(
                "PHASE=import TURNS={turns} COMMITS={commits} STATUS=ok DISK_BYTES={disk_bytes} DECODED_BYTES={decoded_bytes} CHECK_MS={check_ms} IMPORT_MS={imp_ms} TIME_MS={total_ms}"
            );
        }
        Status::Refused(err) | Status::Failed(err) => {
            println!(
                "PHASE=import TURNS={turns} COMMITS={commits} STATUS=refused CODE={} DETAIL={:?} DISK_BYTES={disk_bytes} DECODED_BYTES={decoded_bytes} CHECK_MS={check_ms} IMPORT_MS={imp_ms} TIME_MS={total_ms}",
                err.code, err.detail
            );
        }
        other => {
            println!(
                "PHASE=import TURNS={turns} COMMITS={commits} STATUS=other DETAIL={other:?} CHECK_MS={check_ms} IMPORT_MS={imp_ms} TIME_MS={total_ms}"
            );
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 5 {
        eprintln!("usage: measure_limits <journal|reopen|export|import> <turns> <commits> <work_dir>");
        std::process::exit(2);
    }
    let phase = args[1].as_str();
    let turns: usize = args[2].parse().expect("turns");
    let commits: usize = args[3].parse().expect("commits");
    let work_dir = PathBuf::from(&args[4]);

    let kernel = Arc::new(Kernel::load(&assets_dir()).expect("load kernel"));
    match phase {
        "journal" => phase_journal(kernel, turns, commits, &work_dir),
        "reopen" => phase_reopen(kernel, turns, commits, &work_dir),
        "export" => phase_export(kernel, turns, commits, &work_dir),
        "import" => phase_import(kernel, turns, commits, &work_dir),
        other => {
            eprintln!("unknown phase: {other}");
            std::process::exit(2);
        }
    }
}
