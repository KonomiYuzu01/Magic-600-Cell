//! Package 05, in event order
//! - Capturing live tabs must never read a stale log, skip a text or publish a partial set.
//! - A legal native log or repeated equal pieces must never hit a single-member ceiling.
//! - Missing, reordered or unknown parts must never enter a restored session.
//! - Neither portable metadata nor exclusion lists may carry a local place or a grant.
//! - An older backup must never need a document member or carry old exclusions into a new disclosure.
//! - A later action or handed-out word must never enter an earlier admission.
//! - Missing, damaged or foreign evidence must never become authority or a guessed origin.
//! - A path-like preference must never poison every backup or expose a local name.
//! - Filtering a long evidence file must never throw away its newest complete lines.
//! - Reading a folder must never prefer the native drafts to a later selection.
//! P9. Only fresh sessions in the test target directory. Reopen through the strict pending epoch path.
//! Meter, in order
//! - Opening a worker must never borrow a draft or repeat an indexed frame after stop.
//! - A live edit, even of equal length, or a workspace replacement must never use stale sizes.
//! - A failed read must never return old capacity. A retry or late note must never rescan history.
//! - Equality must never refuse. One byte over must never show room or imply free disk space.
//! Publication, in order
//! - No decision outside the naming turn. A winning stop must never replace the old file.
//! - A late stop or panic must never cancel a replacement or cause a second attempt.
//! - A newly occupied temporary name must never be removed as a failed write.
//! - A failed rename, lost acknowledgement and failed barrier must never share a retry result.
mod common;
use c600_command::{
    code, draft_args, CommandLayer, Direction, Error, Fate, HeadlessFrames, JobOutput, Overlay, PlaybackState,
    Provenance, RecordValue, Recorder, Recording, Secret, Shell, Status, Store, Table, TransactionKind, JUMBLE_OFF_ROW,
    JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, ROLLBACK_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::{
    json::{self, object, Value},
    request::{menu_request, Binding, MenuPin, Operation},
    ProtectedSet,
};
use c600_session::{
    command_store::SessionDisk,
    disk::FsDisk,
    journal,
    persist::{
        backup::{Backup, BackupDisk, Capacity, Drafts, Folder, Fs, Meter, Phase, Stream},
        codec::{self, Json},
        codes, zip,
    },
    JournalStore,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, OnceLock,
    },
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NUMBER: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::current_exe().unwrap().parent().unwrap().join(format!(
            "test-backup-{}-{}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn empty(&self, name: &str) -> PathBuf {
        let folder = self.file(name);
        fs::create_dir(&folder).unwrap();
        folder
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn word(moves: &[i64]) -> Value {
    Value::Array(vec![object([
        ("kind", text("word")),
        ("moves", Value::Array(moves.iter().copied().map(Value::Int).collect())),
    ])])
}
fn secret() -> Secret {
    Secret::fixed([8; 32])
}
fn run() -> AtomicBool {
    AtomicBool::new(false)
}
fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()))
        .clone()
}
fn menu() -> Menu {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json");
    let record = json::parse(&fs::read(file).unwrap()).unwrap();
    Menu::from_record(&ctx(), record.get("menu").unwrap()).unwrap()
}

struct Reader;
impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("block".into())
    }
}
struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    path: PathBuf,
    /// How many of the first actions have no note.
    unnoted: usize,
}
impl Solve {
    fn new(tmp: &Temp) -> Self {
        let path = tmp.file("source");
        let k = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(&path).unwrap())).unwrap();
        let layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "s1",
            k.solved(),
            ProtectedSet::none(),
        );
        Self::serve(layer, path, "first")
    }
    fn serve(mut layer: CommandLayer<JournalStore>, path: PathBuf, id: &str) -> Self {
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        Self { layer, path, shell: Shell::new(secret(), id), frames: HeadlessFrames::new(), unnoted: 0 }
    }
    fn act(&mut self, row: &str, args: Value) -> Status {
        let answer = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert_eq!(answer.code(), None, "{row} {answer:?}");
        answer
    }
    fn commit(&mut self, recipe: Value) {
        self.execute(draft_args(&recipe))
    }
    fn execute(&mut self, args: Value) {
        let Status::Running(id) = self.act("operation.preview", args) else { panic!() };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        assert!(matches!(
            self.act("operation.execute", object([("preview", Value::Int(id as i64))])),
            Status::Committed(_)
        ));
    }
    fn layout(&mut self, name: &str) {
        let Status::Running(job) = self.act("theme.select", object([("family", text("dawn"))])) else { panic!() };
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text("dawn"), provenance: "block".into() };
        let output = JobOutput { value: Value::Null, views: vec![], records: [(name.to_owned(), record)].into() };
        let receipt = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)));
    }
    /// What the window stores of its arrangement: a run that it keeps, or, with [`BY_HAND`] before it, what the solver
    /// arranged by hand.
    fn arrange(&mut self, data: &str) {
        self.act("work.layout.set", object([("layout", object([("hand1", text(data))]))]));
    }
    fn step(&mut self, row: &str) {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        let hint = match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction),
            Some("desk") => self.layer.desk_hint(direction),
            _ => self.layer.undo_hint(direction),
        };
        self.act(row, object([("confirm", Value::Bool(true)), ("hint", hint.unwrap().to_json())]));
    }
    fn save(&self, b: &Backup<'_>, path: &Path) -> Json {
        b.write(&self.layer.store().history_reader(), &self.path, path, &mut |_| {}, &run()).unwrap()
    }
    fn cycle(&mut self, tmp: &Temp, id: &str, pin: bool) -> Self {
        let k = common::kernel();
        let disk = Fs::default();
        let menu_id = pin.then(|| ctx().identity(Some(&menu())));
        // Even a single frame is larger than this target. Check both the boundary and reassembly.
        let b = Backup::new(&k, menu_id.as_ref(), &disk).chunks(1);
        let zip = tmp.file(&format!("{id}.zip"));
        let manifest = self.save(&b, &zip);
        let payload = manifest.get("payload").unwrap();
        let Json::List(members) = payload.get("members").unwrap() else { panic!() };
        let chunks = members.iter().filter(|m| m.get("role") == Some(&Json::text("journal"))).count();
        assert_eq!(codec::nat(payload.get("frames").unwrap()).unwrap(), chunks as u128);
        let folder = tmp.empty(id);
        assert_eq!(b.unpack(&zip, &folder, &mut |_| {}, &run()).unwrap(), manifest);
        assert_eq!(fs::read(folder.join("journal")).unwrap(), fs::read(self.path.join("journal")).unwrap());
        let disk = SessionDisk::existing(&folder).unwrap();
        let pending = disk.prepare();
        let mut store = JournalStore::open_pending(pending.clone()).unwrap();
        let before = self.layer.store().history_reader().history().unwrap();
        let after = store.history_reader().history().unwrap();
        assert_eq!(before, after, "genesis, epochs and every transaction, target, witness and digest");
        let notes = store.notes();
        // An older journal of the fixtures came without its notes.
        assert_eq!(notes.len(), before.transactions.len() - self.unnoted);
        let lines = if notes.is_empty() { String::new() } else { fs::read_to_string(self.path.join("notes")).unwrap() };
        for line in lines.lines().filter(|l| !l.is_empty()) {
            let (_, note) = c600_command::Note::read(line.as_bytes()).unwrap();
            assert_eq!(notes.get(&note.order), Some(&note));
        }
        assert_eq!(store.recorder().load().unwrap(), self.layer.store().recorder().load().unwrap());
        let table = Table::h08().with_drafts();
        let layer = if pin {
            CommandLayer::open_with_menu(k, table, secret(), store, ctx(), menu())
        } else {
            CommandLayer::open(k, table, secret(), store)
        }
        .unwrap();
        assert_eq!(layer.recovery(), None);
        let mut expected = self.layer.position();
        expected.revision.epoch = layer.revision().epoch;
        assert_eq!(expected, layer.position());
        assert_eq!(layer.protected().orbits(), self.layer.protected().orbits());
        assert_eq!(layer.records(), self.layer.records());
        let saved = manifest.get("payload").unwrap().get("saved").unwrap();
        // A backup of a session whose desk history was never begun is as it was before that history (ADR-D01.14).
        assert_eq!(
            saved.get("desk").is_some(),
            before.transactions.iter().any(|t| t.history == Some(c600_command::Stands::Desk))
        );
        for (key, pos) in [("moves", expected.moves), ("layout", expected.layout), ("desk", expected.desk)] {
            let Some(c) = saved.get(key) else {
                assert_eq!((key, pos.undo, pos.redo), ("desk", 0, 0));
                continue;
            };
            for (field, v) in [
                ("undo", Some(pos.undo)),
                ("redo", Some(pos.redo)),
                ("undo_target", pos.undo_target),
                ("redo_target", pos.redo_target),
            ] {
                assert_eq!(c.get(field), Some(&v.map_or(Json::Null, |n| codec::nat_text(n.into()))));
            }
        }
        pending.accept(layer.revision().epoch).unwrap();
        Self { unnoted: self.unnoted, ..Self::serve(layer, folder, id) }
    }
    /// The solve that a journal of an earlier build holds (`old_journals.rs`).
    fn older(tmp: &Temp, name: &str) -> Self {
        Self::older_at(tmp, name, usize::MAX)
    }
    /// The same solve as it was after its first `actions`.
    fn older_at(tmp: &Temp, name: &str, actions: usize) -> Self {
        let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/old-journals").join(format!("{name}.json"));
        let kept = c600_kernel::json::parse(&fs::read(kept).unwrap()).unwrap();
        let list = |field: &str| kept.get(field).unwrap().as_array().unwrap();
        // The first frame is the solve's start.
        let frames = || list("frames").iter().take(actions.saturating_add(1));
        let (path, solved) = (tmp.empty("older"), common::kernel().solved());
        fs::create_dir_all(path.join("objects")).unwrap();
        let journal = frames().flat_map(|frame| c600_session::journal::frame(frame.canonical().as_bytes()));
        fs::write(path.join("journal"), journal.collect::<Vec<u8>>()).unwrap();
        fs::write(path.join("lock"), b"").unwrap();
        let labels: Vec<u8> = solved.labels().iter().flat_map(|label| label.to_le_bytes()).collect();
        fs::write(path.join("objects").join(solved.digest()), labels).unwrap();
        for object in list("objects") {
            let bytes = object.canonical();
            fs::write(path.join("objects").join(c600_digest::sha256_hex(bytes.as_bytes())), bytes).unwrap();
        }
        let store = JournalStore::open(Box::new(FsDisk::new(&path).unwrap())).unwrap();
        let layer = CommandLayer::open(common::kernel(), Table::h08().with_drafts(), secret(), store).unwrap();
        let unnoted = frames().filter(|frame| frame.get("transaction").is_some()).count();
        Self { unnoted, ..Self::serve(layer, path, "older") }
    }
}

/// Never: the copy of an older solve says another place in the histories than the solve has. Its copy names no history
/// of the desk before the solver's first new edit. That edit takes over what the moves hold of its records, in the copy
/// as in the solve, and the copy goes back and forward from there.
#[test]
fn an_older_solve_is_backed_up_where_its_histories_stand() {
    for name in ["a-draft-between-commits", "both-lists-and-a-tool"] {
        let tmp = Temp::new();
        let mut s = Solve::older(&tmp, name);
        let older = s.layer.position().moves;
        assert!(older.undo > 3, "{name}");
        s.cycle(&tmp, "before", false);
        let word = object([("recipe", word(&[11, 12]))]);
        s.act("operation.phase.edit", object([("phase", text("Core")), ("word", word)]));
        s.act(
            "protection.orbit.set",
            object([("confirm", Value::Bool(true)), ("orbits", Value::Array(vec![Value::Int(4)]))]),
        );
        let at = s.layer.position();
        assert_eq!(at.moves.undo + at.desk.undo, older.undo + 1, "{name}: the edit, and no lock");
        assert!(at.desk.undo > 1, "{name}: the older edits of the draft went over");
        s.step("desk.undo");
        let mut copy = s.cycle(&tmp, "after", false);
        assert_eq!(copy.layer.protected().orbits(), [4], "{name}");
        copy.act("protection.orbit.set", object([("confirm", Value::Bool(true)), ("orbits", Value::Array(vec![]))]));
        copy.step("desk.redo");
        while copy.layer.desk_hint(Direction::Undo).is_some() {
            copy.step("desk.undo");
        }
        while copy.layer.undo_hint(Direction::Undo).is_some() {
            copy.step("session.undo");
        }
        let end = copy.cycle(&tmp, "end", false);
        assert_eq!(end.layer.snapshot().digest(), common::kernel().solved().digest(), "{name}");
        assert_eq!((end.layer.position().moves.undo, end.layer.position().desk.undo), (0, 0), "{name}");
    }
}

#[test]
fn mixed_branch_all_redo_stacks_marks_and_recorder_strictly_reopen() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2, 3]));
    s.layout("theme");
    s.commit(word(&[8]));
    s.step("session.undo");
    s.commit(word(&[4, 5]));
    s.layout("density");
    s.step("session.undo");
    s.act("protection.orbit.set", object([("orbits", Value::Array(vec![Value::Int(1)]))]));
    s.act("operation.phase.edit", object([("phase", text("Core")), ("word", object([("recipe", word(&[9]))]))]));
    s.act(
        "workspace.set",
        object([("record", text("note")), ("payload", text("mine")), ("provenance", text("block"))]),
    );
    s.step("layout.undo");
    s.step("desk.undo");
    let mut recorder = s.layer.store().recorder();
    let recording = Recording {
        name: "rec".into(),
        session: "s1".into(),
        identity: object([("model_id", text("m"))]),
        started: Value::Null,
        steps: vec![],
    };
    assert_eq!(recorder.save_recording(&recording), Fate::Durable);
    assert_eq!(recorder.save_playback("rec", &PlaybackState::new("rec#shell/2", "d", 0)), Fate::Durable);
    drop(recorder);
    let orphan = "f".repeat(64);
    for name in ["secret", "previous.zip", "private", "permissions", &format!("objects/{orphan}")] {
        fs::write(s.path.join(name), "never copied").unwrap();
    }
    let mut restored = s.cycle(&tmp, "second", false);
    assert_eq!(restored.layer.position().moves.redo, 1);
    assert_eq!(restored.layer.position().layout.redo, 1);
    assert_eq!((restored.layer.position().desk.undo, restored.layer.position().desk.redo), (1, 1));
    assert!(!restored.path.join("secret").exists());
    assert!(!restored.path.join("objects").join(orphan).exists());
    restored.step("layout.redo");
    restored.step("desk.redo");
    restored.cycle(&tmp, "third", false);
}

