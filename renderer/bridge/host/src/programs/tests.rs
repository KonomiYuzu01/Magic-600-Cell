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
use c600_overlay::kernel::{LIST, LIST_PART, RECORD};
use c600_session::documents::keeper::Pace;

use super::*;
use crate::evidence;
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

/// As `open`, in a packaged program whose files were checked and whose language runtime is a copy of `sort`: the session,
/// its bench, the runtime's binary and the folder of the package, which holds the session too.
fn open_packaged(name: &str) -> (Turns, Bench, PathBuf, PathBuf) {
    let program = std::env::current_exe().expect("the test program");
    let build = program.with_file_name(format!("p6-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&build);
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let sort = PathBuf::from(std::env::var_os("SystemRoot").expect("Windows")).join("System32/sort.exe");
    let mut files = vec![
        ("engine", "native/sa2_interop.dll".to_owned(), None),
        ("engine", "native/draw_vs.dxil".to_owned(), None),
        ("host libraries", "host/c600_shell_host.dll".to_owned(), None),
        ("host libraries", "lx4/c600_shell_lx4.dll".to_owned(), None),
        ("host libraries", "editor/c600_shell_editor.dll".to_owned(), None),
        ("language runtime", "runtime/c600-runtime.exe".to_owned(), Some(sort)),
        ("twist menu", "menu/wj-I_a.json".to_owned(), Some(checkout.join("research/jumbling/fixtures/wj-I_a.json"))),
    ];
    for entry in std::fs::read_dir(checkout.join("assets")).expect("the model's files") {
        let path = entry.expect("a model file").path();
        files.push(("model files", format!("assets/{}", path.file_name().unwrap().to_str().unwrap()), Some(path)));
    }
    let listed = files.iter().map(|(part, name, source)| {
        let path = build.join(name);
        let bytes = source.as_ref().map_or_else(|| name.as_bytes().to_vec(), |source| std::fs::read(source).unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &bytes).unwrap();
        json::object([("part", text(*part)), ("path", text(name.clone())), ("sha256", text(sha256_hex(&bytes)))])
    });
    let list = json::object([
        ("files", Json::Array(listed.collect())),
        ("format", text("magic600-kernel-files")),
        ("version", Json::Int(1)),
    ])
    .canonical();
    let digest = sha256_hex(list.as_bytes());
    let identity = sha256_hex(json::object([(LIST_PART, text(digest.clone()))]).canonical().as_bytes());
    let part = json::object([("path", text(LIST)), ("sha256", text(digest))]);
    let record = json::object([
        ("format", text("magic600-c9-product-build-v1")),
        ("identity", text(format!("c9-product-{}", &identity[..16]))),
        ("parts", json::object([(LIST_PART, part)])),
    ]);
    std::fs::write(build.join(LIST), list).unwrap();
    std::fs::write(build.join(RECORD), record.canonical()).unwrap();

    let assets = build.join("assets");
    let kernel = Arc::new(Kernel::load(&assets).expect("the model"));
    let checked = overlay::start_with_mode(&assets, &kernel, true).expect("the check starts");
    let gate = overlay::gate(&checked).expect("the package's files are as built");
    let turns = Turns::create(
        Opening {
            kernel,
            exact: Box::new(|| load_exact(&assets)),
            folder: &build.join("session"),
            menu_file: &build.join("menu/wj-I_a.json"),
            overlay: None,
            gate: &gate,
            disk: None,
        },
        Puzzle::JumbleOff,
    )
    .expect("the session opens");
    let runtime = build.join("runtime/c600-runtime.exe");
    let (mut turns, bench) = begun_on(turns, runtime.to_str().unwrap());
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    (turns, bench, runtime, build)
}

/// Appends a byte to the binary, which still runs.
fn tamper(runtime: &Path) {
    let mut bytes = std::fs::read(runtime).unwrap();
    bytes.push(0);
    std::fs::write(runtime, bytes).unwrap();
}

/// Runs the program and expects that its start is refused, because the binary at the runtime's path is not the one built.
fn refused_start(turns: &mut Turns) {
    let job = invoke(turns).0;
    until(turns, "the refused run", |turns| turns.programs.flight.is_none());
    let run = turns.programs.run.as_ref().expect("the run");
    assert_eq!((run.job, run.status), (job, "failed"));
    let error = run.error.as_ref().expect("why it failed");
    assert!(error.detail.contains(overlay::KERNEL_CHANGED), "{error:?}");
}

/// The session in `folder`, as `open` opens it.
fn session(folder: &Path, open: impl FnOnce(Opening<'_>) -> Turns) -> Turns {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = checkout.join("assets");
    let gate = overlay::checkout_gate().expect("a checkout");
    open(Opening {
        kernel: Arc::new(Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder,
        menu_file: &checkout.join("research/jumbling/fixtures/wj-I_a.json"),
        overlay: None,
        gate: &gate,
        disk: None,
    })
}

/// The session as its host begins it, with the program installed, and the bench of its host.
fn begun(turns: Turns) -> (Turns, Bench) {
    begun_on(turns, "sort")
}

/// As `begun`, with the runtime's binary at `runtime`.
fn begun_on(mut turns: Turns, runtime: &str) -> (Turns, Bench) {
    let bench = Bench::default();
    turns.begin(&bench, Whose::Run);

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
    let checked = ModuleSets::new(contract(), checker(), Some(HostPolicy::v1()))
        .of(&Identity::full())
        .check(&manifest, &lock, &files, &[entry])
        .expect("the program checks");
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
    let mut held = bench.lock();
    let (document, texts) = held.texts();
    document.tell(Some(&sha256_hex(SOURCE.as_bytes())), "typed", Vec::new(), texts);
    drop(held);
    turns
        .programs
        .install(&bundle, runtime, None, None, &Identity::full(), Profile::Solving)
        .expect("the program is installed");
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

#[test]
fn choices_and_state_survive_changes_to_the_live_layer_together() {
    let (mut turns, bench, folder) = open("copied-choices");
    let layer = turns.layer().unwrap();
    layer.set_selected_piece(Some(115)).unwrap();
    let copy = Copied::of(layer, None);
    turns.key_down("KeyJ", false).unwrap();
    let live = turns.layer().unwrap();
    live.set_selected_piece(Some(237)).unwrap();
    assert_ne!(copy.revision.digest, live.revision().digest);
    let mut worker = copy.layer();
    assert_eq!(worker.snapshot().digest(), copy.revision.digest);
    let mut bridge = copy.bridge(&mut worker, "copy");
    let picked = bridge
        .perform(&Request::SnapshotWith {
            query: kernel_rows::CHOICES,
            arg: b"null\n",
            ty: &kernel_rows::choices_type(),
        })
        .unwrap();
    let Value::Record(record) = picked else { panic!("a record") };
    let expected = Value::list(vec![Value::int(115)]);
    assert!(c600_run::value::equal(record.get("picked").unwrap(), &expected));
    drop(turns);
    bench.close();
    std::fs::remove_dir_all(folder).unwrap();
}

/// With Jumble off the read of a row that only a jumbled solve has says so (F15 of the stage 3 player): it was refused as
/// one that a script may not make at all. What nobody has stays refused as that.
#[test]
fn a_jumble_read_with_jumble_off_names_jumble() {
    let (mut turns, bench, folder) = open("jumble-reads");
    let copy = Copied::of(turns.layer().unwrap(), None);
    let mut worker = copy.layer();
    let (frame, _) = mpsc::channel();
    let stop = Stop::default();
    let mut desk = Desk {
        bridge: copy.bridge(&mut worker, "copy"),
        changes: Collector::default(),
        pad: Pad::default(),
        copied: &copy,
        frame: &frame,
        stop: &stop,
        steps: 1,
        proposed: false,
        control: false,
    };
    let ty = kernel_rows::choices_type();
    let alone = ["heights", "height_counts", "nu", "rim_summary", "sticker_test", "label_checkpoint"];
    let keyed = ["covers", "straddlers", "units", "word_check", "classify", "retained_checkpoint"];
    let mut reads: Vec<_> = alone.iter().map(|query| Request::Snapshot { query, ty: &ty }).collect();
    reads.extend(keyed.iter().map(|query| Request::SnapshotWith { query, arg: b"57", ty: &ty }));
    reads.push(Request::Kernel { op: KernelOp::Snapshot(IrPuzzle::Jumbling), args: &[], ty: &ty });
    for read in &reads {
        assert_eq!(desk.tariff(read).err(), Some(MENU_WORD_NEEDS_JUMBLE_ON), "{read:?}");
        assert_eq!(desk.perform(read).err(), Some(MENU_WORD_NEEDS_JUMBLE_ON), "{read:?}");
    }
    let nobodys = Request::Snapshot { query: "no_such_read", ty: &ty };
    assert_eq!((desk.tariff(&nobodys).err(), desk.perform(&nobodys).err()), (Some(NOT_GRANTED), Some(NOT_GRANTED)));
    // Both puzzles have a read of this name, and it is served here.
    let protection = Request::SnapshotWith { query: kernel_rows::PROTECTION, arg: b"57", ty: &ty };
    assert_ne!(desk.tariff(&protection).err(), Some(MENU_WORD_NEEDS_JUMBLE_ON));
    drop(turns);
    bench.close();
    std::fs::remove_dir_all(folder).unwrap();
}

/// P5-H: a run reads a copy under the locks that were closed when it started, the layers too, whatever the solver opens
/// or closes while it runs.
#[test]
fn a_run_derives_under_the_layers_that_were_closed_when_it_started() {
    let (mut turns, bench, folder) = open("copied-layers");
    let layer = turns.layer().unwrap();
    assert!(layer.lets_turn(&[1]).unwrap());
    let (kernel, effect) =
        (layer.kernel().clone(), layer.kernel().effect(&layer.kernel().word(&[1]).unwrap()).unwrap());
    let slot = effect.source().iter().zip(effect.destination()).find(|(from, to)| from != to).unwrap().0;
    let list = |members: &[i64]| Json::Array(members.iter().map(|&n| Json::Int(n)).collect());
    let place = i64::from(kernel.slot_positions()[*slot as usize]);
    let holds = [("places", list(&[place])), ("pieces", list(&[])), ("groups", list(&[])), ("orbits", list(&[]))];
    let args = [("name", text("Cross")), ("holds", json::object(holds)), ("on", Json::Bool(true))];
    turns.invoke("protection.layer.save", json::object(args)).unwrap();
    let live = turns.layer().unwrap();
    let copy = Copied::of(live, None);
    let layers = live.solve_locks(&json::object([])).unwrap();
    let saved = layers.get("layers").and_then(Json::as_array).unwrap()[0].get("layer").unwrap().clone();
    turns.invoke("protection.layer.remove", json::object([("layer", saved), ("confirm", Json::Bool(true))])).unwrap();
    assert!(turns.layer().unwrap().lets_turn(&[1]).unwrap(), "the solver opened it");

    let mut worker = copy.layer();
    assert!(!worker.lets_turn(&[1]).unwrap(), "the copy has the locks of its start");
    let mut bridge = copy.bridge(&mut worker, "copy");
    let mut ask =
        |op, args: &[Value], ty| bridge.perform(&Request::Kernel { op, args, ty: &c600_ir::build::exact(ty) }).unwrap();
    let base = ask(KernelOp::Snapshot(IrPuzzle::Full), &[], Ty::State(IrPuzzle::Full));
    let end = ask(KernelOp::Derive, &[base, Value::word(&[1])], Ty::Derivation(IrPuzzle::Full));
    let Value::Sum(end) = end else { panic!("a derivation") };
    assert_eq!(end.ctor(), "refused");
    drop(turns);
    bench.close();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn choices_changed_and_taken_back_void_a_reading() {
    let (mut turns, bench, folder) = open("choices");
    let before = Basis::of(&mut turns).unwrap();
    let layer = turns.layer().unwrap();
    layer.set_selected_piece(Some(0)).unwrap();
    layer.set_selected_piece(None).unwrap();
    let after = Basis::of(&mut turns).unwrap();
    assert_eq!(before.revision, after.revision);
    let stale = before.changed(&after, true);
    drop(turns);
    bench.close();
    std::fs::remove_dir_all(folder).unwrap();
    assert_eq!(stale.map(|why| why.code), Some(code::REVISION_CHANGED));
}

/// Never: a run that counts for another text than its own. A script has a new number after each change of its text, whoever
/// tells of it, and none for being shown; a change of nobody knows which script counts for each; and no script, in this
/// solve or the next, has the number that one of the same id had.
#[test]
fn only_a_change_of_a_script_gives_it_a_new_number() {
    let mut held = Held::default();
    let digests = ["one", "two", "three"].map(|text| sha256_hex(text.as_bytes()));
    let [one, two, three] = [0, 1, 2].map(|at| Some(&*digests[at]));
    let shows =
        |held: &mut Held, id: Option<&str>, digest| held.tell(digest, "opened", Vec::new(), id.map(str::to_owned));
    let types = |held: &mut Held, digest| held.tell(digest, "typed", Vec::new(), None);
    let numbers = |held: &Held| ["a", "b"].map(|id| held.changes.of(id));
    Arc::make_mut(&mut held.changes).begin();

    let begun = numbers(&held);
    shows(&mut held, Some("a"), one);
    shows(&mut held, Some("b"), two);
    shows(&mut held, None, None);
    shows(&mut held, Some("a"), one);
    assert_eq!(numbers(&held), begun, "nothing but shown");

    types(&mut held, None);
    let typed = numbers(&held);
    assert!(typed[0] > begun[0] && typed[1] == begun[1], "{typed:?}");
    types(&mut held, three);
    assert_eq!(numbers(&held), typed, "the digest of the change before");
    types(&mut held, one);
    let undone = numbers(&held);
    assert!(undone[0] > typed[0] && undone[1] == typed[1], "{undone:?}");

    // The session has another text of the script than anybody told of, and another one than the field was given.
    Arc::make_mut(&mut held.changes).has("a", three);
    let read = numbers(&held);
    assert!(read[0] > undone[0] && read[1] == undone[1], "{read:?}");
    shows(&mut held, Some("b"), three);
    let shown = numbers(&held);
    assert!(shown[0] == read[0] && shown[1] > read[1], "{shown:?}");
    Arc::make_mut(&mut held.changes).has("b", None);
    let closed = numbers(&held);
    assert!(closed[1] > shown[1], "{closed:?}");

    // The field shows a text of nobody knows which script. A run of no known script stands on the field, also when the digest
    // of what was typed never came.
    shows(&mut held, None, two);
    assert_eq!(numbers(&held), closed);
    types(&mut held, None);
    let unknown = numbers(&held);
    assert!(unknown.iter().zip(closed).all(|(now, before)| *now > before), "{unknown:?}");
    let field = held.document.changes;
    shows(&mut held, None, two);
    assert!(held.document.changes > field);

    Arc::make_mut(&mut held.changes).begin();
    let next = numbers(&held);
    assert!(next.iter().all(|now| unknown.iter().all(|before| now > before)), "{next:?}");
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
    // The call that took the first run's end started the replacement: the newest run never says that end, and the ends do.
    let ended = |turns: &Turns| -> Vec<(i64, String)> {
        let Json::Array(ends) = turns.programs.ends.after(0) else { panic!("no list") };
        let status = |end: &Json| end.get("status").and_then(Json::as_str).unwrap().to_owned();
        ends.iter().map(|end| (end.get("job").and_then(Json::as_i64).unwrap(), status(end))).collect()
    };
    assert_eq!(ended(&turns), [(first.0 as i64, "cancelled".to_owned())]);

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
    assert_eq!(ended(&turns)[1..], [(last.0 as i64, "cancelled".to_owned())]);
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(folder);
}

/// The host keeps the last ends and a bounded part of what their runs left: the older ones' long output is shortened first,
/// and each says how much of it is gone. A text keeps its last whole lines, and another value its beginning.
#[test]
fn the_ends_that_are_kept_have_bounds() {
    use ends::{BYTES, KEPT};
    let program = Installed {
        module: "mine".into(),
        entry: "shown".into(),
        text: String::new(),
        came: Came::Own,
        author: Author::Own,
        closure: String::new(),
        source: String::new(),
        reference: String::new(),
        document: None,
        draws: false,
        reads: true,
        publishes: false,
        reads_choices: false,
        reads_setups: false,
        returns: None,
        takes: None,
        wants: Vec::new(),
        unfilled: None,
        uses: Vec::new(),
        leans: Vec::new(),
        identity: Identity::full(),
    };
    let mut ends = Ends::default();
    let push = |ends: &mut Ends, output: &str| {
        let (program, left) = (program.clone(), Left::of(output));
        ends.push(RunEnd {
            job: 7,
            program,
            script: None,
            filled: Vec::new(),
            control: false,
            shares: [0; 2],
            status: "completed",
            left,
            why: None,
        });
    };
    let kept = |ends: &Ends, after: u64| -> Vec<(i64, String, i64)> {
        let Json::Array(ends) = ends.after(after) else { panic!("no list") };
        let number = |end: &Json, key: &str| end.get(key).and_then(Json::as_i64).unwrap();
        let one = |end: &Json| {
            let output = end.get("output").and_then(Json::as_str).unwrap().to_owned();
            (number(end, "number"), output, number(end, "cut"))
        };
        ends.iter().map(one).collect()
    };
    for number in 0..KEPT + 3 {
        push(&mut ends, &format!("{number}\n"));
    }
    let short = kept(&ends, 0);
    assert_eq!(
        (short.len(), short[0].0, short[0].1.as_str()),
        (KEPT, 4, "3"),
        "the last ones stay under their numbers"
    );
    assert_eq!(kept(&ends, KEPT as u64 + 2), [(KEPT as i64 + 3, (KEPT + 2).to_string(), 0)]);

    // Two long texts and a long list: the oldest is shortened to its last lines, and the newest stays whole.
    let lines = |name: &str| (0..100_000).map(|line| format!("{name} é {line}")).collect::<Vec<_>>().join("\n");
    let json = |text: String| Json::String(text).canonical();
    push(&mut ends, &json(lines("a")));
    push(&mut ends, &json(lines("b")));
    let long = kept(&ends, KEPT as u64 + 3);
    let whole = lines("b");
    assert_eq!((&long[1].1, long[1].2), (&json(whole.clone()), 0), "the newest one");
    let Ok(Json::String(rest)) = json::parse(long[0].1.as_bytes()) else { panic!("a text stays a text") };
    assert!(rest.starts_with("a é ") && lines("a").ends_with(&rest), "whole lines of its end");
    assert!(long[0].2 > 0 && long[0].2 as usize == lines("a").len() - rest.len(), "what is gone: {}", long[0].2);
    assert!(rest.len() + whole.len() <= BYTES && rest.len() > 1000, "{} bytes", rest.len());

    // One that is longer than the bound alone: nothing is left of the older ones, and it has the beginning of its list.
    let list = format!("[{}]\n", vec!["\"é\""; BYTES / 4].join(","));
    push(&mut ends, &list);
    let long = kept(&ends, KEPT as u64 + 3);
    assert!(long[..2].iter().all(|(_, output, cut)| output == "\"\"" && *cut > 0), "the older ones");
    let (_, output, cut) = &long[2];
    assert!(list.starts_with(output.as_str()) && output.len() > BYTES - 3, "{} bytes", output.len());
    assert_eq!(output.len() + *cut as usize, list.trim_end().len());
}

/// The blocks of the session's word commits in order, the summary that its journal and the blocks it keeps give, and what
/// the solver's history says of where each turn came from.
fn origins(turns: &mut Turns) -> (Vec<Option<String>>, Vec<u8>, Vec<Json>) {
    let layer = turns.layer().unwrap();
    let history = layer.store().history_reader().history().expect("the journal reads");
    let (genesis, rows) = (&history.genesis, journal_rows(&history.transactions));
    let admitted = ["forked_built_in", "own"].map(str::to_owned).into();
    let summary = summary_under(&genesis.session, genesis.epoch, &rows, &[], "policy", &admitted, layer.blocks());
    let commits = history.transactions.iter().filter(|action| action.commits_word());
    let request = [("history", text("moves")), ("limit", Json::Int(200)), ("before", Json::Null), ("at", Json::Null)];
    let page = layer.history_page(&json::object(request)).expect("the history's page");
    let entries = page.get("entries").and_then(Json::as_array).expect("the entries");
    let mut told: Vec<_> = entries.iter().map(|entry| entry.get("origin").cloned().unwrap_or(Json::Null)).collect();
    told.reverse();
    (commits.map(|action| action.block.clone()).collect(), summary, told)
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
            document: Some("mine.6cs".to_owned()),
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
        let source = text(hex(&sha256(SOURCE.as_bytes())));
        let script = [("kind", text("script")), ("document", text("mine.6cs")), ("source", source)];
        assert_eq!(written.2, vec![json::object(script); words.len()], "the note names the script and its source");
        drop(turns);
        turns = begun(session(&folder, |opening| Turns::resume(opening).expect("the reopened session"))).0;
        assert_eq!(origins(&mut turns), written);
    }
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// The private record tells the same of a run and of the solver's commit of its word, whether the frame thread computed the
/// word or the worker did.
#[test]
fn the_record_keeps_its_rows_when_the_worker_computes_a_runs_word() {
    let told = |name: &str, beside: bool| {
        let (mut turns, _bench, folder) = open(name);
        let (record, reader) = evidence::tests::recorded();
        turns.solve = evidence::tests::solve(record, 1);
        let producer = provenance::Producer {
            contract: contract(),
            checker: Some(checker()),
            author: Author::Own,
            module: sha256(SOURCE.as_bytes()),
            entry: "shown".into(),
            profile: Profile::Solving,
        };
        let block = String::from_utf8(provenance::canonical(&provenance::program(&producer, false, &[]))).unwrap();
        turns.register_row("mine", "shown", "Shown", None).expect("the row");
        let (id, command, _) = invoke(&mut turns);
        let layer = turns.layer().unwrap();
        let job = layer.take_program_job().expect("the row's job");
        let (revision, profile) = (job.revision.clone(), layer.profile());
        let word = RunWord { command, revision, profile, letters: vec![1, 3], block, document: None };
        let end = if beside {
            assert!(turns.hand_run(id, &word), "the worker has the word");
            until(&mut turns, "the worker", |turns| turns.run_preview(id).is_some());
            turns.end_run(id, Json::Null, &word)
        } else {
            turns.finish_run(id, Json::Null, word)
        };
        let preview = end.expect("the run's end").preview.expect("a preview");
        let shown = turns.layer().unwrap().preview().expect("the pending preview");
        let frame = HeadlessFrames::new().built_in(shown);
        assert_eq!(turns.present(&frame).expect("the frame"), Some(preview));
        thread::sleep(Duration::from_millis(300));
        let args = json::object([("preview", Json::Int(preview as i64))]);
        let receipt = turns.invoke("operation.execute", args).expect("the commit row");
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        drop(turns);
        let _ = std::fs::remove_dir_all(folder);
        evidence::tests::told(record, reader)
    };
    let (here, beside) = (told("record-here", false), told("record-beside", true));
    assert_eq!(here, beside);
    // The key, its job with the preview that it hands over, and the commit: each begins once and ends once.
    let run = ["opening 1", "begin 1", "dispatch 1", "end 1running", "begin 1", "previews 1", "end 1completed"];
    let commit = ["begin 1", "dispatch 2", "action 2", "end 2committed", "closing 1", "stop 0", ""];
    assert_eq!(here, [&run[..], &commit[..]].concat());
}

/// With no thread for its word, a run and its preview end in one call: nothing can void the run and leave the preview.
#[test]
fn a_run_and_its_preview_end_together_without_a_thread() {
    let (mut turns, _bench, folder) = open("no-thread");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    let run = invoke(&mut turns).0;
    until(&mut turns, "the run", |turns| flies(turns, run));
    let producer = provenance::Producer {
        contract: contract(),
        checker: Some(checker()),
        author: Author::Own,
        module: sha256(SOURCE.as_bytes()),
        entry: "shown".into(),
        profile: Profile::Solving,
    };
    let mut store = RunStore::default();
    let block = store.keep(&provenance::canonical(&provenance::program(&producer, false, &[])));
    let ran = Ran {
        output: "[1,3]".into(),
        left: Left::of("[1,3]"),
        word: Some(vec![1, 3]),
        offer: Some((vec![1, 3], block)),
        withheld: None,
        staged: None,
        handed: Vec::new(),
        drawn: None,
        store,
    };
    // The child never answers, so the end is the test's own.
    let (end, messages) = mpsc::channel();
    turns.programs.flight.as_mut().expect("the run").messages = messages;
    assert!(end.send(Message::End(End { runtime: None, ran: Ok(Box::new(ran)) })).is_ok());
    turns.lose_preview_thread();
    turns.run_jobs().expect("the jobs run");
    let shown = turns.layer().unwrap().preview().map(|shown| shown.id);
    assert!(shown.is_some(), "the word is computed here");
    assert!(turns.programs.flight.is_none(), "the run goes on beside its preview");
    assert_eq!(turns.programs.run.as_ref().map(|run| (run.job, run.status)), Some((run, "completed")));
    assert_eq!(turns.programs.result.as_ref().and_then(|result| result.preview), shown);
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// An untitled script of the session with `contents`, typed as the window types it; its id.
fn typed(turns: &mut Turns, bench: &Bench, contents: &str) -> String {
    let receipt = turns.invoke("file.document.new", json::object([("kind", text("script"))])).expect("the row");
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    let id = "untitled-1".to_owned();
    let docs = turns.services().documents().expect("the documents").1.clone();
    docs.with(|store| store.edit(&id, contents.as_bytes())).expect("the edit");
    let mut held = bench.lock();
    held.tell(None, "typed", Vec::new(), None);
    drop(held);
    bench.typed(&id, contents);
    id
}

/// A pace at which nothing is written unless somebody asks.
fn asked_only() -> Pace {
    Pace { quiet: 100 * SOON, longest: 100 * SOON, look: Duration::from_millis(20) }
}

/// A program runs once the unsaved texts stand in the solve's folder, and nothing but the run asks for that here.
#[test]
fn a_run_has_the_unsaved_texts_written_first() {
    let (mut turns, bench, folder) = open("texts-first");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    turns.services().keep_texts(asked_only());
    typed(&mut turns, &bench, "// typed a moment ago");
    let chosen = folder.join("saves/recovery.json");
    thread::sleep(Duration::from_millis(200));
    assert!(!chosen.exists(), "written without a reason");
    let run = invoke(&mut turns).0;
    until(&mut turns, "the run", |turns| flies(turns, run));
    until(&mut turns, "the texts", |_| chosen.exists());
    cancel(&mut turns, run);
    until(&mut turns, "the stop", |turns| !flies(turns, run));
    // With nothing new to write, the next run finds the same files.
    let stands = std::fs::read(&chosen).unwrap();
    let run = invoke(&mut turns).0;
    until(&mut turns, "the next run", |turns| flies(turns, run));
    thread::sleep(Duration::from_millis(200));
    assert_eq!(std::fs::read(&chosen).unwrap(), stands);
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(folder);
}

/// A script that comes back after a kill is still the solver's: its class was written down when its text was.
#[test]
fn a_script_that_comes_back_after_a_kill_keeps_its_class() {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let (from, to) = (entry.as_ref().unwrap().path(), to.join(entry.unwrap().file_name()));
            match from.is_dir() {
                true => copy(&from, &to),
                false => drop(std::fs::copy(&from, &to).unwrap()),
            }
        }
    }
    let (mut turns, bench, folder) = open("killed");
    turns.services().keep_texts(asked_only());
    let (first, second) = ("// the first words", "// the first words, and more");
    let id = typed(&mut turns, &bench, first);
    let record = folder.join(c600_overlay::record::RECORD);
    let known = |digest: &str| std::fs::read_to_string(&record).is_ok_and(|record| record.contains(digest));
    let texts = turns.services().texts().expect("the keeper");
    texts.ask();
    until(&mut turns, "the first class", |_| known(&sha256_hex(first.as_bytes())));
    let docs = turns.services().documents().unwrap().1.clone();
    docs.with(|store| store.edit(&id, second.as_bytes())).unwrap();
    bench.lock().tell(None, "typed", Vec::new(), None);
    bench.typed(&id, second);
    texts.ask();
    until(&mut turns, "the class", |_| known(&sha256_hex(second.as_bytes())));
    // The kill: nothing of this host runs for the copy.
    let killed = folder.with_extension("copy");
    let _ = std::fs::remove_dir_all(&killed);
    copy(&folder, &killed);
    let mut again = session(&killed, |opening| Turns::resume(opening).expect("the solve opens again"));
    let other = Bench::default();
    again.begin(&other, Whose::Run);
    let script = again.services().script(&id).expect("the script came back");
    assert!(script.unsaved && script.digest == sha256_hex(second.as_bytes()));
    assert_eq!(other.lock().texts().1.find(&script.digest), Came::Own);
    drop((again, turns, docs));
    (other.close(), bench.close());
    let _ = (std::fs::remove_dir_all(folder), std::fs::remove_dir_all(killed));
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

/// The first run of a packaged program starts only the runtime that the program was built with: neither a binary that
/// changed since the check nor another one that the panel names.
#[test]
fn program_initial_start_requires_checked_runtime() {
    let (mut turns, bench, runtime, build) = open_packaged("first-start");
    tamper(&runtime);
    refused_start(&mut turns);
    turns.programs.runtime = Some(PathBuf::from("sort"));
    refused_start(&mut turns);
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(build);
}

/// A run after one whose child ended checks the binary again.
#[test]
fn program_restart_requires_checked_runtime() {
    let (mut turns, bench, runtime, build) = open_packaged("restart");
    let first = invoke(&mut turns).0;
    // Windows keeps the binary of a running child from being written. It lets one be opened for appending, except in the
    // moment of the start. The start in turn fails while somebody has the binary open for writing, so this looks seldom.
    until(&mut turns, "the first child", |turns| {
        thread::sleep(Duration::from_millis(100));
        let run = turns.programs.run.as_ref();
        assert!(run.is_none_or(|run| run.status == "running"), "the first run ended: {:?}", run.map(|run| &run.error));
        std::fs::OpenOptions::new().write(true).open(&runtime).is_err()
    });
    cancel(&mut turns, first);
    until(&mut turns, "the cancelled run", |turns| turns.programs.flight.is_none());
    assert_eq!(turns.programs.run.as_ref().map(|run| run.status), Some("cancelled"));
    returned(&bench);
    tamper(&runtime);
    refused_start(&mut turns);
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(build);
}

/// Must never happen #5: a Jumble-on run's immutable copy of poses (`JumbledCopy`) lives only for the run and is dropped
/// once the worker ends, leaving no second copy of poses behind in `Programs` or `OwnViews`.
#[test]
fn jumbled_copy_is_not_retained_after_run() {
    let program = std::env::current_exe().expect("the test program");
    let folder = program.with_file_name(format!("p6-jcopy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut turns = session(&folder, |opening| Turns::create(opening, Puzzle::JumbleOn).expect("jumbled session"));
    let bench = Bench::default();
    turns.begin(&bench, Whose::Run);
    let (session_id, _) = session_context(&turns).expect("jumbled identity");
    let source = "edition \"6cs-1\";\nmodule jcopy requires [];\n\n\
        export command peek() -> Nat effects [snapshot] {\n\
            let c = read_snapshot<record { n_0: Nat }>(\"height_counts\");\n\
            return c.n_0;\n\
        }\n";
    let manifest = Manifest {
        module: "jcopy".into(),
        edition: "6cs-1".into(),
        source: sha256(source.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![session_id.clone()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", source.as_bytes());
    let lock = resolve(&manifest, &files).expect("the lock").bytes();
    let entry = Entry {
        module: "jcopy".into(),
        function: "peek".into(),
        author: Author::Own,
        profile: Profile::Solving,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let checked = ModuleSets::new(contract(), checker(), Some(HostPolicy::v1()))
        .of(&session_id)
        .check(&manifest, &lock, &files, &[entry])
        .expect("jumbled program checks");
    let utf8 = |bytes: Vec<u8>| text(String::from_utf8(bytes).unwrap());
    let bundle = json::object([
        ("module", text("jcopy")),
        ("entries", Json::Array(vec![text("peek")])),
        ("author", text("own")),
        ("profile", text("solving")),
        ("puzzle", text("jumbling")),
        ("identity", identity_json(&session_id)),
        ("closure", text(hex(&checked.digest))),
        ("file", text("src/root.6cs")),
        ("manifest", utf8(manifest)),
        ("lock", utf8(lock)),
        ("text", text(source)),
    ]);
    let mut held = bench.lock();
    let (document, texts) = held.texts();
    document.tell(Some(&sha256_hex(source.as_bytes())), "typed", Vec::new(), texts);
    drop(held);
    turns.programs.install(&bundle, "sort", None, None, &session_id, Profile::Solving).expect("install");
    turns.register_row("jcopy", "peek", "Peek", None).expect("row");

    let (exact_handle, _) = turns.jumbled_snapshot().expect("jumbled snapshot");
    let baseline = Arc::strong_count(&exact_handle);
    let receipt = turns.invoke("tool.jcopy.peek", Json::Object(Default::default())).expect("invoke");
    let job = match receipt.status {
        c600_command::Status::Running(job) => job,
        other => panic!("expected running, got {other:?}"),
    };
    until(&mut turns, "worker holds copy", |t| flies(t, job) && Arc::strong_count(&exact_handle) == baseline + 1);
    cancel(&mut turns, job);
    until(&mut turns, "cancelled", |t| t.programs.flight.is_none());
    returned(&bench);
    assert_eq!(
        Arc::strong_count(&exact_handle),
        baseline,
        "JumbledCopy must be dropped after run ends (no second pose copy kept)"
    );
    drop(exact_handle);
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(folder);
}

/// Must never happen: a queued script run whose state/protection changed between asking (`job.revision`) and starting
/// (`launch`) silently runs on the newer state without refusing as stale.
#[test]
fn queued_run_refuses_when_basis_changes_before_launch() {
    let (mut turns, bench, folder) = open("basis-shift");
    turns.register_row("mine", "shown", "Shown", None).expect("the row");
    let receipt = turns.invoke(ROW, Json::Object(Default::default())).expect("queue program job");
    let job = match receipt.status {
        c600_command::Status::Running(job) => job,
        other => panic!("expected running job, got {other:?}"),
    };
    // Change protection before `run_jobs` starts the queued job.
    let prot = turns
        .invoke("protection.orbit.set", json::object([("orbits", Json::Array(vec![Json::Int(1)]))]))
        .expect("set protection");
    assert!(matches!(prot.status, c600_command::Status::Completed(_)), "{:?}", prot.status);
    turns.run_jobs().expect("run_jobs");
    assert!(
        turns.programs.flight.is_none(),
        "stale queued job must not launch on the newer protection revision"
    );
    let run = turns.programs.run.as_ref().expect("run record");
    assert_eq!(run.job, job);
    assert_eq!(
        run.error.as_ref().map(|e| e.code),
        Some(code::REVISION_CHANGED),
        "expected KN5:stale.revision_changed, got status={} error={:?}",
        run.status,
        run.error
    );
    drop(turns);
    bench.close();
    let _ = std::fs::remove_dir_all(folder);
}
