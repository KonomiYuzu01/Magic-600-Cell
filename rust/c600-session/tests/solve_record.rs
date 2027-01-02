//! K2 SM-03 (draft; owner, 25 December 2026): the solver's words on the record of a solve, on the disk, in a backup and in
//! a log. Each test is one case that must never happen; `c600-command`'s `solve_record.rs` has the ones of the layer.
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use c600_command::kept::{Block, BlockMember, BlockMode, Branch, Goal, Holds, Kept, Lock, OrbitPlan, Plan, Stretch};
use c600_command::layer::{gives_its_form, record_kinds};
use c600_command::{
    draft_args, CommandLayer, Direction, HeadlessFrames, History, LogFormat, Provenance, Receipt, RecordValue,
    RecordWrite, Secret, Shell, Stands, Status, Table, Transaction, TransactionKind, DESK_REDO_ROW, DESK_UNDO_ROW,
    DOCUMENT_SAVE_ROW, EXIT_ROW, LOG_EXPORT_ROW, MACRO_METADATA_ROW, MACRO_SAVE_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{object, Value};
use c600_kernel::ProtectedSet;
use c600_log::{LayoutAction, MoveAction};
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, FsDisk, MemDisk};
use c600_session::documents::{session_log, DocumentStore, FsFiles};
use c600_session::persist::backup::{Backup, Fs};
use c600_session::JournalStore;