/// How the data of an arrangement by hand begin.
const BY_HAND: &str = "AAAA";

/// What the next undo and the next redo of the layout history write back or again.
fn arrangements(s: &Solve, at: c600_command::HistoryPosition) -> [Option<String>; 2] {
    let history = s.layer.store().history_reader().history().unwrap();
    let data = |order: u64| {
        let [write] = history.transactions[order as usize - 1].records.as_slice() else { panic!("one record") };
        write.value.as_ref().unwrap().payload.as_str().unwrap().to_owned()
    };
    [at.undo_target, at.redo_target].map(|order| order.map(data))
}

/// The same two, as the session's log says them: the step on which its cursor stands, and the last one that leads on. The log
/// has none of the window's own data, so a step is found by its place among the session's steps.
fn logged_arrangements(s: &Solve) -> [Option<String>; 2] {
    let history = s.layer.store().history_reader().history().unwrap();
    let log = c600_session::documents::session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let log = c600_log::read(&c600_log::write(&log).unwrap()).unwrap();
    let steps: Vec<_> = log
        .layout_history
        .iter()
        .filter_map(|entry| match &entry.action {
            c600_log::LayoutAction::Step(step) => Some((Some(&entry.id), step)),
            c600_log::LayoutAction::Cursor(_) => None,
        })
        .collect();
    let kept = history.transactions.iter().filter(|t| t.kind == TransactionKind::Workspace);
    let kept = kept.flat_map(|t| &t.records).filter_map(|write| write.value.as_ref()?.payload.as_str());
    let kept: Vec<_> = kept.filter(|data| !data.starts_with(BY_HAND)).collect();
    assert_eq!(steps.len(), kept.len());
    let head = log.saved.layout.as_ref();
    let undo = steps.iter().position(|(id, _)| head.is_some() && *id == head);
    let redo = steps.iter().rposition(|(_, step)| step.parent.as_ref() == head);
    [undo, redo].map(|at| at.map(|at| kept[at].to_owned()))
}

/// Never: what the solver arranged by hand is a step in one place and none in another. The session, the same session
/// opened again, its backup and its log go to the same step with the next undo and the next redo, and the backup reads
/// back whole (`cycle`).
#[test]
fn an_arrangement_by_hand_is_no_step_anywhere() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let agree = |s: &mut Solve, id: &str, then: [Option<&str>; 2]| {
        let then = then.map(|data| data.map(str::to_owned));
        assert_eq!(arrangements(s, s.layer.position().layout), then, "{id}: the session");
        assert_eq!(logged_arrangements(s), then, "{id}: the log");
        let (k, disk) = (common::kernel(), Fs::default());
        Backup::new(&k, None, &disk).meter(&s.layer.store().history_reader(), &s.path).room().unwrap();
        *s = s.cycle(&tmp, id, false);
        assert_eq!(arrangements(s, s.layer.position().layout), then, "{id}: opened again");
    };
    s.commit(word(&[1]));
    s.arrange("YWJj");
    s.arrange("ZGVm");
    s.arrange(&format!("{BY_HAND}Z2hp"));
    agree(&mut s, "arranged", [Some("ZGVm"), None]);
    s.step("layout.undo");
    agree(&mut s, "undone", [Some("YWJj"), Some("ZGVm")]);
    s.arrange(&format!("{BY_HAND}amts"));
    agree(&mut s, "arranged-again", [Some("YWJj"), Some("ZGVm")]);
    s.step("layout.redo");
    s.step("session.undo");
    agree(&mut s, "redone", [Some("ZGVm"), None]);
    s.step("layout.undo");
    s.step("layout.undo");
    agree(&mut s, "back", [None, Some("YWJj")]);
    assert_eq!((s.layer.position().moves.undo, s.layer.position().moves.redo), (0, 1));
}

/// The same for a solve of an earlier build, whose actions do not say where they stand: it keeps the kept run and the undo
/// that its solver had, with the panes moved by hand between them.
#[test]
fn an_older_arrangement_by_hand_is_no_step_anywhere() {
    let tmp = Temp::new();
    let mut s = Solve::older(&tmp, "an-arrangement-by-hand");
    for (id, row, layout, moves) in [
        ("opened", None, (0, 1), (1, 1)),
        ("arranged", Some("layout.redo"), (1, 0), (1, 1)),
        ("moved", Some("session.redo"), (1, 0), (2, 0)),
        ("back", Some("layout.undo"), (0, 1), (2, 0)),
    ] {
        row.into_iter().for_each(|row| s.step(row));
        for opened in [false, true] {
            let at = s.layer.position();
            assert_eq!((at.layout.undo, at.layout.redo), layout, "{id} {opened}");
            assert_eq!((at.moves.undo, at.moves.redo), moves, "{id} {opened}");
            assert_eq!(logged_arrangements(&s), arrangements(&s, at.layout), "{id} {opened}: the log");
            if !opened {
                s = s.cycle(&tmp, id, false);
            }
        }
    }
}

/// Never: a lock or a block of the solver makes a solve that no backup takes, or stands otherwise in its copy: each row that
/// writes one, its steps back and forward at the desk, a set that the solver saves, and the turns that join a block, with
/// Jumble on as well (K2 P5-H). `cycle` compares the records, the histories and the moments.
#[test]
fn the_locks_and_the_blocks_are_the_same_in_a_backup() {
    let k = common::kernel();
    let (from, to) = k.letter_pairs(3).unwrap();
    let at = |slot: i32| k.slot_positions()[slot as usize];
    let mut moved: Vec<i64> =
        from.iter().zip(to).filter(|(from, to)| at(**from) != at(**to)).map(|(from, _)| at(*from).into()).collect();
    moved.sort_unstable();
    moved.dedup();
    let still = (0..).find(|&place| !from.iter().any(|&slot| i64::from(at(slot)) == place)).unwrap();
    let list = |numbers: &[i64]| Value::Array(numbers.iter().copied().map(Value::Int).collect());

    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.layer.pin_menu(ctx(), menu()).unwrap();
    let layer = |version: i64| ("layer", object([("record", text("lock/1")), ("version", Value::Int(version))]));
    let yes = || ("confirm", Value::Bool(true));
    s.act("set.save", object([("kind", text("position")), ("members", list(&[still])), ("name", text("ring"))]));
    let groups = ("groups", Value::Array(vec![text("set/ring")]));
    let holds = object([groups, ("orbits", list(&[])), ("pieces", list(&[])), ("places", list(&[still]))]);
    s.act("protection.layer.save", object([("holds", holds), ("name", text("Cross")), ("on", Value::Bool(true))]));
    for place in [still, still + 1] {
        s.act("protection.position.protect", object([("mode", text("exact")), ("position", Value::Int(place))]));
    }
    s.act("protection.position.release", object([yes(), ("mode", text("both")), ("position", Value::Int(still + 1))]));
    s.commit(word(&[3]));
    let mut s = s.cycle(&tmp, "locked", true);
    s.act("block.add_home", object([("mode", text("exact")), ("positions", list(&[moved[0], moved[1], still]))]));
    let now = s.layer.revision().to_json();
    let turned = [("mode", text("exact")), ("positions", list(&moved[..3])), ("revision", now)];
    s.act("block.add_current", object(turned));
    s.act(
        "block.remove",
        object([("requirement", object([("block", text("home")), ("position", Value::Int(moved[1]))]))]),
    );
    s.step("desk.undo");
    s.step("desk.redo");
    s.commit(word(&[-3]));
    s.commit(word(&[3]));
    let joined = |s: &Solve| s.layer.completion().moments.iter().filter_map(|m| m.kind.block()).collect::<Vec<_>>();
    assert_eq!(joined(&s), ["home", "current"]);
    let mut s = s.cycle(&tmp, "joined", true);
    assert_eq!(joined(&s), ["home", "current"]);

    s.act("protection.layer.switch", object([yes(), layer(1), ("on", Value::Bool(false))]));
    s.act("protection.layer.remove", object([yes(), layer(2)]));
    s.act(JUMBLE_ON_ROW, object([("revision", s.layer.revision().to_json())]));
    s.act("block.remove", object([("requirement", object([("position", Value::Int(moved[2]))]))]));
    // Item 1 is a half turn, so twice leaves everything.
    for _ in 0..2 {
        let pin = MenuPin { set: menu().identity.clone(), order: menu().order.clone() };
        let request = menu_request(&pin.set, &pin.order, 1);
        let half = Binding { request, cap: 1, operation: Operation::MenuDirect, menu: Some(pin) };
        let Value::Object(mut letter) = half.to_json() else { panic!("an object") };
        let cap = ("cap", letter.remove("cap").unwrap());
        let args = [cap, ("letter", Value::Object(letter)), ("revision", s.layer.revision().to_json())];
        s.act(JUMBLE_TWIST_ROW, object(args));
    }
    assert_eq!(joined(&s), ["home", "current", "current"], "a block with other members");
    let s = s.cycle(&tmp, "poses", true);
    assert_eq!(joined(&s), ["home", "current", "current"]);
}

/// Never: a whole backup of an earlier build is refused because that build counted as a step what the solver arranged by hand
/// or a completion without a record. No other count is taken, nor that one once an undo went past it.
#[test]
fn a_backup_that_counted_an_arrangement_by_hand_is_still_whole() {
    let tmp = Temp::new();
    // A turn, a kept run, a turn and a pane that was moved by hand.
    let mut s = Solve::older_at(&tmp, "an-arrangement-by-hand", 4);
    let (k, disk) = (common::kernel(), Fs::default());
    let b = Backup::new(&k, None, &disk);
    let read = |s: &Solve, name: &str, steps: u64, target: u64| {
        let path = tmp.file(name);
        let mut m = s.save(&b, &path);
        let layout = field(field(field(&mut m, "payload"), "saved"), "layout");
        *field(layout, "undo") = codec::nat_text(steps.into());
        *field(layout, "undo_target") = codec::nat_text(target.into());
        let (raw, wire) = (codec::canonical(&m), fs::read(&path).unwrap());
        let mut entries = zip::read(&wire).unwrap();
        entries[0].1 = &raw;
        fs::write(&path, zip::write(&entries).unwrap()).unwrap();
        b.unpack(&path, &tmp.empty(&format!("{name}-read")), &mut |_| {}, &run()).map(|read| assert_eq!(read, m))
    };
    let refused = |answer: Result<(), _>| {
        let e: Error = answer.unwrap_err();
        assert!(e.detail.contains("manifest saved disagrees"), "{e:?}");
    };
    read(&s, "now", 1, 2).unwrap();
    read(&s, "before", 2, 4).unwrap();
    refused(read(&s, "mixed", 2, 2));
    refused(read(&s, "more", 3, 4));
    let Status::Running(job) = s.act("theme.select", object([("family", text("dawn"))])) else { panic!() };
    s.layer.take_program_job().unwrap();
    let output = JobOutput { value: Value::Null, views: vec![], records: [].into() };
    s.layer.finish_program_job_with(job, Ok(output)).unwrap();
    read(&s, "completed", 1, 2).unwrap();
    read(&s, "completed-before", 3, 5).unwrap();
    s.step("layout.undo");
    refused(read(&s, "undone", 2, 4));
}

/// Never: a completion that wrote no record, which no undo reaches, is a step in the backup or in the log.
#[test]
fn a_completion_without_a_record_is_no_step_anywhere() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    s.layout("theme");
    let Status::Running(job) = s.act("theme.select", object([("family", text("dawn"))])) else { panic!() };
    assert_eq!(s.layer.take_program_job().unwrap().job, job);
    let output = JobOutput { value: Value::Null, views: vec![], records: [].into() };
    let receipt = s.layer.finish_program_job_with(job, Ok(output)).unwrap();
    assert!(matches!(receipt.status, Status::Completed(_)));
    assert_eq!(s.layer.position().layout.undo, 1);
    assert_eq!(logged_arrangements(&s), [Some("dawn".to_owned()), None]);
    let mut s = s.cycle(&tmp, "completed", false);
    s.step("layout.undo");
    let s = s.cycle(&tmp, "undone", false);
    assert_eq!((s.layer.position().layout.undo, s.layer.position().layout.redo), (0, 1));
    assert_eq!(logged_arrangements(&s), [None, Some("dawn".to_owned())]);
}

/// Never: a backup forgets that a way is the table's, in the draft or in the notes.
#[test]
fn a_way_of_the_table_is_the_same_in_a_backup() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    for (row, args) in common::a_way_around_core(s.layer.availability("orbit.switch").is_ok()) {
        s.act(row, args);
    }
    let draft = c600_command::solving::draft_ref();
    s.execute(object([("draft", draft.clone())]));
    let notes = |s: &mut Solve| {
        let notes = s.layer.store_mut().notes();
        notes.into_values().map(|note| note.origin).collect::<Vec<_>>()
    };
    let way = notes(&mut s).pop();
    assert!(matches!(&way, Some(Some(c600_command::Origin::Way { ways, .. })) if ways.len() == 1));
    // The commit emptied the draft, and the solver takes its steps back into it.
    s.act("operation.phase.edit", object([("phase", text("Core")), ("word", draft.clone())]));
    let before = notes(&mut s);
    let mut restored = s.cycle(&tmp, "second", false);
    assert_eq!(notes(&mut restored), before);
    assert!(!s.layer.draft_phases()[0].parts.is_empty());
    assert_eq!(restored.layer.draft_phases()[0].parts, s.layer.draft_phases()[0].parts);
    restored.execute(object([("draft", draft)]));
    assert_eq!(notes(&mut restored).pop(), way, "the draft of the backup still says it");
}

