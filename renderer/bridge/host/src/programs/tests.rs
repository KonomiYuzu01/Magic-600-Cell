//! K2 P6: the ends of runs that the C interface cannot reach. A row that the layer fences is of the `view` kind, which no
//! program's row is, and only this crate sees the threads. The runs' child is `sort`, which reads its input and never
//! answers a runtime's greeting, so each run goes on until something stops it. `renderer/bridge/editor/tests/tool.rs` runs
//! the real child.

use std::path::PathBuf;
use std::time::Instant;

use c600_command::assistance::{journal_rows, summary_under};
use c600_command::table::Kind;
use c600_command::{HeadlessFrames, Overlay, Registration, JOB_STOP_ROW};
use c600_digest::sha256;
use c600_module::{resolve, Manifest};

use super::*;
use crate::preload::load_exact;
use crate::turns::{Opening, Puzzle};

const SOURCE: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command shown() -> Word effects [] {\n    return word[1, 3];\n}\n";
const ROW: &str = "tool.mine.shown";
/// Far below the start timeout of 60 s, which would end a silent child too, and far above what a stop takes on a busy
/// machine.
const SOON: Duration = Duration::from_secs(20);

/// A session with Jumble off in a fresh folder beside the test program (never %TEMP%), whose installed program's runtime
/// never answers, and the bench of its host.
fn open(name: &str) -> (Turns, Bench, PathBuf) {
    let program = std::env::current_exe().expect("the test program");
    let folder = program.with_file_name(format!("p6-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let turns = session(&folder, |opening| Turns::create(opening, Puzzle::JumbleOff).expect("the session opens"));
    let (turns, bench) = begun(turns);
    (turns, bench, folder)
}

/// The session in `folder`, as `open` opens it.
fn session(folder: &Path, open: impl FnOnce(Opening<'_>) -> Turns) -> Turns {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = checkout.join("assets");
    open(Opening {
        kernel: Arc::new(Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder,
        menu_file: &checkout.join("research/jumbling/fixtures/wj-I_a.json"),
        overlay: None,
        disk: None,
    })
}

/// The session as its host begins it, with the program installed, and the bench of its host.
fn begun(mut turns: Turns) -> (Turns, Bench) {
    turns.follow();
    let bench = Bench::default();
    turns.programs.begin(&bench);

    let manifest = Manifest {
        module: "mine".into(),
        edition: "6cs-1".into(),
        source: sha256(SOURCE.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", SOURCE.as_bytes());
    let lock = resolve(&manifest, &files).expect("the lock").bytes();
    let entry = Entry {
        module: "mine".into(),
        function: "shown".into(),
        author: Author::Own,
        profile: Profile::Solving,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let checked = modules(&HostPolicy::v1()).check(&manifest, &lock, &files, &[entry]).expect("the program checks");
    let utf8 = |bytes: Vec<u8>| text(String::from_utf8(bytes).unwrap());
    let bundle = json::object([
        ("module", text("mine")),
        ("entries", Json::Array(vec![text("shown")])),
        ("author", text("own")),
        ("closure", text(hex(&checked.digest))),
        ("file", text("src/root.6cs")),
        ("manifest", utf8(manifest)),
        ("lock", utf8(lock)),
        ("text", text(SOURCE)),
    ]);
    bench.lock().document.tell(Some(&sha256_hex(SOURCE.as_bytes())), Author::Own, Vec::new());
    turns.programs.install(&bundle, "sort").expect("the program is installed");
    (turns, bench)
}

/// Invokes the program's row; its job, command and request.
fn invoke(turns: &mut Turns) -> (u64, String, String) {
    let receipt = turns.invoke(ROW, json::object([])).expect("the row");
    let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
    (job, receipt.command, receipt.request)
}

/// Cancels the job `job` ("Stop").
fn cancel(turns: &mut Turns, job: u64) {
    turns.invoke(JOB_STOP_ROW, json::object([("job", Json::Int(job as i64))])).expect("the cancel");
}

/// Brings the programs up to date, as a frame does, until `done`.
fn until(turns: &mut Turns, what: &str, mut done: impl FnMut(&Turns) -> bool) {
    let deadline = Instant::now() + SOON;
    loop {
        turns.run_jobs().expect("the jobs run");
        if done(turns) {
            return;
        }
        assert!(Instant::now() < deadline, "{what}: no end");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until every thread of the programs has returned by itself.
fn returned(bench: &Bench) {
    let deadline = Instant::now() + SOON;
    while !bench.lock().workers.iter().all(Worker::finished) {
        assert!(Instant::now() < deadline, "a thread is left");
        thread::sleep(Duration::from_millis(5));
    }
}

fn flies(turns: &Turns, job: u64) -> bool {
    turns.programs.flight.as_ref().is_some_and(|flight| flight.job == job)
}

/// A newer job of a running row fences the run (LI.23): the run is stopped and reported once, and the newest job runs
/// next, with its own command and request. A job that was fenced before it ran never does.
#[test]
fn a_fenced_run_is_reported_once_and_its_replacement_runs() {
    let (mut turns, bench, folder) = open("fenced");
    let overlay = Overlay { module: "mine".into(), entry: "shown".into() };
    let layer = turns.layer().unwrap();
    layer.register_overlay_with(ROW, Kind::View, &[], overlay, Registration::labelled("Shown")).expect("a view row");
    let first = invoke(&mut turns);
    until(&mut turns, "the first run", |turns| flies(turns, first.0));

    let skipped = invoke(&mut turns);
    let last = invoke(&mut turns);
    until(&mut turns, "the replacement", |turns| flies(turns, last.0));
    let flight = turns.programs.flight.as_ref().unwrap();
    assert_eq!((&flight.command, &flight.request), (&last.1, &last.2), "the replacement has its own request");
    let run = turns.programs.run.as_ref().unwrap();
    assert_eq!((run.job, run.status), (last.0, "running"));

    // Each earlier command has one end, and the layer holds neither job.
    let steps = turns.take_steps();
    for (job, command, request) in [first, skipped] {
        let ends = steps.iter().filter(|step| step.command.as_ref() == Some(&command)).count();
        assert_eq!(ends, 1, "job {job}");
        let status = turns.layer().unwrap().outcome(&command, &request).expect("its receipt").status;
        assert!(matches!(status, Status::Cancelled(_)), "{status:?}");
        assert!(turns.finish_job(job, Err(cancelled())).is_none());
    }

    // The solver's cancel ends the last one, and nothing waits any more.
    cancel(&mut turns, last.0);
    until(&mut turns, "the cancelled run", |turns| turns.programs.flight.is_none());
    assert_eq!(turns.programs.run.as_ref().map(|run| run.status), Some("cancelled"));
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(folder);
}

/// The blocks of the session's word commits in order, and the summary that its journal and the blocks it keeps give.
fn origins(turns: &mut Turns) -> (Vec<Option<String>>, Vec<u8>) {
    let layer = turns.layer().unwrap();
    let history = layer.store().history_reader().history().expect("the journal reads");
    let (genesis, rows) = (&history.genesis, journal_rows(&history.transactions));
    let admitted = ["forked_built_in", "own"].map(str::to_owned).into();
    let summary = summary_under(&genesis.session, genesis.epoch, &rows, &[], "policy", &admitted, layer.blocks());
    let commits = history.transactions.iter().filter(|action| action.commits_word());
    (commits.map(|action| action.block.clone()).collect(), summary)
}

/// The programs keep a run's blocks in the reader that the session's layer asks, in a created session as in one that is
/// opened again: a word whose part the run kept is admitted, and its preview names the part's class too. The solver's
/// commit keeps the word's block in the journal: the same word of two tools has two origins, and the summary after each
/// reopen has the same bytes.
#[test]
fn a_session_admits_a_word_by_the_blocks_that_its_run_kept() {
    let (mut turns, _bench, folder) = open("reader");
    let block = |entry: &str, author: Author, parts: &[[u8; 32]]| {
        let producer = provenance::Producer {
            contract: contract(),
            checker: Some(checker()),
            author,
            module: sha256(SOURCE.as_bytes()),
            entry: entry.into(),
            profile: Profile::Solving,
        };
        provenance::canonical(&provenance::program(&producer, false, parts))
    };
    let finish = |turns: &mut Turns, whole: &str| {
        invoke(turns);
        let layer = turns.layer().unwrap();
        let job = layer.take_program_job().expect("the row's job");
        let word = RunWord {
            command: job.command.clone(),
            revision: job.revision.clone(),
            profile: layer.profile(),
            letters: vec![1, 3],
            block: whole.to_owned(),
        };
        turns.finish_run(job.job, Json::Null, word).expect("the run's end").preview
    };
    let mut words = Vec::new();
    for tool in ["first", "second"] {
        let part = block(&format!("a part of the {tool}"), Author::ForkedBuiltIn, &[]);
        let whole = String::from_utf8(block(tool, Author::Own, &[sha256(&part)])).unwrap();
        turns.register_row("mine", "shown", "Shown", None).expect("the row");
        let refused = finish(&mut turns, &whole).expect_err("a word with a part that nobody keeps");
        assert_eq!(refused.code, NOT_GRANTED, "{refused:?}");

        let mut store = RunStore::default();
        store.keep(&part);
        turns.programs.reader.as_ref().expect("the session's reader").keep_run(&store);
        let id = finish(&mut turns, &whole).expect("a preview");
        let shown = turns.layer().unwrap().preview().filter(|shown| shown.id == id).expect("the pending preview");
        let classes = shown.source.as_ref().and_then(|label| label.get("classes")).expect("the label's classes");
        assert_eq!(classes, &Json::Array(vec![text("forked_built_in"), text("own")]));

        // The settle interval of a run's preview (ADR-D01.9), then the solver's press.
        let frame = HeadlessFrames::new().built_in(shown);
        assert_eq!(turns.present(&frame).expect("the frame"), Some(id));
        thread::sleep(Duration::from_millis(300));
        let args = json::object([("preview", Json::Int(id as i64))]);
        let receipt = turns.invoke("operation.execute", args).expect("the commit row");
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        words.push(Some(whole));
        let written = origins(&mut turns);
        assert_eq!(written.0, words);
        drop(turns);
        turns = begun(session(&folder, |opening| Turns::resume(opening).expect("the reopened session"))).0;
        assert_eq!(origins(&mut turns), written);
    }
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// Neither a frame nor the end of a session waits for a run that is being stopped, however long its process takes to end.
/// The test holds the lock that a stop holds meanwhile, so the run cannot end before both are over.
#[test]
fn nothing_waits_for_a_run_that_is_stopped() {
    let (mut turns, bench, folder) = open("slow");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    let run = invoke(&mut turns).0;
    until(&mut turns, "the run", |turns| flies(turns, run));
    let stop = turns.programs.flight.as_ref().unwrap().stop.clone();
    cancel(&mut turns, run);
    stop.ask();
    let slow = stop.lock();
    let (over, both) = mpsc::channel();
    let frames = thread::spawn(move || {
        turns.run_jobs().expect("the jobs run");
        drop(turns);
        let _ = over.send(());
    });
    both.recv_timeout(SOON).expect("a frame or the session's end waits for the run");
    drop(slow);
    frames.join().unwrap();
    returned(&bench);
    let _ = std::fs::remove_dir_all(folder);
}

/// The run of a closed session ends by itself, the next run takes over what has ended, and the host's end stops the run in
/// progress and joins every thread at once.
#[test]
fn no_thread_of_a_run_is_left() {
    let (mut turns, bench, folder) = open("threads");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    let run = invoke(&mut turns).0;
    until(&mut turns, "the run", |turns| flies(turns, run));
    drop(turns);
    returned(&bench);
    let _ = std::fs::remove_dir_all(folder);

    let (mut turns, bench, folder) = open("threads-end");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    let first = invoke(&mut turns).0;
    until(&mut turns, "the first run", |turns| flies(turns, first));
    cancel(&mut turns, first);
    until(&mut turns, "the cancelled run", |turns| turns.programs.flight.is_none());
    returned(&bench);
    let last = invoke(&mut turns).0;
    until(&mut turns, "the last run", |turns| flies(turns, last));
    assert_eq!(bench.lock().workers.len(), 1, "the last run joins what had ended");
    let stop = turns.programs.flight.as_ref().unwrap().stop.clone();
    drop(turns);
    bench.close();
    assert_eq!((bench.lock().workers.len(), stop.lock().ended), (0, true), "the run has ended");
    let _ = std::fs::remove_dir_all(folder);
}
