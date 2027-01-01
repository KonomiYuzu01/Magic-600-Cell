//! What an import does with the parts of a solve that a log carries beside its moves (P3-H).

mod common;

use c600_command::{
    draft_args, Caller, CheckedFile, CommandLayer, Direction, Documents, HeadlessFrames, LeftOut, Receipt, Secret,
    Shell, Status, Table, LOG_CHECK_ROW, LOG_IMPORT_ROW, PARTIAL_UNDO_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_log::solve::{Goal, Holds, Layer, Line, Parts, Plan, Stands, Stretch};
use c600_log::{write, Recorder};
use c600_session::disk::MemDisk;
use c600_session::documents::{session_log, DocumentStore, MemFiles, SharedDocuments};
use c600_session::JournalStore;

/// An import takes no layer of locks over, so it refuses a log with a closed one, with the word of a build that does not
/// know such layers: otherwise the solve would open unlocked. An open layer holds nothing, so it stops no import.
#[test]
fn no_import_opens_a_closed_layer_unseen() {
    let k = common::kernel();
    let files = MemFiles::new();
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let own = "sessions/s1.c600log";
    let mut docs = DocumentStore::new(k.clone(), Table::h08(), store.history_reader(), Box::new(files.clone()), own);
    for (on, file) in [(true, "logs/closed.c600log"), (false, "logs/open.c600log")] {
        let mut log = Recorder::new(&k).finish();
        let layer =
            Layer { name: Some("Cross".to_owned()), on, holds: Holds { orbits: [3].into(), ..Holds::default() } };
        log.solve = Parts { layers: [(1, layer)].into(), ..Parts::default() };
        let bytes = write(&log).unwrap();
        files.put(file, &bytes);
        let answer = docs.check(file).unwrap();
        assert_eq!(answer.get("passed"), Some(&Value::Bool(!on)), "{file}");
        let checked = CheckedFile { file: file.to_owned(), sha256: c600_digest::sha256_hex(&bytes) };
        let plan = docs.import_plan(&checked);
        assert_eq!(plan.err().map(|e| e.code), on.then_some("PS2:input.persistence_version"), "{file}");
    }
}

/// A solve at the solved state with the document service over `files`, as the window opens it.
fn solve(files: &MemFiles) -> (CommandLayer<JournalStore>, Shell) {
    let (k, secret) = (common::kernel(), Secret::fixed([7; 32]));
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let own = "sessions/s1.c600log";
    let docs = DocumentStore::new(k.clone(), Table::h08(), store.history_reader(), Box::new(files.clone()), own);
    let start = k.solved();
    let mut layer = CommandLayer::new(k, Table::h08(), secret.clone(), store, "s1", start, ProtectedSet::none());
    layer.set_documents(Box::new(SharedDocuments::new(docs)));
    (layer, Shell::new(secret, "shell"))
}

/// An import is one commit (ADR-D01.82): the turns come over, and what the log has of the solve beside them stays in the
/// file. The check of the file counts it and says so in one sentence before the solver agrees, and the import after it.
#[test]
fn an_import_says_what_stays_in_the_file() {
    let k = common::kernel();
    let files = MemFiles::new();
    let mut recorder = Recorder::new(&k);
    let word = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
    let first = recorder.commit(&word, "hand", "turn", None).unwrap();
    let last = recorder.commit(&word, "hand", "turn", None).unwrap();
    let moves = recorder.finish();
    // A log has the solver's macros, sets and the like as the writes of its workspace steps, and one that was taken away
    // stands there no more.
    let text = |text: &str| Value::String(text.to_owned());
    let record = |name: &str, kept: bool| {
        let value = match kept {
            true => json::object([("payload", json::object([])), ("provenance", text("hand"))]),
            false => Value::Null,
        };
        json::object([("name", text(name)), ("value", value)])
    };
    let step = |records: Vec<Value>| json::object([("records", Value::Array(records)), ("row", Value::Null)]);
    let desk = {
        let mut recorder = Recorder::new(&k);
        recorder.commit(&word, "hand", "turn", None).unwrap();
        let names = ["macro/a", "macro/b", "macro/c", "set/ring", "block/home", "filter/saved/x", "solving/orbit"];
        let recording = ["draft/recording/1", "source/recording/1"];
        recorder.workspace(
            "records",
            step(names.iter().chain(&recording).map(|name| record(name, true)).collect()),
            None,
        );
        recorder.workspace("records", step(vec![record("macro/b", false)]), None);
        recorder.finish()
    };
    let goal = |from, to| Goal { name: Some("Ring".to_owned()), done: None, from, to };
    let line =
        |line: Option<&String>| Line { line: line.cloned(), name: Some("A".to_owned()), dropped: false, opened: None };
    let stretch = Stretch { name: None, line: None, first: first.clone(), last };
    let plan = Plan { solve: None, order: vec![3], orbits: Default::default(), tomorrow: None, told: None };
    let layer =
        |on| Layer { name: Some("Cross".to_owned()), on, holds: Holds { orbits: [3].into(), ..Holds::default() } };
    let all = Parts {
        goals: vec![goal(0, Some(1)), goal(1, None)],
        // The first line is named and stands too: it is one line.
        lines: vec![line(None)],
        stands: vec![Stands { solve: None, line: None }],
        stretches: vec![stretch],
        plans: vec![plan],
        layers: [(1, layer(false)), (2, layer(false)), (3, layer(false))].into(),
        ..Parts::default()
    };
    let one = Parts { goals: vec![goal(0, None)], ..Parts::default() };
    let counts = |goals, lines, stretches, plans, layers| LeftOut {
        goals,
        lines,
        stretches,
        plans,
        layers,
        ..LeftOut::default()
    };
    let made = LeftOut { macros: 2, sets: 1, blocks: 1, filters: 1, recordings: 1, ..counts(1, 0, 0, 0, 0) };
    let cases = [
        (
            "logs/all.c600log",
            all,
            counts(2, 1, 1, 1, 3),
            Some("2 goals, 1 line, 1 stretch, 1 plan and 3 open locks stay in the file."),
        ),
        ("logs/one.c600log", one.clone(), counts(1, 0, 0, 0, 0), Some("1 goal stays in the file.")),
        (
            "logs/desk.c600log",
            one,
            made,
            Some("1 goal, 2 macros, 1 set, 1 block, 1 saved filter and 1 recording stay in the file."),
        ),
        ("logs/none.c600log", Parts::default(), counts(0, 0, 0, 0, 0), None),
    ];
    for (file, parts, left, sentence) in cases {
        let (mut layer, mut shell) = solve(&files);
        let moves = if left == made { &desk } else { &moves };
        let log = c600_log::Log { solve: parts, ..moves.clone() };
        let bytes = write(&log).unwrap();
        files.put(file, &bytes);

        let name = Value::String(file.to_owned());
        let started = shell.invoke(&mut layer, LOG_CHECK_ROW, json::object([("file", name.clone())])).unwrap();
        assert_eq!(layer.run_jobs(), 1);
        let ended: Receipt = layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        let Status::Completed(done) = &ended.status else { panic!("{file}: {:?}", ended.status) };
        let told = layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().clone();
        assert_eq!(told.get("passed"), Some(&Value::Bool(true)), "{file}");
        assert_eq!(told.get("message").and_then(Value::as_str), sentence, "{file}");
        let count = |name: &str| told.get("left_out").map(|left| left.get(name).cloned());
        let number = |n: usize| sentence.map(|_| Some(Value::Int(n as i64)));
        for (name, n) in [
            ("goals", left.goals),
            ("lines", left.lines),
            ("stretches", left.stretches),
            ("plans", left.plans),
            ("layers", left.layers),
            ("macros", left.macros),
            ("sets", left.sets),
            ("blocks", left.blocks),
            ("filters", left.filters),
            ("recordings", left.recordings),
        ] {
            assert_eq!(count(name), number(n), "{file}: {name}");
        }

        let before = layer.store().history_reader().history().unwrap().transactions.len();
        let sha256 = Value::String(c600_digest::sha256_hex(&bytes));
        let import = [("checked", json::object([("file", name), ("sha256", sha256)])), ("confirm", Value::Bool(true))];
        let receipt = shell.invoke(&mut layer, LOG_IMPORT_ROW, json::object(import)).unwrap();
        assert!(matches!(receipt.status, Status::Committed(_)), "{file}: {:?}", receipt.status);
        assert_eq!(layer.import_left_out(), left, "{file}");
        assert_eq!(
            layer.store().history_reader().history().unwrap().transactions.len(),
            before + 1,
            "{file}: one commit"
        );
        assert_eq!(files.get(file).as_deref(), Some(&bytes[..]), "{file}: the file is as it was");
        assert_eq!(c600_log::read(&bytes).unwrap().solve, log.solve, "{file}: and has them whole");
    }
}

/// An import begins a solve, and one that the solver takes back to its first turn is in the solve before it again, in the
/// log as in the program.
#[test]
fn an_import_that_is_taken_back_leaves_the_solve_before_it() {
    let k = common::kernel();
    let files = MemFiles::new();
    let mut recorder = Recorder::new(&k);
    let word = json::parse(br#"[{"kind":"word","moves":[1,2]}]"#).unwrap();
    recorder.commit(&word, "hand", "turn", None).unwrap();
    let bytes = write(&recorder.finish()).unwrap();
    files.put("logs/two.c600log", &bytes);
    let (mut layer, mut shell) = solve(&files);
    let mut frames = HeadlessFrames::new();
    let mut turn = |layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, letter: i64| {
        let moves = Value::Array(vec![Value::Int(letter)]);
        let word = Value::Array(vec![json::object([("kind", Value::String("word".into())), ("moves", moves)])]);
        let started = shell.invoke(layer, "operation.preview", draft_args(&word)).unwrap();
        let Status::Running(id) = started.status else { panic!("{:?}", started.status) };
        layer.run_jobs();
        frames.present(shell, layer, id).unwrap();
        done(layer, shell, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
    };
    turn(&mut layer, &mut shell, 1);
    let hint = layer.undo_hint(Direction::Undo).unwrap().to_json();
    done(&mut layer, &mut shell, "session.undo", json::object([("hint", hint)]));
    let other = turn(&mut layer, &mut shell, 2);

    let name = Value::String("logs/two.c600log".into());
    shell.invoke(&mut layer, LOG_CHECK_ROW, json::object([("file", name.clone())])).unwrap();
    assert_eq!(layer.run_jobs(), 1);
    let sha256 = Value::String(c600_digest::sha256_hex(&bytes));
    let checked = json::object([("file", name), ("sha256", sha256)]);
    let import = json::object([("checked", checked), ("confirm", Value::Bool(true))]);
    let import = done(&mut layer, &mut shell, LOG_IMPORT_ROW, import);
    let back = json::object([("entry", Value::Int(import)), ("move", Value::Int(0))]);
    done(&mut layer, &mut shell, PARTIAL_UNDO_ROW, back);
    done(&mut layer, &mut shell, "session.branch.take", json::object([("line", Value::Int(0))]));
    let page = layer.solve_tree(&json::object([])).unwrap();
    let lines: Vec<_> = page.get("lines").and_then(Value::as_array).unwrap().iter().map(|l| l.get("line")).collect();
    assert_eq!(
        (page.get("stands"), &lines[..2]),
        (Some(&Value::Int(0)), &[Some(&Value::Int(0)), Some(&Value::Int(other))][..])
    );
    let history = layer.store().history_reader().history().unwrap();
    let log = session_log(&k, &Table::h08(), &history).unwrap();
    assert_eq!(log.solve.stands, [Stands { solve: None, line: None }]);
}

/// Presses a row that lands, and gives the number of its action.
fn done(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, row: &str, args: Value) -> i64 {
    let receipt = shell.invoke(layer, row, args).unwrap();
    assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
    layer.position().order as i64
}