#[test]
fn random_words_recipes_partial_undo_rollback_jumble_exit_and_continue() {
    for mut seed in [0x27aac13u64, 0x32501, 0x10007] {
        let tmp = Temp::new();
        let mut s = Solve::new(&tmp);
        s.layer.pin_menu(ctx(), menu()).unwrap();
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..3 + random() % 5 {
            let moves: Vec<_> = (0..1 + random() % 6).map(|_| (random() % 1200 + 1) as i64).collect();
            s.commit(word(&moves));
            if random() % 2 == 0 {
                s.step("session.undo");
                s.step("session.redo");
            }
        }
        s.layout("theme");
        s.act(
            MACRO_SAVE_ROW,
            object([
                ("name", text("cycle")),
                ("confirm", Value::Bool(true)),
                ("word", object([("recipe", word(&[3, -7, 12]))])),
            ]),
        );
        s.act(
            "macro.add",
            object([
                ("phase", text("Core")),
                ("macro", object([("record", text("macro/cycle")), ("version", Value::Int(1))])),
            ]),
        );
        s.execute(object([("draft", c600_command::solving::draft_ref())]));
        s.commit(json::parse(br#"[{"kind":"word","moves":[1,2]},{"kind":"star","orbit":3,"node":5,"sign":1},{"kind":"word","moves":[3]}]"#).unwrap());
        let entry = s.layer.position().order;
        s.act(PARTIAL_UNDO_ROW, object([("entry", Value::Int(entry as i64)), ("move", Value::Int(3))]));
        s.commit(word(&[1]));
        let hint = s.layer.rollback_hint(entry).unwrap();
        s.act(ROLLBACK_ROW, object([("hint", hint.to_json())]));
        s.act(JUMBLE_ON_ROW, object([("revision", s.layer.revision().to_json())]));
        assert!(s.layer.jumbled().is_some());
        let mut again = s.cycle(&tmp, "on", true);
        again.act(JUMBLE_OFF_ROW, object([("revision", again.layer.revision().to_json())]));
        assert!(again.layer.jumbled().is_none());
        again.commit(word(&[5, -2]));
        again.cycle(&tmp, "off", true);
        let mut foreign = ctx().identity(Some(&menu()));
        foreign.menu_order = Some("b".repeat(64));
        let k = common::kernel();
        let disk = Fs::default();
        let b = Backup::new(&k, Some(&foreign), &disk);
        assert_eq!(
            b.unpack(&tmp.file("off.zip"), &tmp.empty("foreign"), &mut |_| {}, &run()).unwrap_err().code,
            codes::IDENTITY
        );
        assert!(!tmp.file("foreign").exists());
    }
}

#[test]
fn a_later_commit_and_replaced_inventory_do_not_enter_the_prefix() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let k = common::kernel();
    let fs = Fs::default();
    let m = ctx().identity(Some(&menu()));
    let b = Backup::new(&k, Some(&m), &fs);
    s.commit(word(&[1]));
    let first = s.layer.store().history_reader().history().unwrap();
    let inventory = object([
        ("active", text("one")),
        (
            "tabs",
            Value::Array(vec![object([
                ("id", text("one")),
                ("file", Value::Null),
                ("saved", Value::Null),
                ("text", text("draft")),
                ("dirty", Value::Bool(true)),
            ])]),
        ),
        ("preferences", Value::Null),
        ("start_actions", Value::Array(vec![])),
    ]);
    let workspace = object([
        ("session", text("s1")),
        ("identity", text(&k.identity().model_id)),
        ("set", text(m.menu_id.as_ref().unwrap())),
        ("order", text(m.menu_order.as_ref().unwrap())),
        ("version", Value::Int(1)),
        ("sha256", text(&c600_digest::sha256_hex(inventory.canonical().as_bytes()))),
        ("inventory", inventory),
    ])
    .canonical();
    let inv = s.path.join("workspace.json");
    fs::write(&inv, &workspace).unwrap();
    let file = tmp.file("snapshot.zip");
    let reader = s.layer.store().history_reader();
    let source = s.path.clone();
    let mut advanced = false;
    b.write(
        &reader,
        &source,
        &file,
        &mut |p| {
            if p.phase == Phase::Capture && p.members == 1 {
                // A synchronous callback would deadlock if the capture still held the store.
                std::thread::scope(|scope| scope.spawn(|| s.commit(word(&[2]))).join().unwrap());
                fs::write(source.join("next"), "other version").unwrap();
                fs::rename(source.join("next"), &inv).unwrap();
                advanced = true;
            }
        },
        &run(),
    )
    .unwrap();
    assert!(advanced);
    let stage = tmp.empty("unpack");
    b.unpack(&file, &stage, &mut |_| {}, &run()).unwrap();
    assert_eq!(SessionDisk::existing(&stage).unwrap().inspect().unwrap(), first);
    assert_eq!(fs::read_to_string(stage.join("workspace.json")).unwrap(), workspace);
    assert_eq!(fs::read_to_string(stage.join("notes")).unwrap().lines().count(), 1);
}

#[test]
fn stop_at_each_phase_and_at_the_last_member_preserves_the_old_file() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("old.zip");
    let reader = s.layer.store().history_reader();
    for phase in [Phase::Capture, Phase::Write, Phase::Verify] {
        let stop = run();
        let mut callback = |p: c600_session::persist::backup::Progress| {
            if p.phase == phase && p.members == 1 {
                stop.store(true, Ordering::Release)
            }
        };
        let err = b.write(&reader, &s.path, &file, &mut callback, &stop).unwrap_err();
        assert_eq!(err.code, code::BY_USER);
        assert!(!file.exists());
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    }
    s.save(&b, &file);
    let bytes = fs::read(&file).unwrap();
    let members = zip::read(&bytes).unwrap().len();
    let stop = run();
    let mut callback = |p: c600_session::persist::backup::Progress| {
        if matches!(p.phase, Phase::Verify | Phase::Unpack) && p.members == members {
            stop.store(true, Ordering::Release)
        }
    };
    assert_eq!(b.write(&reader, &s.path, &file, &mut callback, &stop).unwrap_err().code, code::BY_USER);
    assert_eq!(fs::read(&file).unwrap(), bytes);
    stop.store(false, Ordering::Release);
    assert_eq!(b.unpack(&file, &tmp.empty("stopped"), &mut callback, &stop).unwrap_err().code, code::BY_USER);
    assert!(!tmp.file("stopped").exists());
    let occupied = tmp.empty("occupied");
    fs::write(occupied.join("mine"), "stay").unwrap();
    assert!(b.unpack(&file, &occupied, &mut |_| {}, &run()).is_err());
    assert_eq!(fs::read(occupied.join("mine")).unwrap(), b"stay");
    assert!(b.unpack(&file, &tmp.file("absent"), &mut |_| {}, &run()).is_err());
}

fn field<'a>(v: &'a mut Json, name: &str) -> &'a mut Json {
    let Json::Object(m) = v else { panic!() };
    m.get_mut(name).unwrap()
}

#[test]
fn fp9_inclusive_and_one_over_read_and_write_including_revisited_paths() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2, 3]));
    s.step("session.undo");
    s.step("session.redo");
    let k = common::kernel();
    let disk = Fs::default();
    let file = tmp.file("base.zip");
    let manifest = s.save(&Backup::new(&k, None, &disk), &file);
    let bytes = fs::read(&file).unwrap();
    let archive = zip::read(&bytes).unwrap();
    let decoded = |bytes: &[u8]| {
        if bytes.starts_with(&codec::GZIP_HEADER) {
            codec::unpack_gzip(bytes).unwrap().len()
        } else {
            bytes.len()
        }
    };
    let mut inclusive = Backup::new(&k, None, &disk);
    let rows = [
        ("record_stored", archive.iter().map(|m| m.1.len()).max().unwrap()),
        ("record_decoded", archive.iter().map(|m| decoded(m.1)).max().unwrap()),
        ("bundle_members", archive.len() - 1),
        ("bundle_stored", bytes.len()),
        ("bundle_decoded", archive.iter().map(|m| decoded(m.1)).sum()),
        ("archive_events", 3),
        ("archive_replay", 9),
        ("json_depth", 6),
        ("integer_digits", 7),
    ];
    let reader = s.layer.store().history_reader();
    let report = inclusive.meter(&reader, &s.path).room().unwrap();
    for (row, n) in rows {
        assert_eq!(report[row].used, n as u64, "{row}");
        inclusive = inclusive.limited(row, n as u64);
        let b = Backup::new(&k, None, &disk).limited(row, n as u64 - 1);
        let out = tmp.file("must-not-exist.zip");
        let reader = s.layer.store().history_reader();
        for err in [
            b.write(&reader, &s.path, &out, &mut |_| {}, &run()).unwrap_err(),
            b.unpack(&file, &tmp.empty("failed"), &mut |_| {}, &run()).unwrap_err(),
        ] {
            assert_eq!(err.code, codes::SIZE, "{row}: {err:?}");
            assert!(err.detail.contains(row) && err.detail.contains(&n.to_string()), "{err:?}");
        }
        assert!(!out.exists() && !tmp.file("failed").exists());
    }
    assert_eq!(s.save(&inclusive, &file), manifest);
    assert_eq!(inclusive.unpack(&file, &tmp.empty("ok"), &mut |_| {}, &run()).unwrap(), manifest);
}

#[test]
fn malformed_archives_are_named_and_leave_no_staging_folder() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2]));
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("checked.zip");
    let manifest = s.save(&b, &file);
    let bytes = fs::read(&file).unwrap();
    let entries = zip::read(&bytes).unwrap();
    let refuse = |data: &[u8], why: &str| {
        fs::write(&file, data).unwrap();
        let err = b.unpack(&file, &tmp.empty("stage"), &mut |_| {}, &run()).unwrap_err();
        assert!(err.detail.contains(why) || err.code == why, "expected {why}: {err:?}");
        assert!(!tmp.file("stage").exists());
    };
    let raw = fs::read(s.path.join("journal")).unwrap();
    let index = entries.iter().position(|m| m.1 == raw).unwrap();
    let start = entries[index].1.as_ptr() as usize - bytes.as_ptr() as usize;
    let cut = journal::frame(&journal::scan(&raw).payloads[0]).len();
    for n in [cut - 1, cut] {
        refuse(&bytes[..start + n], "truncated");
        // Also present a complete ZIP with the shortened member's new CRC and BlobRef.
        // A torn last frame must never take the normal session open's repair path.
        let mut m = manifest.clone();
        let Json::List(rows) = field(field(&mut m, "payload"), "members") else { panic!() };
        let name = format!("objects/{}", c600_digest::sha256_hex(&raw[..n]));
        *field(&mut rows[index - 1], "name") = Json::text(&name);
        *field(&mut rows[index - 1], "blob") = codec::blob(&raw[..n]);
        rows.sort_by_key(|r| r.get("name").unwrap().as_text().unwrap().to_owned());
        let mut changed = entries.clone();
        changed[index] = (&name, &raw[..n]);
        changed[1..].sort_by_key(|e| e.0);
        let wire = codec::canonical(&m);
        changed[0].1 = &wire;
        refuse(&zip::write(&changed).unwrap(), if n == cut { "foreign action note" } else { "journal frame" });
    }
    refuse(&bytes[..bytes.len() - 12], "directory");
    let mut broken = bytes.clone();
    broken[start + cut - 1] ^= 1;
    refuse(&broken, "CRC");
    let mut changed = entries.clone();
    changed.swap(1, 2);
    refuse(&zip::write(&changed).unwrap(), "reordered");
    let mut changed = entries.clone();
    changed.pop();
    refuse(&zip::write(&changed).unwrap(), "missing");
    let mut changed = entries.clone();
    changed.push(("surplus", b"!"));
    refuse(&zip::write(&changed).unwrap(), "surplus");
    for (name, why) in [("other", "foreign"), (&"x".repeat(73), "over-long")] {
        let mut changed = entries.clone();
        changed[1].0 = name;
        refuse(&zip::write(&changed).unwrap(), why);
    }
    let mut doubled = bytes.clone();
    let at = entries[2].1.as_ptr() as usize - bytes.as_ptr() as usize;
    doubled[at - 72..at].copy_from_slice(entries[1].0.as_bytes());
    refuse(&doubled, "duplicate");
    let mut changed = entries.clone();
    changed[index].1 = &raw[..cut];
    refuse(&zip::write(&changed).unwrap(), "byte count");
    let mut broken = bytes.clone();
    broken[start - 72..start - 69].copy_from_slice(b"../");
    refuse(&broken, "foreign");
    assert!(!tmp.file("objects").exists());
    for (key, why) in [
        ("model_id", codes::IDENTITY),
        ("menu", codes::IDENTITY),
        ("frames", "frames"),
        ("actions", "actions"),
        ("end", "end"),
        ("replay", "replay"),
        ("journal_bytes", "journal_bytes"),
        ("saved", "saved"),
        ("sha256", codes::DIGEST),
    ] {
        let mut m = manifest.clone();
        let v = match key {
            "model_id" => field(field(&mut m, "identity"), key),
            "sha256" => {
                let Json::List(members) = field(field(&mut m, "payload"), "members") else { panic!() };
                field(field(field(&mut members[0], "blob"), "decoded"), "sha256")
            }
            _ => field(field(&mut m, "payload"), key),
        };
        *v = Json::text(&"0".repeat(64));
        let mut changed = entries.clone();
        let raw = codec::canonical(&m);
        changed[0].1 = &raw;
        refuse(&zip::write(&changed).unwrap(), why);
    }
}

