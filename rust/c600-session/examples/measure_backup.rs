//! Release fixture generation and measurement. Run "make" once on an unused folder,
//! then "measure" on that folder in a new process. Report process peak separately.
use c600_command::{draft_args, CommandLayer, HeadlessFrames, Secret, Shell, Status, Table};
use c600_kernel::{
    json::{self, Value},
    Kernel, ProtectedSet, GENERATORS,
};
use c600_session::{disk::FsDisk, JournalStore};
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
const SECRET: [u8; 32] = [9; 32];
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
// Synthetic fixture provenance. Only the command path and its stored recipe are measured.
struct Fixture;
impl c600_command::Provenance for Fixture {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, c600_command::Error> {
        Ok("fixture".into())
    }
}
fn phase_journal(kernel: Arc<Kernel>, turns: usize, commits: usize, work_dir: &Path, macros: bool) {
    fs::create_dir(work_dir).expect("make needs an unused folder");
    let session_dir = work_dir.join("session");
    let store =
        JournalStore::create(Box::new(FsDisk::new(&session_dir).expect("create FsDisk"))).expect("create JournalStore");
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08().with_drafts(),
        Secret::fixed(SECRET),
        store,
        "measure",
        kernel.solved(),
        ProtectedSet::none(),
    );
    if macros {
        layer.set_provenance(Box::new(Fixture));
    }
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let mut frames = HeadlessFrames::new();
    let mut gen = LegalTurns::new(0xC600_600_C311u64 ^ (turns as u64) ^ ((commits as u64) << 20));

    let base = turns / commits;
    let rem = turns % commits;

    let t0 = Instant::now();
    for i in 0..commits {
        let len = base + usize::from(i < rem);
        let recipe = gen.word_recipe(len);
        let mut args = draft_args(&recipe);
        if macros && i % 10 == 0 {
            let name = format!("block{i}");
            let saved = shell
                .invoke(
                    &mut layer,
                    c600_command::MACRO_SAVE_ROW,
                    json::object([
                        ("name", text(&name)),
                        ("confirm", Value::Bool(true)),
                        ("word", json::object([("recipe", recipe)])),
                    ]),
                )
                .unwrap();
            assert_eq!(saved.status.code(), None, "{:?}", saved.status);
            if i == 0 {
                let added = shell
                    .invoke(
                        &mut layer,
                        "macro.add",
                        json::object([
                            ("phase", text("Core")),
                            ("macro", json::object([("record", text("macro/block0")), ("version", Value::Int(1))])),
                        ]),
                    )
                    .unwrap();
                assert_eq!(added.status.code(), None, "{:?}", added.status);
                args = json::object([("draft", c600_command::solving::draft_ref())]);
            }
        }
        let preview = shell.invoke(&mut layer, "operation.preview", args).expect("preview");
        let Status::Running(id) = preview.status else {
            panic!("preview refused: {:?}", preview.status);
        };
        assert_eq!(layer.run_jobs(), 1);
        frames.present(&mut shell, &mut layer, id).expect("present");
        let exec = shell
            .invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
            .expect("execute");
        if !matches!(exec.status, Status::Committed(_)) {
            panic!("commit {i} refused: {:?}", exec.status);
        }
    }
    println!("generated {turns} turns / {commits} commits in {:?}", t0.elapsed());
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let kernel = Arc::new(Kernel::load(&assets_dir()).unwrap());
    let path = Path::new(&args[2]);
    match args[1].as_str() {
        "make" => {
            let macros = args[3] == "macros";
            let n = if macros { 200 } else { args[3].parse().unwrap() };
            let turns = match n {
                200 => 5_000_000,
                900 => 15_800_000,
                _ => panic!("use 200 or 900"),
            };
            phase_journal(kernel, turns, n, path, macros);
        }
        "measure" | "baseline" => measure(&kernel, path, args[1] == "baseline"),
        _ => panic!("use make <folder> <200|900|macros> or baseline|measure <folder>"),
    }
}

// Run in a separate process for each size. Peak working set includes loading the
// live store, which already owns the decoded transactions before capture starts.
fn measure(kernel: &Kernel, path: &Path, baseline: bool) {
    use c600_session::persist::backup::{Backup, Fs, Phase};
    use std::sync::atomic::{AtomicBool, Ordering};
    let source = path.join("session");
    let dest = path.join("solve.zip");
    let stage = path.join(format!("stage-{}", std::process::id()));
    let store = JournalStore::open(Box::new(FsDisk::existing(&source))).unwrap();
    let reader = store.history_reader();
    if baseline {
        std::hint::black_box(&reader);
        println!("store opened");
        return;
    }
    let disk = Fs::default();
    let backup = Backup::new(kernel, None, &disk);
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let manifest = backup.write(&reader, &source, &dest, &mut |_| {}, &stop).unwrap();
    let write = start.elapsed();
    let start = Instant::now();
    fs::create_dir(&stage).expect("measure needs a fresh stage");
    assert_eq!(backup.unpack(&dest, &stage, &mut |_| {}, &stop).unwrap(), manifest);
    let unpack = start.elapsed();
    let cancel = path.join("stopped.zip");
    assert!(!cancel.exists());
    let mut sent = None;
    std::thread::scope(|scope| {
        let mut sender = None;
        let error = backup
            .write(
                &reader,
                &source,
                &cancel,
                &mut |p| {
                    if p.phase == Phase::Write && p.members == 1 {
                        sender = Some(scope.spawn(|| {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                            let at = Instant::now();
                            stop.store(true, Ordering::Release);
                            at
                        }));
                    }
                },
                &stop,
            )
            .unwrap_err();
        let answered = Instant::now();
        assert_eq!(error.code, c600_command::code::BY_USER);
        sent = Some(answered.duration_since(sender.unwrap().join().unwrap()));
    });
    assert!(!cancel.exists());
    let payload = manifest.get("payload").unwrap();
    println!(
        "actions={} replay={} bytes={} write_with_verify={write:?} unpack={unpack:?} stop={:?}",
        payload.get("actions").unwrap().as_text().unwrap(),
        payload.get("replay").unwrap().as_text().unwrap(),
        dest.metadata().unwrap().len(),
        sent.unwrap()
    );
}