const NOTE: &str = "solve.record.note";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![object([("kind", text("word")), ("moves", moves)])])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Solve {
    fn new(disk: Box<dyn Disk>) -> Solve {
        let k = common::kernel();
        let store = JournalStore::create(disk).unwrap();
        let layer = CommandLayer::new(k.clone(), Table::h08(), secret(), store, "s", k.solved(), ProtectedSet::none());
        Solve::over(layer)
    }

    fn open(disk: Box<dyn Disk>) -> Solve {
        let store = JournalStore::open(disk).unwrap();
        Solve::over(CommandLayer::open(common::kernel(), Table::h08(), secret(), store).unwrap())
    }

    fn over(mut layer: CommandLayer<JournalStore>) -> Solve {
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        Solve { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new() }
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let Status::Running(id) = self.press("operation.preview", draft_args(&word(letters))).status else { panic!() };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", object([("preview", Value::Int(id as i64))]))
    }

    fn step(&mut self, row: &str, direction: Direction) {
        let desk = row.starts_with("desk");
        let hint = if desk { self.layer.desk_hint(direction) } else { self.layer.undo_hint(direction) }.unwrap();
        self.done(row, object([("hint", hint.to_json())]));
    }

    /// The text of the words that stand on the solve that began at `solve`, or on its step.
    fn said(&self, solve: u64, entry: Option<u64>) -> Option<String> {
        let read = self.layer.solve_record(solve).unwrap();
        let of = |list: &str| read.get(list).and_then(Value::as_array).unwrap().to_vec();
        let words = match entry {
            None => read.get("words").cloned(),
            Some(entry) => {
                let mut steps = of("finished").into_iter().chain(of("elsewhere"));
                let step = steps.find(|step| step.get("entry") == Some(&Value::Int(entry as i64)));
                step.and_then(|step| step.get("words").cloned())
            }
        };
        words?.get("text").and_then(Value::as_str).map(str::to_owned)
    }
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

fn words(solve: u64, entry: Option<u64>, said: &str) -> Value {
    let entry = entry.map_or(Value::Null, |entry| Value::Int(entry as i64));
    object([("record", object([("entry", entry), ("solve", Value::Int(solve as i64))])), ("text", text(said))])
}

/// A fresh folder of this process under the test target, which goes with it.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let folder =
            std::env::current_exe().unwrap().parent().unwrap().join(format!("test-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Temp(folder)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Never: a text that was confirmed is gone after a kill at any write boundary, after a restored backup, or after two more
/// solves in the folder. A text is kept in a file of its own beside the journal, so it has boundaries of its own.
#[test]
#[allow(non_snake_case)]
fn SM03_acknowledged_words_survive() {
    let longest = "words\né ".repeat(250);
    let said: [(Option<()>, &str); 5] =
        [(None, "first"), (Some(()), "the step"), (None, &longest), (None, ""), (None, "last")];
    // Turns back to solved, so that the turn finishes the orbits it moved.
    let solve = |f: &mut Solve| {
        f.turn(&[1, 2]);
        f.turn(&[-2, -1])
    };
    let whole = MemDisk::new();
    let mut f = Solve::new(Box::new(whole.clone()));
    let step = solve(&mut f);
    let before = whole.writes();
    for (at, said) in &said {
        f.done(NOTE, words(0, at.map(|()| step), said));
    }
    let writes = whole.writes() - before;
    drop(f);
    let mut failed = 0;
    for lost in 0..=writes {
        let disk = MemDisk::new();
        let mut f = Solve::new(Box::new(disk.clone()));
        assert_eq!(solve(&mut f), step);
        assert_eq!(disk.writes(), before);
        disk.fail_from(before + lost);
        let (mut stood, mut pending) = (BTreeMap::new(), None);
        for (at, said) in &said {
            let entry = at.map(|()| step);
            if !landed(&f.press(NOTE, words(0, entry, said))) {
                pending = Some((entry, said.to_string()));
                break;
            }
            stood.insert(entry, said.to_string());
        }
        // The last write of a press may be one that its answer does not wait for.
        failed += usize::from(pending.is_some());
        assert!(pending.is_none() || lost < writes, "{lost}");
        drop(f);
        disk.heal();
        disk.crash();
        let f = Solve::open(Box::new(disk.clone()));
        for entry in [None, Some(step)] {
            // A press that was not answered may have landed or not; nothing else may stand there.
            let found = f.said(0, entry).unwrap_or_default();
            let confirmed = stood.get(&entry).cloned().unwrap_or_default();
            let sure = !pending.as_ref().is_some_and(|(at, said)| *at == entry && *said == found);
            assert!(!sure || found == confirmed, "boundary {lost}: {found:?} for {confirmed:?}");
        }
        assert_eq!(f.layer.head_entry().unwrap().0, step, "boundary {lost}: no turn is lost");
    }
    assert!(failed >= said.len(), "{failed} of {writes} boundaries");

    let tmp = Temp::new("words");
    let at = |name: &str| -> Box<dyn Disk> { Box::new(FsDisk::new(&tmp.0.join(name)).unwrap()) };
    let mut f = Solve::new(at("first"));
    let step = solve(&mut f);
    f.done(NOTE, words(0, Some(step), "the step"));
    f.done(NOTE, words(0, None, &longest));
    // An undo after the words: the backup judges the histories by itself, and the words are in neither.
    f.step("session.undo", Direction::Undo);
    f.step("session.redo", Direction::Redo);
    let holds = |f: &Solve, tag: &str| {
        assert_eq!((f.said(0, None), f.said(0, Some(step))), (Some(longest.clone()), Some("the step".into())), "{tag}");
    };
    holds(&f, "live");
    let (k, fs_disk, run) = (common::kernel(), Fs::default(), AtomicBool::new(false));
    let backup = Backup::new(&k, None, &fs_disk);
    let (zip, folder) = (tmp.0.join("backup.zip"), tmp.0.join("restored"));
    backup.write(&f.layer.store().history_reader(), &tmp.0.join("first"), &zip, &mut |_| {}, &run).unwrap();
    fs::create_dir(&folder).unwrap();
    backup.unpack(&zip, &folder, &mut |_| {}, &run).unwrap();
    let pending = SessionDisk::existing(&folder).unwrap().prepare();
    let store = JournalStore::open_pending(pending).unwrap();
    holds(&Solve::over(CommandLayer::open(k, Table::h08(), secret(), store).unwrap()), "the backup");
    drop(f);
    for name in ["second", "third"] {
        let mut other = Solve::new(at(name));
        let step = solve(&mut other);
        assert_eq!((other.said(0, None), other.said(0, Some(step))), (None, None), "{name}");
        other.done(NOTE, words(0, None, name));
    }
    holds(&Solve::open(at("first")), "after two more solves");
}

/// Never: a log or an exported file has the words, and none says that it left them out. The note of a macro stays at home
/// too (`macro.metadata.set`), and the undo of it still converts.
#[test]
fn words_stay_at_home_when_a_solve_becomes_a_log() {
    const MINE: &str = "my own words 1f6b";
    let tmp = Temp::new("home");
    let path = tmp.0.join("solve");
    let mut f = Solve::new(Box::new(FsDisk::new(&path).unwrap()));
    fs::create_dir(tmp.0.join("files")).unwrap();
    let files = FsFiles::new(&tmp.0.join("files")).unwrap();
    let reader = f.layer.store().history_reader();
    let docs = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(files), "live.c600log");
    f.layer.set_documents(Box::new(docs));
    let exported = |f: &mut Solve, name: &str, format: LogFormat| {
        let args = [("destination", text(name)), ("format", text(format.name())), ("history", text(WHOLE_SESSION))];
        let started = f.press(LOG_EXPORT_ROW, object(args));
        f.layer.run_jobs();
        let receipt = f.layer.outcome(&started.command, &started.request).unwrap();
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        let result = done.result.as_ref().unwrap();
        (f.layer.document_result(&result.digest).unwrap().clone(), fs::read(tmp.0.join("files").join(name)).unwrap())
    };

    f.turn(&[1, 2]);
    let (answer, plain) = exported(&mut f, "plain.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), c600_log::read(&plain).unwrap().workspace), (None, Value::Null));
    let step = f.turn(&[-2, -1]);
    f.done(NOTE, words(0, None, MINE));
    f.done(NOTE, words(0, Some(step), MINE));
    f.done(NOTE, words(0, None, &format!("{MINE} again")));
    let save = [("confirm", Value::Bool(true)), ("name", text("m")), ("word", object([("recipe", word(&[1]))]))];
    f.done(MACRO_SAVE_ROW, object(save));
    let pin = object([("record", text("macro/m")), ("version", Value::Int(1))]);
    let note = object([("note", text(MINE)), ("tile", Value::Null)]);
    f.done(MACRO_METADATA_ROW, object([("macro", pin), ("metadata", note)]));
    f.step(DESK_UNDO_ROW, Direction::Undo);
    f.step(DESK_REDO_ROW, Direction::Redo);
    f.turn(&[5]);

    let history = f.layer.store().history_reader().history().unwrap();
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let nodes = log.moves.iter().filter_map(|entry| match &entry.action {
        MoveAction::Workspace(step) => Some(step),
        _ => None,
    });
    let nodes: Vec<_> = nodes.collect();
    let [kept] = nodes[..] else { panic!("one node for what the desk comes to, and none for the words: {nodes:?}") };
    let records: Vec<&str> = kept
        .value
        .get("records")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|write| write.get("name").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(records, ["macro/m"], "the macro without its note");
    for (name, format) in [("a.c600log", LogFormat::Log), ("a.c600", LogFormat::C600)] {
        let (answer, bytes) = exported(&mut f, name, format);
        assert_eq!(answer.get("left_out"), Some(&Value::Int(3)), "{name}");
        assert!(!holds(&bytes, MINE), "{name}");
    }
    let (_, bytes) = exported(&mut f, "b.c600log", LogFormat::Log);
    assert_eq!(c600_log::read(&bytes).unwrap().workspace.canonical(), r#"{"left_out":3}"#);
    let state = c600_log::compile(&common::kernel(), &bytes);
    assert!(state.passed());
    assert_eq!(state.state().unwrap().digest(), f.layer.revision().digest);
    // A save is a log too, and says so once. A text that the solver or an undo has taken away stays nowhere and is not
    // counted, in a save as in an export.
    let saved = |f: &mut Solve| {
        let receipt = f.press(DOCUMENT_SAVE_ROW, object([("document", text(SESSION_DOCUMENT))]));
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        f.layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().get("left_out").cloned()
    };
    assert_eq!(saved(&mut f), Some(Value::Int(3)));
    f.done(NOTE, words(0, Some(step), ""));
    assert_eq!(saved(&mut f), Some(Value::Int(2)));
    f.step("session.undo", Direction::Undo);
    f.step(DESK_UNDO_ROW, Direction::Undo);
    let (answer, bytes) = exported(&mut f, "c.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), saved(&mut f)), (Some(&Value::Int(1)), Some(Value::Int(1))));
    assert!(!holds(&bytes, MINE));
    f.done(NOTE, words(0, None, ""));
    let (answer, bytes) = exported(&mut f, "d.c600log", LogFormat::Log);
    assert_eq!((answer.get("left_out"), saved(&mut f)), (None, None));
    assert_eq!(c600_log::read(&bytes).unwrap().workspace, Value::Null);
    // The program's own save at its exit is a log as well. The solve has the words.
    f.done(EXIT_ROW, object([]));
    assert!(!holds(&fs::read(tmp.0.join("files/live.c600log")).unwrap(), MINE));
    assert!(objects(&path).iter().any(|object| holds(object, MINE)));
}

/// What a record of each kind may hold ([`record_kinds`]): a row that gives it its form, and its payload with [`OWN`] in every
/// member that must not pass into a log and [`NAMED`] in every one that may. A new kind has to say both here.
fn sample(kind: &str) -> (&'static str, Value) {
    let own = || OWN.to_owned();
    let list = |entry: Value| Value::Array(vec![entry]);
    let (zero, name) = (|| Value::Int(0), || text(NAMED));
    let definition = || {
        let rule = [("scope", text("work")), ("style", text("dim")), ("text", name())];
        let binding = [("kind", text("named")), ("name", name()), ("member_kind", text("piece")), ("origin", zero())];
        object([
            ("bindings", list(object(binding))),
            ("format", text("filter-1")),
            ("kind", text("piece")),
            ("model", text("m")),
            ("rules", list(object(rule))),
        ])
    };
    let overlay = || {
        let key = [
            ("argument", text(OWN)),
            ("command", name()),
            ("context", text("global")),
            ("key", text("F7")),
            ("label", text(OWN)),
        ];
        // The window makes the id of a stored layout from its name.
        let layout = [("arrangement", object([("focus", Value::Bool(true))])), ("id", text(OWN)), ("name", text(OWN))];
        let parts = || {
            object([
                ("keymap", list(object(key.clone()))),
                ("layout", text(OWN)),
                ("layouts", list(object(layout.clone()))),
                ("theme", object([("family", text("dawn"))])),
            ])
        };
        object([
            ("after", parts()),
            ("base", text("b")),
            ("before", parts()),
            ("format", text("overlay-change-1")),
            ("keys", object([("name", text(OWN)), ("sha256", text("d"))])),
            ("left_out", list(object([("field", text("keymap.global.F7")), ("value", text(OWN))]))),
            ("next", text("n")),
            ("run", object([("author", text("own")), ("module", name()), ("remark", text(OWN))])),
        ])
    };
    let position = || object([("position", zero())]);
    let times = || object([("solve", zero()), ("utc", text(OWN))]);
    match kind {
        "session/start" => ("session.new", object([("action", text("session.new")), ("session", name())])),
        "set/" => ("set.save", object([("kind", text("identity")), ("members", list(zero())), ("name", name())])),
        "grip/" => {
            let slot = object([("cap", zero()), ("frame", Value::Int(7))]);
            ("grip.rebind", object([("anchor", zero()), ("map", list(slot)), ("model", name())]))
        }
        "macro/" => {
            let source = object([("digest", text("d")), ("record", name()), ("remark", text(OWN))]);
            (
                "macro.save",
                object([
                    ("alphabet", text("full")),
                    ("letters", list(zero())),
                    ("literal", text("d")),
                    ("name", name()),
                    ("source", source),
                ]),
            )
        }
        "macro-socket/" => {
            let socket = object([("name", name()), ("slot", text("value")), ("type", text("Nat"))]);
            ("macro.socket.set", object([("sockets", list(socket))]))
        }
        "block/" => {
            let member = BlockMember { place: 0, piece: 0, mode: BlockMode::Exact, slots: Some(vec![0]) };
            ("block.add_current", Block { members: vec![member] }.to_payload())
        }
        "filter.apply" => ("filter.apply", definition()),
        "filter/draft" => {
            ("filter.edit", object([("composition", text("c")), ("definition", definition()), ("target", text("t"))]))
        }
        "filter/saved/" => ("filter.save", object([("definition", definition()), ("name", name())])),
        "structure.layer" => ("structure.layer", object([("cell", zero()), ("layer", zero())])),
        "overlay/change" | "overlay/layout" => ("theme.select", overlay()),
        "jumble/scramble" => ("jumble.scramble", object([("literal", text("d")), ("scramble", name())])),
        "solving/target" => ("target.current.set", object([("head", name()), ("piece", zero())])),
        "solving/next" => {
            ("target.next.set", object([("destination", zero()), ("piece", zero()), ("remark", text(OWN))]))
        }
        "solving/frame" => {
            ("target.frame.set", object([("frame", text("home")), ("state", zero()), ("target", text("d"))]))
        }
        "block-reference/" => {
            let of = text(&format!("macro/{NAMED}"));
            let word = object([("digest", text("d")), ("record", of), ("version", zero())]);
            ("block.reference.set", object([("block", text("d")), ("word", word)]))
        }
        "solving/orbit" => ("orbit.switch", object([("orbit", zero())])),
        "solving/buffer/a" | "solving/buffer/b" => ("buffer.assign", position()),
        "solving/draft/" => {
            let part = object([("digest", text("d")), ("record", name()), ("version", zero())]);
            ("macro.add", object([("parts", list(part))]))
        }
        "draft/recording/" => {
            let role = object([("name", text(OWN)), ("piece", zero())]);
            let phases = object([("macro", list(zero()))]);
            let sheet = [("phases", phases), ("reference", text(OWN)), ("roles", list(role))];
            ("recording.convert", object([("worksheet", object(sheet))]))
        }
        "source/recording/" => {
            let arguments = object([("name", text(OWN))]);
            let guards = list(text(OWN));
            let call = [("arguments", arguments), ("guards", guards), ("row", name()), ("step", zero())];
            let source = [("calls", list(object(call))), ("recording", text("d")), ("text", text(OWN))];
            ("recording.convert", object([("source", object(source))]))
        }
        "endgame/" => {
            let parameters = object([("q", list(zero())), ("x", zero())]);
            ("endgame.configure", object([("parameters", parameters)]))
        }
        "reference/" => {
            let turns = object([("letters", list(Value::Int(1)))]);
            ("reference.set", object([("word", list(turns))]))
        }
        "solve-note/" => ("solve.record.note", object([("text", text(OWN))])),
        "macro-note/" => ("macro.metadata.set", object([("note", text(OWN)), ("tile", Value::Null)])),
        "checkpoint/" => ("session.checkpoint.save", object([("name", text(OWN)), ("order", Value::Int(1))])),
        "goal/" => ("solve.goal.begin", Goal { name: own(), done: Some(own()), from: 0, to: None }.to_payload()),
        "branch/" => ("session.branch.name", Branch { name: Some(own()), dropped: true }.to_payload()),
        "stretch/" => {
            let stretch = Stretch { name: Some(own()), line: 1, first: Some(1), last: Some(1) };
            ("recording.stretch.set", stretch.to_payload())
        }
        "lock/" => {
            let holds = Holds { places: vec![3], pieces: Vec::new(), groups: vec!["set/mine".into()], orbits: vec![4] };
            ("protection.layer.save", Lock { name: own(), on: true, holds }.to_payload())
        }
        "plan/" => {
            let orbit = OrbitPlan { note: Some(own()), tool: None, buffers: Some([Some(7), None]), aside: false };
            let orbits = [(2, orbit.clone()), (5, orbit)].into_iter().collect();
            let plan = Plan { order: vec![2], orbits, tomorrow: Some(own()), told: None };
            ("solve.plan.set", plan.to_payload())
        }
        "claim/" => {
            let one = |member: &str| list(object([(member, text(OWN))]));
            let claim = [
                ("sentence", text(OWN)),
                ("assumes", Value::Array(vec![text(OWN), text(OWN)])),
                ("tried", one("text")),
                ("pictures", one("caption")),
            ];
            ("research.claim.make", object(claim))
        }
        "research." => ("research.run.start", object([("record", text(OWN))])),
        "session.timer.start" => ("session.timer.start", times()),
        "session.timer.stop" => ("session.timer.stop", times()),
        "box/" => ("file.box.set", object([("shelf", text(OWN))])),
        "overlay/hand1" => ("work.layout.set", text(OWN)),
        "session/things/" => {
            let was = object([("order", Value::Int(3)), ("saved", text(OWN)), ("version", Value::Int(2))]);
            ("session.practice.things", object([("from", text(OWN)), ("things", object([("macro/x", was)]))]))
        }
        new => panic!("what may pass of a record under `{new}` into a log?"),
    }
}

/// What no log may have, and what it may.
const OWN: &str = "my own words 7c2a";
const NAMED: &str = "its-name-51d3";

/// The log of `history` with one more action, of `row`, that wrote `payload` into the record `name`.
fn log_after(history: &mut History, order: u64, row: &str, name: &str, payload: Option<&Value>) -> (Vec<u8>, usize) {
    let value = payload.map(|payload| RecordValue { payload: payload.clone(), provenance: "own".into() });
    let records = vec![RecordWrite { name: name.into(), value }];
    let of = history.transactions[0].clone();
    let own = Transaction { order, kind: TransactionKind::Workspace, row: row.into(), records, ..of };
    history.transactions.push(own);
    let log = session_log(&common::kernel(), &Table::h08(), history).unwrap();
    let told = log.workspace.get("left_out").map_or(0, |told| usize::try_from(told.as_i64().unwrap()).unwrap());
    (c600_log::write(&log).unwrap(), told)
}

/// Never: a log has anything of a record that nobody decided on, whichever history the record stands in and whichever build
/// wrote it, or it does not say how many texts and records it left out. What was taken away is not counted.
#[test]
fn no_kind_of_record_takes_the_solvers_words_into_a_log() {
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let before = f.layer.store().history_reader().history().unwrap();
    for kind in record_kinds() {
        let (row, payload) = sample(kind);
        assert!(gives_its_form(row, kind), "{kind}: {row}");
        let record = if kind.ends_with(['/', '.']) { format!("{kind}x") } else { kind.to_owned() };
        let own = payload.canonical().matches(OWN).count();
        let passes = payload.canonical().contains(NAMED);
        let expected = match kind {
            "session.timer.start" | "session.timer.stop" | "box/" | "overlay/hand1" | "session/things/" => 0,
            "overlay/change" | "overlay/layout" | "macro/" | "draft/recording/" | "source/recording/" => 1,
            _ => own,
        };
        for stands in [Some(Stands::Nowhere), Some(Stands::Desk), None] {
            let of = format!("{kind} {stands:?}");
            let mut history = before.clone();
            history.transactions[0].history = None;
            let mut wrote = |order: u64, row: &str, payload: Option<&Value>| {
                let (bytes, told) = log_after(&mut history, order, row, &record, payload);
                history.transactions.last_mut().unwrap().history = stands;
                let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
                let again = c600_log::write(&log).unwrap();
                assert!(!holds(&bytes, OWN) && !holds(&again, OWN), "{of}");
                (again, told)
            };
            let (bytes, told) = wrote(1000, row, Some(&payload));
            assert_eq!(told, expected, "{of}");
            // What only arranges the window and stands in no history is no action of the log.
            let apart = kind.starts_with("overlay/") && stands == Some(Stands::Nowhere);
            assert_eq!(holds(&bytes, NAMED), passes && !apart, "{of}");
            assert_eq!(wrote(1001, row, None).1, 0, "{of}: taken away");
        }

        // The same name from a row that does not give it its form, as an earlier build let `workspace.set` write it.
        let (bytes, told) = log_after(&mut before.clone(), 1000, "workspace.set", &record, Some(&payload));
        assert!(!holds(&bytes, OWN) && !holds(&bytes, NAMED), "{kind}: free");
        assert_eq!(told, if expected == own && own > 1 { own } else { 1 }, "{kind}: free");
    }
    for free in ["mine", "goals/1", "a-kind-of-tomorrow/1"] {
        let (bytes, told) = log_after(&mut before.clone(), 1000, "workspace.set", free, Some(&text(OWN)));
        assert!(!holds(&bytes, OWN) && !holds(&bytes, free), "{free}");
        assert_eq!(told, 1, "{free}");
    }
}

/// A change of the customisations names a layout in the log only where the program ships it, by the id that everybody has.
#[test]
fn a_log_names_the_shipped_layouts_and_no_other() {
    let layout = |id: &str| object([("arrangement", object([])), ("id", text(id)), ("name", text("a name"))]);
    let of = |chosen: &str| {
        let layouts = Value::Array(vec![layout("my-evening"), layout("finish-"), layout("solve-2")]);
        object([("keymap", Value::Array(vec![])), ("layout", text(chosen)), ("layouts", layouts)])
    };
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let mut history = f.layer.store().history_reader().history().unwrap();
    history.transactions[0].history = None;
    let change = object([("after", of("my-evening")), ("before", of("gallery"))]);
    log_after(&mut history, 1000, "theme.select", "overlay/change", Some(&change));
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let LayoutAction::Step(step) = &log.layout_history.last().unwrap().action else {
        panic!("{:?}", log.layout_history)
    };
    let record = step.value.get("records").and_then(Value::as_array).unwrap()[0].clone();
    let side = |side: &str| record.get("value").unwrap().get("payload").unwrap().get(side).unwrap().canonical();
    let layouts = r#"[{"arrangement":{},"id":null},{"arrangement":{},"id":"finish-"},{"arrangement":{},"id":null}]"#;
    assert_eq!(side("before"), format!(r#"{{"keymap":[],"layout":"gallery","layouts":{layouts}}}"#));
    assert_eq!(side("after"), format!(r#"{{"keymap":[],"layout":null,"layouts":{layouts}}}"#));
}

/// The sockets of a macro go with it: into the log where the macro does, and where it stays at home, so do they, and the log
/// counts both.
#[test]
fn the_sockets_of_a_macro_go_with_it() {
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let before = f.layer.store().history_reader().history().unwrap();
    for (row, log, left) in [("macro.save", true, 1), ("workspace.set", false, 2)] {
        let mut history = before.clone();
        log_after(&mut history, 1000, row, "macro/x", Some(&sample("macro/").1));
        let (bytes, told) =
            log_after(&mut history, 1001, "macro.socket.set", "macro-socket/x", Some(&sample("macro-socket/").1));
        assert_eq!((holds(&bytes, "macro/x"), holds(&bytes, "macro-socket/x"), told), (log, log, left), "{row}");
    }
}

/// Never: a log names a word that stays at home because the solver carried a block by it, or has its digest. The block goes,
/// and so does the macro by which it was carried where that one goes.
#[test]
fn a_block_names_no_word_that_stays_at_home() {
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let before = f.layer.store().history_reader().history().unwrap();
    let kept = Value::Array(vec![Value::Int(3)]);
    f.done("workspace.set", object([("payload", kept), ("provenance", text("own")), ("record", text("an-idea-9c1e"))]));
    let slots = f.layer.kernel().slot_positions();
    let place = Value::Int(slots[f.layer.kernel().letter_pairs(3).unwrap().0[0] as usize].into());
    f.done("block.add_home", object([("positions", Value::Array(vec![place])), ("mode", text("exact"))]));
    let block = object([("record", text("block/home")), ("version", Value::Int(1))]);
    let by = object([("record", text("an-idea-9c1e"))]);
    f.done("block.reference.set", object([("block", block), ("reference", by)]));
    let history = f.layer.store().history_reader().history().unwrap();
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let bytes = c600_log::write(&log).unwrap();
    assert!(holds(&bytes, "block-reference/home"), "the block was carried, which the log says");
    assert!(!holds(&bytes, "an-idea-9c1e"), "its name goes out");
    assert!(!holds(&bytes, &f.layer.record("an-idea-9c1e").unwrap().digest()), "its digest goes out");
    // The word itself stays, and a part of the record that names it.
    assert_eq!(log.workspace.get("left_out"), Some(&Value::Int(2)));

    // The same for a macro: one that another row wrote is free and stays (`no_kind_of_record_takes_the_solvers_words_...`).
    for (row, goes) in [(MACRO_SAVE_ROW, true), ("workspace.set", false)] {
        let mut history = before.clone();
        let (own, of) = (sample("macro/").1, format!("macro/{NAMED}"));
        log_after(&mut history, 1000, row, &of, Some(&own));
        let word = object([("digest", text("d1ge57")), ("record", text(&of)), ("version", Value::Int(1))]);
        let carried = object([("block", text("d")), ("word", word)]);
        let (bytes, _) = log_after(&mut history, 1001, "block.reference.set", "block-reference/home", Some(&carried));
        assert_eq!((holds(&bytes, NAMED), holds(&bytes, "d1ge57")), (goes, goes), "{row}");
    }
}

/// Never: a log leaves out the Target, the orbit or a buffer because the solver took them over from the plan or from Next.
#[test]
fn a_log_has_the_roles_that_the_plan_and_next_set() {
    let mut f = Solve::new(Box::new(MemDisk::new()));
    f.turn(&[1]);
    let before = f.layer.store().history_reader().history().unwrap();
    for row in ["orbit.switch", "solve.plan.take", "target.next.activate"] {
        for record in ["solving/target", "solving/orbit", "solving/buffer/a", "solving/buffer/b"] {
            let (_, payload) = sample(record);
            let (bytes, told) = log_after(&mut before.clone(), 1000, row, record, Some(&payload));
            assert!(holds(&bytes, record), "{row} {record}");
            assert_eq!(told, 0, "{row} {record}");
        }
    }
}

/// The records' values, which the journal names and does not hold.
fn objects(path: &Path) -> Vec<Vec<u8>> {
    let files = fs::read_dir(path.join("objects")).unwrap();
    files.map(|file| fs::read(file.unwrap().path()).unwrap()).collect()
}

fn holds(bytes: &[u8], words: &str) -> bool {
    let plain = c600_kernel::archive::gunzip(bytes, 1 << 28).unwrap_or_else(|_| bytes.to_vec());
    plain.windows(words.len()).any(|part| part == words.as_bytes())
}