// Faults are injected through the same seekable disk boundary as real saves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    Create,
    Write,
    Sync,
    ReadBack,
    Swap,
    Collision,
    Redirect,
    Replace,
    LostReply,
    ReusedName,
    PanicAfter,
    Barrier,
}
struct Failing(Fs, Fault);
struct Broken(Box<dyn Stream>, Fault);
fn fail() -> io::Error {
    io::Error::other("injected backup failure")
}
impl io::Read for Broken {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(b)?;
        if self.1 == Fault::ReadBack && n > 0 {
            b[0] ^= 1;
        }
        Ok(n)
    }
}
impl io::Write for Broken {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.1 == Fault::Write {
            return Err(fail());
        }
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl io::Seek for Broken {
    fn seek(&mut self, p: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(p)
    }
}
impl Stream for Broken {
    fn sync(&self) -> io::Result<()> {
        if self.1 == Fault::Sync {
            return Err(fail());
        }
        self.0.sync()
    }
}
impl BackupDisk for Failing {
    fn single(&self) -> fn(&fs::File) -> io::Result<()> {
        self.0.single()
    }
    fn hold(&self, p: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        self.0.hold(p, empty)
    }
    fn reserve(&self, p: &Path) -> Result<Box<dyn Folder>, Error> {
        // Resolve an innocent-looking choice to the live folder without a real link.
        if self.1 == Fault::Redirect {
            return Ok(self.0.hold(&p.with_file_name("source"), false).unwrap());
        }
        self.0.reserve(p)
    }
    fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        self.0.open(p)
    }
    fn mkdir(&self, p: &Path) -> io::Result<()> {
        self.0.mkdir(p)
    }
    fn remove(&self, p: &Path, d: bool) -> io::Result<()> {
        self.0.remove(p, d)
    }
    fn create(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        if self.1 == Fault::Create {
            return Err(fail());
        }
        if self.1 == Fault::Swap {
            let out = self.0.create(p)?;
            return Ok(Box::new(Swap(out, self.0.open(&p.with_file_name("other.zip"))?)));
        }
        if self.1 == Fault::Collision && !p.with_file_name("collision").exists() {
            fs::write(p.with_file_name("collision"), p.file_name().unwrap().to_str().unwrap())?;
            fs::write(p, b"old crash file")?;
        }
        Ok(Box::new(Broken(self.0.create(p)?, self.1)))
    }
    fn replace(&self, p: &Path, d: &Path) -> io::Result<()> {
        if self.1 == Fault::Replace {
            return Err(fail());
        }
        self.0.replace(p, d)?;
        match self.1 {
            Fault::LostReply => Err(fail()),
            Fault::ReusedName => {
                fs::write(p, b"another window")?;
                Err(fail())
            }
            Fault::PanicAfter => panic!("lost acknowledgement"),
            _ => Ok(()),
        }
    }
    fn barrier(&self, p: &Path) -> io::Result<()> {
        if self.1 == Fault::Barrier {
            return Err(fail());
        }
        self.0.barrier(p)
    }
}

#[test]
fn stop_or_publish_exactly_once() {
    use c600_command::JobEnd;
    use c600_session::documents::{on_points, Point};
    use c600_session::persist::backup::Publication;
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let reader = s.layer.store().history_reader();
    let file = tmp.file("chosen.zip");
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    for cancel in [true, false] {
        fs::write(&file, b"old").unwrap();
        let stop = run();
        let end = Arc::new(JobEnd::default());
        let rival = end.clone();
        let entered = Arc::new(AtomicBool::new(false));
        let named = entered.clone();
        on_points(Some(Box::new(move |point| {
            if point == Point::Names {
                named.store(true, Ordering::Release);
                if cancel {
                    assert!(rival.decide());
                }
            }
            true
        })));
        let mut calls = 0;
        let outcome = b.write_deciding(&reader, &s.path, &file, &mut |_| {}, &stop, || {
            assert!(entered.load(Ordering::Acquire));
            assert!(disk.reserve(&file).is_err());
            calls += 1;
            let publish = end.decide();
            stop.store(true, Ordering::Release);
            publish
        });
        on_points(None);
        assert_eq!(calls, 1);
        assert!(!end.decide());
        assert!(disk.reserve(&file).is_ok());
        if cancel {
            assert!(matches!(outcome, Publication::NotPublished(e) if e.code == code::BY_USER));
            assert_eq!(fs::read(&file).unwrap(), b"old");
        } else {
            assert!(matches!(outcome, Publication::Published(_)));
            b.verify(&file, &mut |_| {}, &run()).unwrap();
        }
    }
}

#[test]
fn replacement_fates() {
    use c600_session::persist::backup::Publication;
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let reader = s.layer.store().history_reader();
    let file = tmp.file("chosen.zip");
    for fault in [Fault::Replace, Fault::LostReply, Fault::PanicAfter, Fault::Barrier, Fault::ReusedName] {
        fs::write(&file, b"old").unwrap();
        let disk = Failing(Fs::default(), fault);
        let b = Backup::new(&k, None, &disk);
        let mut calls = 0;
        let outcome = b.write_deciding(&reader, &s.path, &file, &mut |_| {}, &run(), || {
            calls += 1;
            true
        });
        assert_eq!(calls, 1);
        match fault {
            Fault::Replace => {
                assert!(matches!(outcome, Publication::NotPublished(_)));
                assert_eq!(fs::read(&file).unwrap(), b"old");
                continue;
            }
            Fault::Barrier => assert!(matches!(outcome, Publication::DurabilityUncertain(..))),
            _ => assert!(matches!(outcome, Publication::Unknown(e) if e.code == code::COMMIT_FATE)),
        }
        b.verify(&file, &mut |_| {}, &run()).unwrap();
        let left: Vec<_> =
            fs::read_dir(&tmp.0).unwrap().map(|e| e.unwrap().path()).filter(|p| p != &file && p != &s.path).collect();
        if fault == Fault::ReusedName {
            assert_eq!(left.len(), 1);
            assert_eq!(fs::read(&left[0]).unwrap(), b"another window");
        } else {
            assert!(left.is_empty());
        }
    }
}

#[test]
fn failure_before_or_after_verified_replacement_is_distinguishable() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("saved.zip");
    let original = tmp.file("source.zip");
    let manifest = s.save(&b, &original);
    let reader = s.layer.store().history_reader();
    for fault in [Fault::Create, Fault::Write, Fault::Sync, Fault::ReadBack, Fault::Replace, Fault::Barrier] {
        fs::write(&file, b"old").unwrap();
        let failing = Failing(Fs::default(), fault);
        let io = Backup::new(&k, None, &failing);
        let e = io.write(&reader, &s.path, &file, &mut |_| {}, &run()).unwrap_err();
        if fault == Fault::Barrier {
            assert_eq!(e.code, c600_session::code::DISK_FULL);
            assert_eq!(b.verify(&file, &mut |_| {}, &run()).unwrap(), manifest);
        } else {
            assert_eq!(fs::read(&file).unwrap(), b"old", "{fault:?}");
        }
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 3);
        if matches!(fault, Fault::Create | Fault::Write | Fault::Sync | Fault::Barrier) {
            assert!(io.unpack(&original, &tmp.empty("out"), &mut |_| {}, &run()).is_err());
            assert!(!tmp.file("out").exists());
        }
    }
    let start = s.layer.snapshot().digest().to_owned();
    fs::remove_file(s.path.join("objects").join(start)).unwrap();
    assert!(b
        .write(&reader, &s.path, &file, &mut |_| {}, &run())
        .unwrap_err()
        .detail
        .contains("missing record object"));
}

#[test]
fn missing_doubled_and_foreign_notes_remain_unknown() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    s.commit(word(&[2]));
    s.commit(word(&[3]));
    let notes = s.path.join("notes");
    let raw = fs::read_to_string(&notes).unwrap();
    let lines: Vec<_> = raw.lines().collect();
    fs::write(notes, format!("{}\n{}\n{}\nforeign\n", lines[0], lines[0], lines[2])).unwrap();
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("notes.zip");
    let m = s.save(&b, &file);
    assert_eq!(
        m.get("payload").unwrap().get("missing_notes"),
        Some(&Json::List(vec![Json::text("1"), Json::text("2")]))
    );
    assert_eq!(m.get("payload").unwrap().get("notes"), Some(&Json::text("1")));
    let stage = tmp.empty("restore");
    b.unpack(&file, &stage, &mut |_| {}, &run()).unwrap();
    assert_eq!(fs::read_to_string(stage.join("notes")).unwrap(), format!("{}\n", lines[2]));
}

use c600_command::{DocumentKind, Documents};
use c600_session::documents::{DocumentStore, Folders, FsFiles, SharedDocuments};

fn documents(s: &Solve) -> SharedDocuments {
    let mut store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(Folders::new(&s.path).unwrap()),
        "session.c600log",
    );
    store.set_session_files(Box::new(FsFiles::inside(&s.path, "saves").unwrap()));
    store.exit_by_journal();
    let docs = SharedDocuments::new(store);
    docs.restore().unwrap();
    docs
}

#[test]
fn exit_drafts() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    let mut docs = documents(&s);
    let doc = docs.create(DocumentKind::Script).unwrap();
    let id = doc.get("document").unwrap().as_str().unwrap();
    docs.with(|s| s.edit(id, b"// never saved")).unwrap();
    docs.exit().unwrap();
    let after = s.cycle(&tmp, "copy", false);
    let back = documents(&after);
    assert_eq!(back.with(|s| s.unsaved()), 1);
    assert_eq!(back.with(|s| s.document(id)).unwrap().get("contents"), Some(&text("// never saved")));
    let log = "saves/session.c600log";
    assert_eq!(fs::read(after.path.join(log)).unwrap(), fs::read(s.path.join(log)).unwrap());
}

fn workspace(s: &Solve, reference: Option<&str>) {
    let k = common::kernel();
    let m = ctx().identity(Some(&menu()));
    let inventory = object([
        ("active", text("one")),
        (
            "tabs",
            Value::Array(vec![object([
                ("id", text("one")),
                ("text", text("mine")),
                ("dirty", Value::Bool(true)),
                ("file", reference.map_or(Value::Null, text)),
                ("saved", reference.map_or(Value::Null, |_| text(&"a".repeat(64)))),
            ])]),
        ),
        ("preferences", Value::Null),
        ("start_actions", Value::Array(vec![])),
    ]);
    let value = object([
        ("session", text("s1")),
        ("identity", text(&k.identity().model_id)),
        ("set", text(m.menu_id.as_ref().unwrap())),
        ("order", text(m.menu_order.as_ref().unwrap())),
        ("version", Value::Int(1)),
        ("sha256", text(&c600_digest::sha256_hex(inventory.canonical().as_bytes()))),
        ("inventory", inventory),
    ]);
    fs::write(s.path.join("workspace.json"), value.canonical()).unwrap();
}

#[test]
fn opening_undo() {
    for earlier in [false, true] {
        let tmp = Temp::new();
        let mut s = Solve::new(&tmp);
        let genesis = fs::read(s.path.join("journal")).unwrap();
        let start = s.path.join(if earlier { "previous" } else { "start" });
        fs::create_dir(&start).unwrap();
        fs::write(start.join("journal"), &genesis).unwrap();
        s.act("session.new", object([("session", text("s1")), ("confirm", Value::Bool(true))]));
        workspace(&s, None);
        let mut copy = s.cycle(&tmp, "copy", true);
        // lifecycle::prepare on a new path has no origin mapping.
        let has_previous = copy.path.join("previous").exists() || !copy.path.join("start/journal").is_file();
        assert!(!has_previous, "opening undo would look for another solve");
        assert_eq!(fs::read(copy.path.join("start/journal")).unwrap(), genesis);
        let history = SessionDisk::existing(&copy.path.join("start")).unwrap().inspect().unwrap();
        assert!(history.transactions.is_empty() && history.damaged.is_none());
        copy.layer.arm_opening_undo(1, |store, steps| store.undo_opening(steps));
        copy.step("session.undo");
        assert_eq!(copy.layer.position().moves.undo, 0);
    }
}

#[test]
fn other_solve() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let root = tmp.empty("closed");
    fs::create_dir(root.join("nested")).unwrap();
    for name in ["journal", "notes", "workspace.json", "nested/file"] {
        let dest = root.join(name);
        fs::write(&dest, b"precious").unwrap();
        let error = b.write(&s.layer.store().history_reader(), &s.path, &dest, &mut |_| {}, &run()).err();
        assert!(fs::read(&dest).unwrap() == b"precious", "{name} replaced");
        assert!(error.unwrap().detail.contains("session"));
    }
}

/// The place that a link leads to decides: beside a folder called "Journal" the backup is written, in a solve it is not.
#[test]
fn a_link_is_judged_by_where_it_leads() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let own = tmp.empty("own");
    fs::create_dir(own.join("journal")).unwrap();
    let (link, inside) = (own.join("link"), own.join("inside"));
    let kept = tmp.empty("kept");
    common::link_folder(&link, &kept);
    common::link_folder(&inside, &s.path);
    for dest in [own.join("beside"), link.join("behind")] {
        s.save(&b, &dest);
        assert!(dest.is_file());
    }
    let error = b.write(&s.layer.store().history_reader(), &s.path, &inside.join("out"), &mut |_| {}, &run()).err();
    assert!(error.is_some() && !s.path.join("out").exists());

    // Neither the backup's own name nor the staging folder may be a link.
    let whole = own.join("beside");
    assert!(b.write(&s.layer.store().history_reader(), &s.path, &link, &mut |_| {}, &run()).is_err());
    let (stage, empty) = (own.join("stage"), tmp.empty("empty"));
    common::link_folder(&stage, &empty);
    assert!(b.unpack(&whole, &stage, &mut |_| {}, &run()).is_err());
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    b.unpack(&whole, &empty, &mut |_| {}, &run()).unwrap();
    // The solve itself is written from behind a link.
    s.save(&b, &own.join("again"));
    b.write(&s.layer.store().history_reader(), &inside, &own.join("through"), &mut |_| {}, &run()).unwrap();
}

#[test]
fn stage_in_solve() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let zip = tmp.file("out");
    s.save(&b, &zip);
    let stage = tmp.empty("source/stage");
    let error = b.unpack(&zip, &stage, &mut |_| {}, &run()).err();
    assert_eq!(fs::read_dir(stage).unwrap().count(), 0);
    assert!(error.unwrap().detail.contains("session"));
}

#[test]
fn saved_tab() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let opened = Folders::new(&s.path).unwrap().grant(&tmp.empty("scripts")).unwrap();
    workspace(&s, Some(&format!("{opened}/puzzle/main.6cs")));
    let copy = s.cycle(&tmp, "copy", true);
    let name = "workspace.json";
    let copied = json::parse(&fs::read(copy.path.join(name)).unwrap()).unwrap();
    let tab = &copied.get("inventory").unwrap().get("tabs").unwrap().as_array().unwrap()[0];
    assert_eq!(tab.get("file"), Some(&text("main.6cs")));
    assert_eq!(tab.get("saved"), Some(&text(&"a".repeat(64))));
    let v = fs::read(s.path.join(name)).unwrap();
    fs::write(s.path.join(name), [b" \n".as_slice(), &v].concat()).unwrap();
    s.cycle(&tmp, "spaced", true);
}

#[test]
fn stop_between_frames() {
    fn worker<T: Send + 'static>(value: T) -> T {
        value
    }
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    s.step("session.undo");
    let mut meter = worker(Meter::new(s.layer.store().history_reader(), &s.path));
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let stop = run();
    let mut frames = Vec::new();
    let stopped = meter.refresh(&b, 7, &stop, &mut |n| {
        frames.push(n);
        stop.store(true, Ordering::Release);
    });
    assert!(matches!(stopped.capacity, Capacity::Stopped));
    assert_eq!(frames, [1]);
    let answer = meter.refresh(&b, 8, &run(), &mut |n| frames.push(n));
    assert_eq!(answer.generation, 8);
    let Capacity::Known(rows) = answer.capacity else { panic!() };
    assert_eq!(rows["archive_replay"].used, 2);
    assert_eq!(frames, [1, 2, 3]);
}

#[test]
fn room_tracks_live_documents() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[3]));
    let mut docs = documents(&s);
    let reply = docs.create(DocumentKind::Script).unwrap();
    let id = reply.get("document").unwrap().as_str().unwrap();
    let mut meter = Meter::new(s.layer.store().history_reader(), &s.path);
    let k = common::kernel();
    let disk = Fs::default();
    let m = ctx().identity(Some(&menu()));
    let base = || Backup::new(&k, Some(&m), &disk);
    workspace(&s, None);
    let path = s.path.join("workspace.json");
    let live = fs::read(&path).unwrap();
    workspace(&s, Some("a longer reference"));
    let mut frames = 0;
    let mut sizes = vec![];
    for (i, text) in ["one", "two", "longer", "longer"].into_iter().enumerate() {
        docs.with(|d| d.edit(id, text.as_bytes())).unwrap();
        let bytes = c600_log::write(&docs.session().unwrap()).unwrap();
        let snapshot = || {
            let b = base().drafts(Drafts::Given(&bytes), true);
            if i == 3 {
                b
            } else {
                b.workspace(&live)
            }
        };
        let file = tmp.file("live.zip");
        s.save(&snapshot(), &file);
        let actual = file.metadata().unwrap().len();
        sizes.push(actual);
        for limit in [actual, actual - 1] {
            let b = snapshot().limited("bundle_stored", limit);
            let reading = meter.refresh(&b, i as u64, &run(), &mut |_| frames += 1);
            assert_eq!(reading.generation, i as u64);
            let Capacity::Known(rows) = reading.capacity else { panic!() };
            let row = rows["bundle_stored"];
            assert_eq!((row.used, row.allowed), (actual, limit));
            assert_eq!(rows["inventory_bytes"].allowed, 16 << 20);
            let result = b.write(&s.layer.store().history_reader(), &s.path, &file, &mut |_| {}, &run());
            assert_eq!(result.err().map(|e| e.code), (limit < actual).then_some(codes::SIZE));
        }
        let mut bad = bytes;
        bad[0] ^= 1;
        let b = base().drafts(Drafts::Given(&bad), true);
        let failed = meter.refresh(&b, 99, &run(), &mut |_| frames += 1);
        assert!(matches!(failed.capacity, Capacity::Unknown(e) if e.code == codes::FORMAT));
    }
    assert_eq!(frames, 2);
    assert_eq!(sizes[0], sizes[1]);
    assert!(sizes[2] > sizes[1] && sizes[3] > sizes[2]);
}

#[test]
fn late_notes_and_failed_reads_keep_the_prefix() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    let path = s.path.join("notes");
    let line = fs::read(&path).unwrap();
    let mut meter = Meter::new(s.layer.store().history_reader(), &s.path);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let mut frames = 0;
    for lines in 0..=2 {
        fs::write(&path, line.repeat(lines)).unwrap();
        let result = meter.refresh(&b, 1, &run(), &mut |_| frames += 1);
        let Capacity::Known(rows) = result.capacity else { panic!() };
        let dest = tmp.file("check.zip");
        s.save(&b, &dest);
        assert_eq!(rows["bundle_stored"].used, dest.metadata().unwrap().len());
        let journal = s.path.join("journal");
        let held = s.path.join("held");
        fs::rename(&journal, &held).unwrap();
        let reading = meter.refresh(&b, 2, &run(), &mut |_| frames += 1);
        assert!(matches!(reading.capacity, Capacity::Unknown(e) if e.code == codes::FORMAT));
        fs::rename(held, journal).unwrap();
    }
    assert_eq!(frames, 2);
}

#[test]
fn room_at_commit() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk).limited("archive_replay", 5).limited("archive_events", 1);
    let reader = s.layer.store().history_reader();
    let folder = s.path.clone();
    let mut meter = b.meter(&reader, &folder);
    assert_eq!(meter.room().unwrap()["archive_events"].used, 0);
    s.commit(word(&[1, 2, 3]));
    let first = meter.room().unwrap();
    assert_eq!(first["archive_replay"].used, 3);
    assert_eq!(first["archive_events"].used, 1);
    s.step("session.undo");
    let used = meter.room().unwrap();
    assert_eq!((used["archive_replay"].used, used["archive_replay"].allowed), (6, 5));
    assert_eq!((used["archive_events"].used, used["archive_events"].allowed), (2, 1));
    s.step("session.redo");
    let usage = meter.room().unwrap();
    assert_eq!(usage["archive_replay"].used, 9);
    assert_eq!(meter.room().unwrap(), usage);
    assert!(!tmp.file("out").exists());
    let full = Backup::new(&k, None, &disk);
    let manifest = s.save(&full, &tmp.file("out"));
    let wire = fs::read(tmp.file("out")).unwrap();
    let archive = zip::read(&wire).unwrap();
    assert_eq!(usage["manifest_bytes"].used, codec::canonical(&manifest).len() as u64);
    assert_eq!(usage["bundle_members"].used, archive.len() as u64 - 1);
    assert_eq!(usage["bundle_stored"].used, wire.len() as u64);
    assert_eq!(
        usage["bundle_decoded"].used,
        archive
            .iter()
            .map(|(_, b)| if b.starts_with(&codec::GZIP_HEADER) {
                codec::unpack_gzip(b).unwrap().len() as u64
            } else {
                b.len() as u64
            })
            .sum::<u64>()
    );
    assert_eq!(usage["record_stored"].used, archive.iter().map(|(_, b)| b.len() as u64).max().unwrap());
    assert_eq!(usage["record_decoded"].used, 4 * c600_kernel::SLOTS as u64);
    assert_eq!(usage["json_depth"].used, 6);
    assert_eq!(usage["integer_digits"].used, 7);
    assert_eq!(usage.len(), 10);
}

#[test]
fn manifest_first_charge() {
    let tmp = Temp::new();
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("bomb");
    let mut bytes = zip::write(&[("manifest.json", b"!")]).unwrap();
    for at in [18, 22] {
        bytes[at..at + 4].copy_from_slice(&67_108_864u32.to_le_bytes());
    }
    fs::write(&file, bytes).unwrap();
    let e = b.verify(&file, &mut |_| {}, &run()).unwrap_err();
    assert!(e.code == codes::SIZE && e.detail.contains("manifest"), "{e:?}");
    let s = Solve::new(&tmp);
    let reader = s.layer.store().history_reader();
    let small = Backup::new(&k, None, &disk).limited("bundle_members", 2).limited("archive_events", 1);
    let bound = small.meter(&reader, &s.path).room().unwrap()["manifest_bytes"].allowed as u32;
    assert_eq!(bound, 65_536 + 512 * 2 + 10);
    for n in [bound, bound + 1] {
        let mut bytes = zip::write(&[("manifest.json", b"!")]).unwrap();
        for at in [18, 22] {
            bytes[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        fs::write(&file, bytes).unwrap();
        let err = small.verify(&file, &mut |_| {}, &run()).unwrap_err();
        if n == bound {
            assert_eq!(err.detail, "truncated manifest")
        } else {
            assert_eq!(err.code, codes::SIZE)
        }
    }
}

#[test]
fn memory_source() {
    use c600_session::disk::MemDisk;
    let tmp = Temp::new();
    let k = common::kernel();
    let mem = MemDisk::new();
    let store = JournalStore::create(Box::new(mem.clone())).unwrap();
    let layer = CommandLayer::new(k.clone(), Table::h08(), secret(), store, "mem", k.solved(), ProtectedSet::none());
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let zip = tmp.file("out");
    let mut s = Solve::serve(layer, PathBuf::new(), "memory");
    s.commit(word(&[2, 3]));
    let reader = s.layer.store().history_reader();
    b.write(&reader, Path::new(""), &zip, &mut |_| {}, &run()).unwrap();
    let copy = tmp.empty("copy");
    b.unpack(&zip, &copy, &mut |_| {}, &run()).unwrap();
    assert_eq!(fs::read(copy.join("journal")).unwrap(), mem.durable("journal").unwrap());
    assert_eq!(SessionDisk::existing(&copy).unwrap().inspect().unwrap(), reader.history().unwrap());
}

#[test]
fn naming_turn() {
    use c600_session::documents::{on_points, Point};
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let named = Arc::new(AtomicBool::new(false));
    let flag = named.clone();
    on_points(Some(Box::new(move |p| {
        if p == Point::Names {
            flag.store(true, Ordering::Release);
        }
        true
    })));
    s.save(&b, &tmp.file("ok"));
    on_points(None);
    assert!(named.load(Ordering::Acquire), "missed shared naming turn");
}

#[test]
fn unknown_and_crash_files() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    fs::create_dir(s.path.join("saves")).unwrap();
    let names = [
        ".workspace-22-0",
        "saves/c600-0123456789abcdef.tmp",
        "saves/session.unread-1.c600log",
        "other.mine",
        "objects/extra",
    ];
    for name in names {
        fs::write(s.path.join(name), b"unique").unwrap();
    }
    let m = s.save(&b, &tmp.file("zip"));
    let exclusions = String::from_utf8(codec::canonical(m.get("payload").unwrap().get("excluded").unwrap())).unwrap();
    assert!(exclusions.contains("possible interrupted temporary file"));
    let crash = tmp.file("c600-0123456789abcdef.tmp");
    fs::write(&crash, b"prior attempt").unwrap();
    let e = b.write(&s.layer.store().history_reader(), &s.path, &crash, &mut |_| {}, &run()).unwrap_err();
    assert_eq!(e.code, codes::FORMAT);
    assert_eq!(fs::read(crash).unwrap(), b"prior attempt");
    for name in names {
        assert_eq!(fs::read(s.path.join(name)).unwrap(), b"unique");
        assert!(!exclusions.contains(name));
    }
}

#[test]
fn between_commit_and_note() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let k = common::kernel();
    let root = tmp.file("active");
    let mut store = JournalStore::create(Box::new(FsDisk::new(&root).unwrap())).unwrap();
    s.commit(word(&[1, 2]));
    let h = s.layer.store().history_reader().history().unwrap();
    let line = fs::read_to_string(s.path.join("notes")).unwrap();
    let note = c600_command::Note::read(line.trim().as_bytes()).unwrap().1;
    assert_eq!(store.begin(&h.genesis), Fate::Durable);
    assert_eq!(store.transact(&h.transactions[0]), Fate::Durable);
    let reader = store.history_reader();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let (tx, rx) = std::sync::mpsc::channel();
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sent_hook = std::sync::Arc::clone(&sent);
    struct ResetHook;
    impl Drop for ResetHook {
        fn drop(&mut self) {
            c600_session::persist::backup::on_pending_note(None);
        }
    }
    let _reset = ResetHook;
    c600_session::persist::backup::on_pending_note(Some(Box::new(move |order| {
        if !sent_hook.swap(true, std::sync::atomic::Ordering::AcqRel) {
            let _ = tx.send(order);
        }
    })));
    let worker = std::thread::spawn(move || {
        let order = rx
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("backup did not wait for the pending action note");
        assert_eq!(order, 1);
        assert!(store.note(&note));
    });
    let manifest = b.write(&reader, &root, &tmp.file("out"), &mut |_| {}, &run()).unwrap();
    drop(_reset);
    worker.join().unwrap();
    assert!(sent.load(std::sync::atomic::Ordering::Acquire), "backup must have observed pending_note");
    assert_eq!(manifest.get("payload").unwrap().get("notes"), Some(&Json::text("1")));
}

#[test]
fn settled_digest() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let path = s.path.join("journal");
    let frames = journal::scan(&fs::read(&path).unwrap());
    let payload = String::from_utf8(frames.payloads[0].clone()).unwrap().replace("\"s1\"", "\"s2\"");
    assert_ne!(payload.as_bytes(), frames.payloads[0]);
    fs::write(path, journal::frame(payload.as_bytes())).unwrap();
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let err = b.write(&s.layer.store().history_reader(), &s.path, &tmp.file("out"), &mut |_| {}, &run()).unwrap_err();
    assert_eq!(err.detail, "source differs from settled journal");
}

struct Swap(Box<dyn Stream>, Box<dyn Stream>);
impl io::Read for Swap {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.1.read(buf)
    }
}
impl io::Seek for Swap {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.1.seek(pos)
    }
}
impl io::Write for Swap {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl Stream for Swap {
    fn sync(&self) -> io::Result<()> {
        self.0.sync()
    }
}

#[test]
fn valid_but_different_readback() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    s.save(&Backup::new(&k, None, &disk), &tmp.file("other.zip"));
    s.commit(word(&[12]));
    let out = tmp.file("out");
    fs::write(&out, b"prior").unwrap();
    let disk = Failing(disk, Fault::Swap);
    let e = Backup::new(&k, None, &disk)
        .write(&s.layer.store().history_reader(), &s.path, &out, &mut |_| {}, &run())
        .unwrap_err();
    assert_eq!(e.detail, "backup readback");
    assert_eq!(fs::read(out).unwrap(), b"prior");
}

#[test]
fn temporary_collision() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Failing(Fs::default(), Fault::Collision);
    s.save(&Backup::new(&k, None, &disk), &tmp.file("out"));
    let name = fs::read_to_string(tmp.file("collision")).unwrap();
    assert_eq!(fs::read(tmp.file(&name)).unwrap(), b"old crash file");
}

#[test]
fn live_drafts_and_disclosure() {
    use c600_session::persist::backup::Drafts;
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[3]));
    let mut docs = documents(&s);
    let reply = docs.create(DocumentKind::Script).unwrap();
    let id = reply.get("document").unwrap().as_str().unwrap();
    docs.with(|d| d.edit(id, b"at exit")).unwrap();
    docs.exit().unwrap();
    let log = "saves/session.c600log";
    let old = fs::read(s.path.join(log)).unwrap();
    docs.with(|d| d.edit(id, b"newer")).unwrap();
    let live = c600_log::write(&docs.session().unwrap()).unwrap();
    let disk = Fs::default();
    let k = common::kernel();
    for (source, complete, bytes, label) in
        [(Drafts::Folder, false, &old, "folder"), (Drafts::Given(&live), true, &live, "given")]
    {
        let zip = tmp.file("out");
        let b = Backup::new(&k, None, &disk).drafts(source, complete);
        let m = s.save(&b, &zip);
        let p = m.get("payload").unwrap();
        let d = p.get("drafts").unwrap();
        assert_eq!(d.get("source"), Some(&Json::text(label)));
        assert_eq!(d.get("complete"), Some(&Json::Bool(complete)));
        assert_eq!(d.get("documents"), Some(&Json::text("1")));
        let omitted = String::from_utf8(codec::canonical(p.get("excluded").unwrap())).unwrap();
        assert_eq!(omitted.contains("unsaved documents in memory"), !complete);
        let Json::List(items) = p.get("members").unwrap() else { panic!() };
        let member = items.iter().find(|row| row.get("role") == Some(&Json::text("drafts"))).unwrap();
        assert_eq!(member.get("blob"), Some(&codec::store_blob(bytes).0));
        let stage = tmp.empty(label);
        b.unpack(&zip, &stage, &mut |_| {}, &run()).unwrap();
        assert_eq!(&fs::read(stage.join(log)).unwrap(), bytes);
        let room = b.meter(&s.layer.store().history_reader(), &s.path).room().unwrap();
        assert_eq!(room["bundle_stored"].used, zip.metadata().unwrap().len());
        let mut wrong = m.clone();
        *field(field(field(&mut wrong, "payload"), "drafts"), "documents") = Json::text("2");
        let wire = fs::read(&zip).unwrap();
        let mut parts = zip::read(&wire).unwrap();
        let raw = codec::canonical(&wrong);
        parts[0].1 = &raw;
        fs::write(&zip, zip::write(&parts).unwrap()).unwrap();
        assert!(b.unpack(&zip, &tmp.empty("bad"), &mut |_| {}, &run()).unwrap_err().detail.contains("drafts"));
        assert!(!tmp.file("bad").exists());
    }
    assert_eq!(fs::read(s.path.join(log)).unwrap(), old);
    let b = Backup::new(&k, None, &disk).drafts(Drafts::Given(b"broken"), true);
    let file = tmp.file("old");
    fs::write(&file, b"intact").unwrap();
    let e = b.write(&s.layer.store().history_reader(), &s.path, &file, &mut |_| {}, &run()).unwrap_err();
    assert!(e.detail.contains("drafts"));
    assert_eq!(fs::read(file).unwrap(), b"intact");
}

#[test]
fn destination_refusals_before_output() {
    use c600_session::documents::Places;
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let places = Places::default();
    let disk = Fs::new(places.clone(), c600_session::fresh::one_name);
    let b = Backup::new(&k, None, &disk);
    let reader = s.layer.store().history_reader();
    let files = FsFiles::new(&tmp.0).unwrap();
    let _reserved = places.acquire(&files, "busy").unwrap().unwrap();
    let _stage = places.acquire(&files, "reserved").unwrap().unwrap();
    let out = tmp.file("out");
    s.save(&b, &out);
    fs::write(tmp.file("busy"), b"held").unwrap();
    let stage = tmp.empty("reserved");
    let wrong = tmp.empty("directory");
    let file = tmp.file("busy");
    let live = s.path.join("notes");
    for (path, why) in [(&wrong, "plain file"), (&file, "in use"), (&live, "inside session")] {
        let mut writing = false;
        let e = b.write(&reader, &s.path, path, &mut |p| writing |= p.phase == Phase::Write, &run()).unwrap_err();
        assert!(e.detail.contains(why) && !writing, "{why} {e:?}");
    }
    let redirect = Failing(Fs::default(), Fault::Redirect);
    let mut writing = false;
    let error = Backup::new(&k, None, &redirect)
        .write(&reader, &s.path, &tmp.file("apparently-outside"), &mut |p| writing |= p.phase == Phase::Write, &run())
        .unwrap_err();
    assert!(error.detail.contains("inside session") && !writing, "{error:?}");
    assert_eq!(fs::read(file).unwrap(), b"held");
    for (path, why) in [(&stage, "in use"), (&out, "plain folder")] {
        let e = b.unpack(&out, path, &mut |_| {}, &run()).unwrap_err();
        assert!(e.detail.contains(why), "{e:?}");
    }
    assert_eq!(fs::read_dir(&stage).unwrap().count(), 0);
    assert!(!live.exists());
}

#[test]
fn second_link_guard() {
    // The host supplies its by-handle check on Windows. This safe fixture
    // identifies an alias by the lock already held under its other name.
    fn single(f: &fs::File) -> io::Result<()> {
        f.try_lock().map_err(|_| io::Error::other("second link"))?;
        f.unlock()
    }
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::new(Default::default(), single);
    let b = Backup::new(&k, None, &disk);
    let reader = s.layer.store().history_reader();
    let dst = tmp.file("out");
    fs::write(&dst, b"untouched").unwrap();
    for (path, alias) in [(&dst, "alias"), (&s.path.join("journal"), "second")] {
        let other = tmp.file(alias);
        fs::hard_link(path, &other).unwrap();
        let held = fs::File::open(&other).unwrap();
        held.try_lock().unwrap();
        let mut writing = false;
        let e = b.write(&reader, &s.path, &dst, &mut |p| writing |= p.phase == Phase::Write, &run()).unwrap_err();
        assert!(e.detail.contains("link") && !writing, "{e:?}");
        drop(held);
        fs::remove_file(other).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"untouched");
    }
}

#[test]
fn inventory_has_no_file_authority() {
    use c600_session::persist::inventory;
    let tab = |id: &str, saved: &str| {
        object([
            ("id", text(id)),
            ("dirty", Value::Bool(false)),
            ("text", text("here")),
            ("file", text("../../never-open-this")),
            ("saved", text(saved)),
        ])
    };
    let good = tab("x", &"b".repeat(64));
    let build = |tabs: Vec<Value>| {
        object([("active", text("x")), ("tabs", Value::Array(tabs)), ("start_actions", Value::Array(vec![]))])
    };
    inventory::validate(&build(vec![good.clone()])).unwrap();
    for tabs in
        [vec![], vec![good.clone(), good.clone()], vec![tab("x", "abc")], vec![good.clone(), tab("", &"b".repeat(64))]]
    {
        assert!(inventory::validate(&build(tabs)).is_err());
    }
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    workspace(&s, Some("../../never-open-this"));
    s.cycle(&tmp, "opaque", true);
}

#[test]
fn portable_metadata_has_no_local_paths() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let disk = Fs::default();
    let k = common::kernel();
    let pin = ctx().identity(Some(&menu()));
    let b = Backup::new(&k, Some(&pin), &disk);
    let zip = tmp.file("portable");
    workspace(&s, Some(r"C:\private-sentinel\mine.6cs"));
    fs::write(s.path.join("private-sentinel.tmp"), b"x").unwrap();
    let manifest = s.save(&b, &zip);
    let wire = fs::read(&zip).unwrap();
    for (_, data) in zip::read(&wire).unwrap() {
        let decoded = if data.starts_with(&[31, 139]) { codec::unpack_gzip(data).unwrap() } else { data.to_vec() };
        assert!(!decoded.windows(16).any(|w| w == b"private-sentinel"));
    }
    let exclusions = manifest.get("payload").unwrap().get("excluded").unwrap();
    let Json::List(items) = exclusions else { panic!() };
    assert!(items.contains(&Json::text("external document links detached")));
    let dir = tmp.empty("copy");
    b.unpack(&zip, &dir, &mut |_| {}, &run()).unwrap();
    let data = fs::read(dir.join("workspace.json")).unwrap();
    let checked = c600_session::persist::inventory::read(
        &data,
        "s1",
        &k.identity().model_id,
        pin.menu_id.as_ref().unwrap(),
        pin.menu_order.as_ref().unwrap(),
    )
    .unwrap();
    let tab = &checked.get("inventory").unwrap().get("tabs").unwrap().as_array().unwrap()[0];
    assert_eq!(tab.get("file"), Some(&text("mine.6cs")));
    assert_eq!(tab.get("text"), Some(&text("mine")));
}

#[test]
fn handed_survives_without_account_registry() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    s.layer.run_handed_out(vec!["a".repeat(64)], "{\"producer\":{\"kind\":\"program\"}}\n", Some("source.6cs".into()));
    let original = s.layer.store_mut().handed_out(1 << 20);
    assert!(!original.is_empty());
    let foreign = String::from_utf8(original.clone()).unwrap().replace("\"v\":1", "\"v\":2");
    assert!(s.layer.store_mut().hand_out(foreign.as_bytes(), false));
    assert!(s.layer.store_mut().hand_out(br#"{"broken":"C:\\private-sentinel"#, false));
    let zip = tmp.file("backup");
    let manifest = s.save(&b, &zip);
    let dir = tmp.empty("copy");
    b.unpack(&zip, &dir, &mut |_| {}, &run()).unwrap();
    assert_eq!(fs::read(dir.join("handed")).unwrap(), original);
    let Json::List(items) = manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert!(items.contains(&Json::text("unknown handed evidence")));
    let mut store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
    assert_eq!(store.handed_out(5 << 20), original);
}

use c600_session::persist::backup::{Snapshot, Tab};

fn tabs(bytes: Vec<u8>) -> Snapshot {
    Snapshot {
        active: Some("one".into()),
        preferences: Some("{\"theme\":\"dawn\"}".into()),
        tabs: vec![Tab {
            id: "one".into(),
            name: None,
            kind: DocumentKind::Script,
            saved: None,
            dirty: true,
            contents: Arc::new(bytes),
        }],
    }
}

#[test]
fn newest_handed_lines() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.layer.run_handed_out(vec!["a".repeat(64)], "{}\n", None);
    let newest = s.layer.store_mut().handed_out(1 << 20);
    assert!(!newest.is_empty());
    let mut long = vec![b'x'; (5 << 20) + 1];
    long.extend_from_slice(&newest);
    assert!(s.layer.store_mut().hand_out(&long, true));
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let path = tmp.file("evidence");
    s.save(&b, &path);
    let dir = tmp.empty("copy");
    b.unpack(&path, &dir, &mut |_| {}, &run()).unwrap();
    assert_eq!(fs::read(dir.join("handed")).ok(), Some(newest));
}

#[test]
fn metadata_is_filtered_by_field() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let m = ctx().identity(Some(&menu()));
    workspace(&s, Some(r"C:\private-sentinel\~notes.6cs"));
    let path = s.path.join("workspace.json");
    let mut envelope = json::parse(&fs::read(&path).unwrap()).unwrap();
    let Value::Object(fields) = &mut envelope else { panic!() };
    let Value::Object(inventory) = fields.get_mut("inventory").unwrap() else { panic!() };
    let look = text("theme=~dawn\ncharacter=\\");
    inventory.insert("preferences".into(), look.clone());
    inventory.insert("recent_file".into(), text(r"C:\private-sentinel\mine"));
    let digest = c600_digest::sha256_hex(fields["inventory"].canonical().as_bytes());
    fields.insert("sha256".into(), text(&digest));
    fs::write(&path, envelope.canonical()).unwrap();
    let b = Backup::new(&k, Some(&m), &disk);
    let zip = tmp.file("meta");
    let manifest = s.save(&b, &zip);
    let dir = tmp.empty("copy");
    b.unpack(&zip, &dir, &mut |_| {}, &run()).unwrap();
    let bytes = fs::read(dir.join("workspace.json")).unwrap();
    let value = json::parse(&bytes).unwrap();
    let inv = value.get("inventory").unwrap();
    assert_eq!(inv.get("preferences"), Some(&look));
    assert_eq!(inv.get("tabs").unwrap().as_array().unwrap()[0].get("file"), Some(&text("~notes.6cs")));
    assert!(!fs::read(&zip).unwrap().windows(16).any(|w| w == b"private-sentinel"));
    let Json::List(omitted) = manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert!(omitted.contains(&Json::text("local metadata omitted")));
}

#[test]
fn reference_preferences_keep_settings() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let mut docs = tabs(b"author".to_vec());
    docs.preferences = Some(
        object([("theme", text("~dawn")), ("character", text("\\")), ("file", text(r"C:\private-sentinel\mine"))])
            .canonical(),
    );
    let basis = s.layer.store().history_reader().basis().unwrap();
    let b = Backup::new(&k, None, &disk).documents(&docs, &basis);
    let zip = tmp.file("preferences");
    let manifest = s.save(&b, &zip);
    let dir = tmp.empty("copy");
    b.unpack(&zip, &dir, &mut |_| {}, &run()).unwrap();
    let back = Snapshot::read(&mut fs::File::open(dir.join("saves/documents")).unwrap()).unwrap();
    let settings = json::parse(back.preferences.unwrap().as_bytes()).unwrap();
    assert_eq!(settings.get("theme"), Some(&text("~dawn")));
    assert_eq!(settings.get("character"), Some(&text("\\")));
    assert!(settings.get("file").is_none());
    let Json::List(omitted) = manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert!(omitted.contains(&Json::text("local metadata omitted")));
}

/// The line beside the journal that keeps the time is known, and named as nothing foreign.
#[test]
fn the_line_of_the_time_is_no_unrelated_entry() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let (k, disk) = (common::kernel(), Fs::default());
    let foreign = |name: &str, zip: &str| {
        fs::write(s.path.join(name), b"1 x\n").unwrap();
        let manifest = s.save(&Backup::new(&k, None, &disk), &tmp.file(zip));
        let Json::List(omitted) = manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
        omitted.contains(&Json::text("unrelated session entries"))
    };
    assert!(!foreign("timer", "timed"));
    assert!(foreign("other", "foreign"));
}

#[test]
fn folder_uses_selected_tabs() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let mut d = documents(&s);
    let doc = d.create(DocumentKind::Script).unwrap();
    let id = doc.get("document").unwrap().as_str().unwrap();
    d.with(|s| s.edit(id, b"old")).unwrap();
    d.exit().unwrap();
    d.with(|s| s.edit(id, b"new")).unwrap();
    d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap().select(&run()).unwrap();
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let zip = tmp.file("selected");
    s.save(&b, &zip);
    let dir = tmp.empty("copy");
    b.unpack(&zip, &dir, &mut |_| {}, &run()).unwrap();
    let store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
    let mut restored = DocumentStore::new(
        k,
        Table::h08(),
        store.history_reader(),
        Box::new(Folders::new(&dir).unwrap()),
        "session.c600log",
    );
    restored.set_session_files(Box::new(FsFiles::inside(&dir, "saves").unwrap()));
    let back = SharedDocuments::new(restored);
    back.restore().unwrap();
    assert_eq!(back.with(|s| s.document(id)).unwrap().get("contents"), Some(&text("new")));
}

#[test]
fn menu_required_before_writing() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let mut d = documents(&s);
    d.exit().unwrap();
    let doc = d.create(DocumentKind::Script).unwrap();
    let id = doc.get("document").unwrap().as_str().unwrap();
    d.with(|s| s.edit(id, b"selected")).unwrap();
    workspace(&s, None);
    let ws = Arc::new(fs::read(s.path.join("workspace.json")).unwrap());
    let m = ctx().identity(Some(&menu()));
    let cp = d.capture(move || Some(ws.clone())).unwrap().checkpoint(Some(&m), &mut |_| {}, &run()).unwrap();
    cp.select(&run()).unwrap();
    let mut store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(Folders::new(&s.path).unwrap()),
        "session.c600log",
    );
    store.set_session_files(Box::new(FsFiles::inside(&s.path, "saves").unwrap()));
    let mut next = SharedDocuments::new(store);
    assert!(next.restore().is_err());
    assert!(next.exit().is_err());
    assert!(next.capture(|| None).is_err());
    next.restore_with_menu(Some(&m)).unwrap();
    assert_eq!(next.with(|s| s.document(id)).unwrap().get("contents"), Some(&text("selected")));
    drop(next);

    // A read that failed for a while is tried again with the menu that it had, and the texts join those of that time.
    let saves = s.path.join("saves");
    let selected = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let archive = saves.join(selected.get("file").unwrap().as_str().unwrap());
    let mut store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(Folders::new(&s.path).unwrap()),
        "session.c600log",
    );
    store.set_session_files(Box::new(FsFiles::inside(&s.path, "saves").unwrap()));
    let mut later = SharedDocuments::new(store);
    fs::rename(&archive, tmp.file("aside")).unwrap();
    assert!(later.restore_with_menu(Some(&m)).is_err());
    let doc = later.create(DocumentKind::Script).unwrap();
    assert_eq!(doc.get("document").unwrap().as_str().unwrap(), id);
    assert!(later.exit().is_err());
    fs::rename(tmp.file("aside"), &archive).unwrap();
    later.exit().unwrap();
    assert_eq!(later.with(|s| s.document(&format!("{id}-2"))).unwrap().get("contents"), Some(&text("selected")));
    assert_eq!(later.with(|s| s.open_documents().len()), 2);
}

#[test]
fn v1_detached_exit_and_reopen() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let mut d = documents(&s);
    d.create(DocumentKind::Script).unwrap();
    d.create(DocumentKind::Script).unwrap();
    let mut log = d.session().unwrap();
    let old = c600_log::write(&log).unwrap();
    let path = tmp.file("old");
    let b = Backup::new(&k, None, &disk);
    let mut manifest = s.save(&Backup::new(&k, None, &disk).drafts(Drafts::Given(&old), true), &path);
    // A v1 carrier can contain the entire native log including reference preferences.
    log.preferences = Some("{}".into());
    let native = c600_log::write(&log).unwrap();
    let bytes = fs::read(&path).unwrap();
    let mut entries = zip::read(&bytes).unwrap();
    let name = format!("objects/{}", c600_digest::sha256_hex(&native));
    let i = entries.iter().position(|(_, data)| *data == old).unwrap();
    entries[i] = (&name, &native);
    entries[1..].sort_by_key(|e| e.0);
    *field(&mut manifest, "version") = Json::Int(1);
    let payload = field(&mut manifest, "payload");
    for key in ["member_stored_bytes", "member_decoded_bytes"] {
        let n = field(payload, key);
        *n = codec::nat_text(codec::nat(n).unwrap() - old.len() as u128 + native.len() as u128);
    }
    let Json::List(rows) = field(payload, "members") else { panic!() };
    *field(&mut rows[i - 1], "name") = Json::text(&name);
    *field(&mut rows[i - 1], "blob") = codec::blob(&native);
    rows.sort_by_key(|r| r.get("name").unwrap().as_text().unwrap().to_owned());
    let raw = codec::canonical(&manifest);
    entries[0].1 = &raw;
    fs::write(&path, zip::write(&entries).unwrap()).unwrap();
    let dir = tmp.empty("copy");
    b.unpack(&path, &dir, &mut |_| {}, &run()).unwrap();
    let store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
    let open = || {
        let mut d = DocumentStore::new(
            k.clone(),
            Table::h08(),
            store.history_reader(),
            Box::new(Folders::new(&dir).unwrap()),
            "session.c600log",
        );
        d.set_session_files(Box::new(FsFiles::inside(&dir, "saves").unwrap()));
        let back = SharedDocuments::new(d);
        back.restore().unwrap();
        back
    };
    let mut back = open();
    back.with(|s| s.edit("untitled-1", b"edited")).unwrap();
    back.close("untitled-2", true).unwrap();
    back.exit().unwrap();
    drop(back);
    let next = open();
    assert_eq!(next.with(|s| s.document("untitled-1")).unwrap().get("contents"), Some(&text("edited")));
    assert_eq!(next.with(|s| s.open_documents().len()), 1);
}

#[test]
fn repeated_meter_converts_folder_drafts() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let mut log = documents(&s).session().unwrap();
    log.documents.push(c600_log::OpenDocument {
        identity: c600_log::DocumentIdentity::Untitled("sample".into()),
        kind: "script".into(),
        contents: vec![b'x'; 1_500_000],
        dirty: true,
        saved: None,
    });
    fs::create_dir(s.path.join("saves")).unwrap();
    fs::write(s.path.join("saves/session.c600log"), c600_log::write(&log).unwrap()).unwrap();
    let zip = tmp.file("measured");
    let reader = s.layer.store().history_reader();
    let mut meter = Meter::new(reader, &s.path);
    for limit in [4_000_000, 1_200_000, 1_200_000] {
        let b = Backup::new(&k, None, &disk).limited("record_decoded", limit);
        s.save(&b, &zip);
        let Capacity::Known(rows) = meter.refresh(&b, 0, &run(), &mut |_| {}).capacity else { panic!() };
        assert_eq!(rows["bundle_stored"].used, zip.metadata().unwrap().len());
    }
}

#[test]
fn split_tabs_are_complete_or_refused() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let disk = Fs::default();
    let k = common::kernel();
    let reader = s.layer.store().history_reader();
    let pin = reader.basis().unwrap();
    let docs = tabs(vec![0xff; 8193]);
    let make = || Backup::new(&k, None, &disk).chunks(1024).documents(&docs, &pin);
    let b = make();
    let path = tmp.file("zip");
    fs::create_dir(s.path.join("saves")).unwrap();
    fs::write(s.path.join("saves/session.c600log"), b"stale").unwrap();
    let m = s.save(&b, &path);
    let dir = tmp.empty("copy");
    b.unpack(&path, &dir, &mut |_| {}, &run()).unwrap();
    assert!(!dir.join("saves/session.c600log").exists());
    let back = Snapshot::read(&mut fs::File::open(dir.join("saves/documents")).unwrap()).unwrap();
    assert_eq!(back, docs);
    let rows = b.meter(&reader, &s.path).room().unwrap();
    assert_eq!(rows["bundle_stored"].used, path.metadata().unwrap().len());
    let wire = fs::read(&path).unwrap();
    let limited = make().limited("bundle_decoded", rows["bundle_decoded"].used - 1);
    assert_eq!(limited.write(&reader, &s.path, &path, &mut |_| {}, &run()).unwrap_err().code, codes::SIZE);
    let stop = run();
    let err = b
        .write(
            &reader,
            &s.path,
            &path,
            &mut |p| {
                if p.phase == Phase::Capture && p.members == 5 {
                    stop.store(true, Ordering::Release)
                }
            },
            &stop,
        )
        .unwrap_err();
    assert_eq!(err.code, code::BY_USER);
    assert_eq!(fs::read(&path).unwrap(), wire);
    for (role, index) in [("documents", "999"), ("future", "0")] {
        let mut changed = m.clone();
        let Json::List(items) = field(field(&mut changed, "payload"), "members") else { panic!() };
        let row = items.iter_mut().find(|r| r.get("role") == Some(&Json::text("documents"))).unwrap();
        *field(row, "role") = Json::text(role);
        *field(row, "index") = Json::text(index);
        let raw = codec::canonical(&changed);
        let mut entries = zip::read(&wire).unwrap();
        entries[0].1 = &raw;
        fs::write(&path, zip::write(&entries).unwrap()).unwrap();
        assert_eq!(b.unpack(&path, &tmp.empty("bad"), &mut |_| {}, &run()).unwrap_err().code, codes::FORMAT);
        assert!(!tmp.file("bad").exists());
    }
}

/// The solver turns, and a run of a program hands words out, before the worker comes to the copy: it is the one that would have
/// been written at the admission, byte for byte.
#[test]
fn what_comes_after_the_admission_neither_enters_nor_stops_a_backup() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();
    let docs = tabs(vec![1]);
    let words = |n: u8| vec![(n as char).to_string().repeat(64)];
    let path = s.path.clone();
    s.commit(word(&[3]));
    // First without any word handed out, then behind one.
    for round in 0..2 {
        let pin = reader.basis().unwrap();
        let b = Backup::new(&k, None, &disk).documents(&docs, &pin);
        let written = |name: &str| {
            let file = tmp.file(&format!("{name}-{round}"));
            b.write(&reader, &path, &file, &mut |_| {}, &run()).map(|_| fs::read(&file).unwrap())
        };
        let early = written("early").unwrap();
        s.layer.run_handed_out(words(b'1' + round), "{}\n", None);
        assert_eq!(written("handed").as_ref(), Ok(&early), "{round}");
        s.commit(word(&[5]));
        assert_eq!(written("turned").as_ref(), Ok(&early), "{round}");
        let dir = tmp.empty(&format!("copy-{round}"));
        b.unpack(&tmp.file(&format!("turned-{round}")), &dir, &mut |_| {}, &run()).unwrap();
        let handed = fs::read_to_string(dir.join("handed")).unwrap_or_default();
        assert_eq!((handed.contains(&words(b'1')[0]), handed.contains(&words(b'2')[0])), (round == 1, false));
        assert!(fs::metadata(dir.join("journal")).unwrap().len() < fs::metadata(path.join("journal")).unwrap().len());
    }
    // Another opening of the solve is not the one that was admitted.
    let pin = reader.basis().unwrap();
    drop((s, reader));
    let other = JournalStore::open_pending(SessionDisk::existing(&path).unwrap().prepare()).unwrap();
    let file = tmp.file("other");
    let b = Backup::new(&k, None, &disk).documents(&docs, &pin);
    assert!(b.write(&other.history_reader(), &path, &file, &mut |_| {}, &run()).is_err());
    assert!(!file.exists());
}

#[test]
fn legal_stored_log_crosses_member_limit() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let reader = s.layer.store().history_reader();
    let mut log = documents(&s).session().unwrap();
    log.documents.push(c600_log::OpenDocument {
        identity: c600_log::DocumentIdentity::Path(r"\\private-sentinel\one.6cs".into()),
        kind: "script".into(),
        dirty: true,
        saved: Some("b".repeat(64)),
        contents: vec![],
    });
    let n = c600_log::wire::RECORD_DECODED - c600_log::write(&log).unwrap().len();
    log.documents[0].contents = vec![b'x'; n];
    let stored = c600_log::write(&log).unwrap();
    assert!(stored.len() > c600_log::wire::RECORD_DECODED);
    drop(log);
    let path = tmp.file("archive");
    let b = Backup::new(&k, None, &disk).drafts(Drafts::Given(&stored), true);
    b.write(&reader, &s.path, &path, &mut |_| {}, &run()).unwrap();
    let dir = tmp.empty("restored");
    b.unpack(&path, &dir, &mut |_| {}, &run()).unwrap();
    let back = Snapshot::read(&mut fs::File::open(dir.join("saves/documents")).unwrap()).unwrap();
    assert_eq!(back.tabs[0].name.as_deref(), Some("one.6cs"));
    assert_eq!(back.tabs[0].contents.len(), n);
    assert!(back.tabs[0].contents.iter().all(|&b| b == b'x'));
}

#[test]
fn older_backup_needs_no_document_member() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let path = tmp.file("old");
    let mut m = s.save(&b, &path);
    *field(&mut m, "version") = Json::Int(1);
    let Json::List(names) = field(field(&mut m, "payload"), "excluded") else { panic!() };
    names.push(Json::text("saves/private-sentinel"));
    let raw = codec::canonical(&m);
    let wire = fs::read(&path).unwrap();
    let mut entries = zip::read(&wire).unwrap();
    entries[0].1 = &raw;
    fs::write(&path, zip::write(&entries).unwrap()).unwrap();
    let dir = tmp.empty("restore");
    let public = b.unpack(&path, &dir, &mut |_| {}, &run()).unwrap();
    assert!(!codec::canonical(&public).windows(16).any(|w| w == b"private-sentinel"));
    assert_eq!(fs::read(dir.join("journal")).unwrap(), fs::read(s.path.join("journal")).unwrap());
}

#[test]
fn a_bad_text_never_becomes_a_complete_backup() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let disk = Fs::default();
    let k = common::kernel();
    let reader = s.layer.store().history_reader();
    let pin = reader.basis().unwrap();
    let mut docs = tabs(vec![0; 8192]);
    docs.tabs[0].dirty = false;
    let b = Backup::new(&k, None, &disk).documents(&docs, &pin);
    let path = tmp.file("prior");
    fs::write(&path, b"before").unwrap();
    assert_eq!(b.write(&reader, &s.path, &path, &mut |_| {}, &run()).unwrap_err().code, codes::FORMAT);
    assert_eq!(fs::read(&path).unwrap(), b"before");
}

/// Point 6 — Must never happen: refreshing the solve's capacity meter re-walks all 5,000 files on every refresh when
/// the folder tree has not changed.
#[test]
fn meter_refresh_with_5000_files_does_not_rewalk_whole_tree() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    let objects = s.path.join("objects");
    for i in 0..5_000u64 {
        let name = format!("{i:064x}");
        let p = objects.join(name);
        if !p.exists() {
            fs::write(&p, b"0").unwrap();
        }
    }
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let mut meter = Meter::new(s.layer.store().history_reader(), &s.path);

    let t0 = std::time::Instant::now();
    let first = meter.refresh(&b, 1, &run(), &mut |_| {});
    let first_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let Capacity::Known(rows0) = first.capacity else { panic!("initial refresh failed") };

    let t1 = std::time::Instant::now();
    for gen in 2..=6 {
        let r = meter.refresh(&b, gen, &run(), &mut |_| {});
        let Capacity::Known(rows) = r.capacity else { panic!("refresh {gen} failed") };
        assert_eq!(rows, rows0);
    }
    let repeat_ms = t1.elapsed().as_secs_f64() * 1000.0 / 5.0;
    eprintln!(
        "MEASURE meter_refresh 5000 files: first={first_ms:.1} ms, repeat_avg={repeat_ms:.1} ms, walks={}",
        meter.tree_walks()
    );
    assert_eq!(
        meter.tree_walks(),
        1,
        "meter re-walked the whole 5,000-file tree on unchanged refreshes ({} walks)",
        meter.tree_walks()
    );

    // Adding an unexpected file in objects/ invalidates the cache and updates bundle_stored.
    fs::write(objects.join("extra"), b"not-an-object").unwrap();
    let after = meter.refresh(&b, 7, &run(), &mut |_| {});
    let Capacity::Known(rows1) = after.capacity else { panic!("post-change refresh failed") };
    let dest = tmp.file("check.zip");
    s.save(&b, &dest);
    assert_eq!(rows1["bundle_stored"].used, dest.metadata().unwrap().len());
}

/// A notebook that names a picture of each of these bytes, and the pictures in the session's own files.
fn illustrated(s: &Solve, pictures: &[Vec<u8>]) -> Snapshot {
    use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
    let mut book = Notebook::new("Rings").unwrap();
    let store = s.path.join("saves/pictures");
    fs::create_dir_all(&store).unwrap();
    for (at, bytes) in pictures.iter().enumerate() {
        let sha256 = c600_digest::sha256_hex(bytes);
        fs::write(store.join(&sha256), bytes).unwrap();
        let (name, bytes) = (format!("p{at}.png"), bytes.len() as u64);
        let body = Body::Picture { name, sha256, bytes, caption: String::new() };
        notebook::apply(&mut book, Edit::Insert { at, cell: Cell { id: format!("c{at}"), body, extra: vec![] } })
            .unwrap();
    }
    let mut docs = tabs(notebook::write(&book));
    docs.tabs[0].kind = DocumentKind::Notebook;
    docs
}
/// The manifest's rows of pictures.
fn picture_rows(m: &Json) -> Vec<Json> {
    let Json::List(members) = m.get("payload").unwrap().get("members").unwrap() else { panic!() };
    members.iter().filter(|m| m.get("role") == Some(&Json::text("pictures"))).cloned().collect()
}
const PICTURES_OUT: &str = "pictures that a notebook names";

/// Never: a solve that is not backed up for the size of its pictures. The solve goes first, then each picture for which
/// there is room, and the measure says the same as the writer.
#[test]
fn pictures_give_way_to_the_solve() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();
    let pin = reader.basis().unwrap();
    let mut log = documents(&s).session().unwrap();
    let docs = illustrated(&s, &[vec![1; 200_000], vec![2; 1_500_000], vec![3; 200_000]]);
    let row = ("bundle_stored", 1_560_000);
    for (what, limits, expected) in [
        ("room for all", vec![], 3),
        ("room for two", vec![row], 2),
        ("a member too large", vec![("record_decoded", 1_200_000)], 2),
        ("no member more", vec![("bundle_members", 5)], 1),
    ] {
        let fresh = || Backup::new(&k, None, &disk).documents(&docs, &pin);
        let b = limits.iter().fold(fresh(), |b, (row, max)| b.limited(row, *max));
        let file = tmp.file(&format!("{expected}-{}", limits.len()));
        let m = b.write(&reader, &s.path, &file, &mut |_| {}, &run()).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        let Json::List(left_out) = m.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
        assert_eq!(picture_rows(&m).len(), expected, "{what}");
        assert_eq!(left_out.contains(&Json::text(PICTURES_OUT)), expected < 3, "{what}");
        assert_eq!(m.get("version"), Some(&Json::Int(3)), "{what}");
        let room = b.meter(&reader, &s.path).room().unwrap();
        assert_eq!(room["bundle_stored"].used, file.metadata().unwrap().len(), "{what}");
        assert!(room.iter().all(|(_, row)| row.used <= row.allowed), "{what}: {room:?}");
        fs::remove_file(file).unwrap();
    }
    // The drafts of a log bring theirs along as well.
    log.documents.push(c600_log::OpenDocument {
        identity: c600_log::DocumentIdentity::Untitled("untitled-1".into()),
        kind: "notebook".into(),
        dirty: true,
        saved: None,
        contents: docs.tabs[0].contents.to_vec(),
    });
    let log = c600_log::write(&log).unwrap();
    let m = Backup::new(&k, None, &disk).drafts(Drafts::Given(&log), true);
    let m = m.write(&reader, &s.path, &tmp.file("log"), &mut |_| {}, &run()).unwrap();
    let Json::List(members) = m.get("payload").unwrap().get("members").unwrap() else { panic!() };
    assert!(members.iter().any(|m| m.get("role") == Some(&Json::text("drafts"))));
    assert_eq!(picture_rows(&m).len(), 3);
    // A notebook without a picture is one that an earlier build does not know either.
    let docs = illustrated(&s, &[]);
    let m = Backup::new(&k, None, &disk).documents(&docs, &pin);
    let m = m.write(&reader, &s.path, &tmp.file("none"), &mut |_| {}, &run()).unwrap();
    assert_eq!((picture_rows(&m).len(), m.get("version")), (0, Some(&Json::Int(3))));
}

/// Never: a backup that lacks a picture which one of its texts names and passes for whole, one with a picture that no text
/// names, or one that says it lacks what it has.
#[test]
fn a_backup_that_is_silent_about_a_picture_is_refused() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();
    let pin = reader.basis().unwrap();
    let docs = illustrated(&s, &[vec![1; 300], vec![2; 300]]);
    let file = tmp.file("whole");
    let b = Backup::new(&k, None, &disk).documents(&docs, &pin);
    let m = b.write(&reader, &s.path, &file, &mut |_| {}, &run()).unwrap();
    let wire = fs::read(&file).unwrap();
    let rows = picture_rows(&m);
    let name = |row: &Json| row.get("name").and_then(Json::as_text).unwrap().to_owned();
    let size = |payload: &mut Json, name: &str, by: i128| {
        let size = codec::nat(field(payload, name)).unwrap() as i128 + by;
        *field(payload, name) = codec::nat_text(size as u128);
    };
    // Takes the last picture out, and changes the rest of the manifest as it must be then.
    let without = |version: i64, says: bool| {
        let mut m = m.clone();
        *field(&mut m, "version") = Json::Int(version);
        let payload = field(&mut m, "payload");
        let last = rows.iter().find(|row| row.get("index") == Some(&Json::text("1"))).unwrap();
        let Json::List(members) = field(payload, "members") else { panic!() };
        members.retain(|row| row != last);
        size(payload, "member_stored_bytes", -300);
        size(payload, "member_decoded_bytes", -300);
        if says {
            let Json::List(left_out) = field(payload, "excluded") else { panic!() };
            left_out.push(Json::text(PICTURES_OUT));
        }
        (m, Some(name(last)))
    };
    let says_so = |mut m: Json| {
        let Json::List(left_out) = field(field(&mut m, "payload"), "excluded") else { panic!() };
        left_out.push(Json::text(PICTURES_OUT));
        m
    };
    let version = |mut m: Json, version| {
        *field(&mut m, "version") = Json::Int(version);
        m
    };
    for (what, (m, gone), reads) in [
        ("as it was", (m.clone(), None), true),
        ("one is left out, and it says so", without(3, true), true),
        ("one is left out without a word", without(3, false), false),
        ("one is left out without a word in the older form", without(2, false), false),
        ("it has them all and says that it lacks one", (says_so(m.clone()), None), false),
        ("it has them in the older form", (version(m.clone(), 2), None), false),
        ("a form of a later build", (version(m.clone(), 4), None), false),
    ] {
        let raw = codec::canonical(&m);
        let mut entries = zip::read(&wire).unwrap();
        entries.retain(|(name, _)| Some(name.to_string()) != gone);
        entries[0].1 = &raw;
        fs::write(&file, zip::write(&entries).unwrap()).unwrap();
        let read = b.verify(&file, &mut |_| {}, &run());
        assert_eq!(read.is_ok(), reads, "{what}: {:?}", read.err());
    }

    // A picture that the texts do not name.
    let other = illustrated(&s, &[vec![1; 300]]);
    let one = Backup::new(&k, None, &disk).documents(&other, &pin);
    let one = one.write(&reader, &s.path, &file, &mut |_| {}, &run()).unwrap();
    assert_eq!(picture_rows(&one).len(), 1);
    let few = fs::read(&file).unwrap();
    let mut entries = zip::read(&few).unwrap();
    let full = zip::read(&wire).unwrap();
    let more = rows.iter().find(|row| name(row) != name(&picture_rows(&one)[0])).unwrap().clone();
    let bytes = full.iter().find(|(at, _)| name(&more) == *at).unwrap().1;
    let mut m = one.clone();
    let payload = field(&mut m, "payload");
    let Json::List(members) = field(payload, "members") else { panic!() };
    let mut row = more.clone();
    *field(&mut row, "index") = Json::text("1");
    members.push(row);
    members.sort_by_key(|row| name(row));
    size(payload, "member_stored_bytes", 300);
    size(payload, "member_decoded_bytes", 300);
    let raw = codec::canonical(&m);
    let at = name(&more);
    entries[0].1 = &raw;
    entries.push((&at, bytes));
    entries[1..].sort_by_key(|(name, _)| name.to_string());
    fs::write(&file, zip::write(&entries).unwrap()).unwrap();
    let refused = b.verify(&file, &mut |_| {}, &run()).unwrap_err();
    assert_eq!((refused.code, refused.detail.as_str()), (codes::FORMAT, "a picture that no document names"));
}
