//! K2 SM-03 (draft; owner, 25 December 2026): the record of a solve, and the solver's own words on it. Each test is one
//! case that must never happen; `c600-session`'s `solve_record.rs` has the ones of the disk, a backup and a log.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use c600_command::macros::macro_record;
use c600_command::{
    code, draft_args, solving, Caller, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, Fate,
    HeadlessFrames, ImportPlan, Invocation, JobOutput, LogFormat, Made, MemoryRecorder, MemoryStore, Overlay,
    Provenance, Receipt, RecordValue, Reserved, Secret, Shell, Status, Table, Transaction, JUMBLE_ON_ROW,
    LOG_IMPORT_ROW, MACRO_METADATA_ROW, MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW,
    RECORD_FILE_ROW, RECORD_ROW, SCRAMBLE_ROW, TWIST_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet};

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NOTE: &str = "solve.record.note";
const COMPLETION: &str = "session.completion";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}

fn menu() -> Menu {
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    Menu::from_record(&ctx(), json::parse(&fixture).unwrap().get("menu").unwrap()).unwrap()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

fn back(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

fn reference(solve: u64, entry: Option<u64>) -> Value {
    json::object([("entry", entry.map_or(Value::Null, number)), ("solve", number(solve))])
}

fn words(solve: u64, entry: Option<u64>, said: &str) -> Value {
    json::object([("record", reference(solve, entry)), ("text", text(said))])
}

/// The arguments of `workspace.set` for a record that holds a text.
fn kept(record: &str, payload: &str) -> Value {
    json::object([("payload", text(payload)), ("provenance", text("{}")), ("record", text(record))])
}

/// A clock whose day a test sets; each reading is a second later.
static CLOCK: AtomicU64 = AtomicU64::new(0);
const DAY: u64 = 86_400;

fn clock() -> SystemTime {
    // 26 December 2026, 08:00 UTC.
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_272_000 + CLOCK.fetch_add(1, Ordering::SeqCst))
}

/// The files that a document service wrote, by their places.
type Files = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

/// A document service that knows one log, whose line is these letters from solved, and writes the files of the layer.
struct OneLog(Vec<i64>, Files);

fn checked() -> CheckedFile {
    CheckedFile { file: "a.c600log".into(), sha256: SHA.into() }
}

fn none<T>() -> Result<T, Error> {
    Err(Error::new(code::ARGUMENT_FORM, "not in this test"))
}

impl Documents for OneLog {
    fn create(&mut self, _: DocumentKind) -> Result<Value, Error> {
        none()
    }
    fn open(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn save(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn save_as(&mut self, _: &str, _: &str) -> Result<Value, Error> {
        none()
    }
    fn compile(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn close(&mut self, _: &str, _: bool) -> Result<Value, Error> {
        none()
    }
    fn check(&mut self, _: &str) -> Result<Value, Error> {
        none()
    }
    fn export(&mut self, _: LogFormat, _: &str) -> Result<Value, Error> {
        none()
    }
    fn reserve(&mut self, _: LogFormat, _: &str) -> Result<Reserved, Error> {
        none()
    }
    fn reserve_made(&mut self, made: Made, destination: &str) -> Result<Reserved, Error> {
        Ok(Reserved::new((made, destination.to_owned())))
    }
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        let Ok(admitted) = reserved.take().unwrap().downcast::<(Made, String)>() else { return none() };
        self.1.lock().unwrap().insert(admitted.1, admitted.0.bytes);
        Ok(json::object([("format", text(admitted.0.format)), (admitted.0.holds.0, number(admitted.0.holds.1 as u64))]))
    }
    fn import_plan(&mut self, _: &CheckedFile) -> Result<ImportPlan, Error> {
        let k = kernel();
        let state = match k.derive(&k.solved(), &k.word(&self.0).unwrap(), &ProtectedSet::none()).unwrap() {
            Derivation::Derived(derived) => derived.state.digest().to_owned(),
            Derivation::Refused(refused) => panic!("{refused:?}"),
        };
        Ok(ImportPlan {
            checked: checked(),
            model: k.identity().model_id,
            start: k.solved().digest().to_owned(),
            line: word(&self.0),
            state,
            preferences: None,
            left_out: Default::default(),
        })
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        Ok("checkpoint".to_owned())
    }
    fn exit(&mut self) -> Result<Value, Error> {
        none()
    }
}

/// A provenance reader that accepts every block.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("{}".to_owned())
    }
}

struct Solve {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
    files: Files,
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

fn refusal(receipt: &Receipt) -> &'static str {
    match &receipt.status {
        Status::Refused(error) => error.code,
        other => panic!("not refused: {other:?}"),
    }
}

/// The journal's layer, whatever it says of the journal.
fn open(store: MemoryStore) -> CommandLayer {
    CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), menu()).unwrap()
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(ctx(), menu()).unwrap();
        Solve::over(layer)
    }

    /// A solve that begins with a mixed puzzle: a star of orbit 33 and one of orbit 20.
    fn mixed() -> (Solve, u64) {
        let mut f = Solve::new();
        let begun = f.import(&[star(33), star(20)].concat());
        (f, begun)
    }

    fn over(mut layer: CommandLayer) -> Solve {
        layer.set_settle(std::time::Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        layer.set_wall_clock(clock);
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new(), files: Files::default() }
    }

    /// The same solve opened again from its journal.
    fn reopened(&self) -> Solve {
        let layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        Solve::over(layer)
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which must land, and gives the action's order.
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn preview_of(&mut self, args: Value) -> Value {
        let receipt = self.press("operation.preview", args);
        let Status::Running(id) = receipt.status else { panic!("{:?}", receipt.status) };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        json::object([("preview", number(id))])
    }

    /// Commits the word `letters` and gives its order.
    fn turn(&mut self, letters: &[i64]) -> u64 {
        let args = self.preview_of(draft_args(&word(letters)));
        self.done("operation.execute", args)
    }

    /// Commits the draft and gives its order.
    fn draft(&mut self) -> u64 {
        let args = self.preview_of(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", args)
    }

    /// Takes the steps that were just committed into the draft again.
    fn again(&mut self) {
        self.done("operation.phase.edit", json::object([("phase", text("Core")), ("word", solving::draft_ref())]));
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    /// The undo or redo of the solver's last change of a record, a role or a lock.
    fn desk_step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    fn desk_undo(&mut self) {
        self.desk_step(Direction::Undo);
    }

    fn desk_redo(&mut self) {
        self.desk_step(Direction::Redo);
    }

    fn undo(&mut self) {
        self.step(Direction::Undo);
    }

    fn redo(&mut self) {
        self.step(Direction::Redo);
    }

    fn session(&mut self, row: &str) -> u64 {
        self.done(row, json::object([("confirm", Value::Bool(true)), ("session", text("solve"))]))
    }

    fn import(&mut self, letters: &[i64]) -> u64 {
        self.layer.set_documents(Box::new(OneLog(letters.to_vec(), self.files.clone())));
        self.done(LOG_IMPORT_ROW, json::object([("checked", checked().to_json()), ("confirm", Value::Bool(true))]))
    }

    /// Stages the scramble of three turns from `seed` and gives its letters.
    fn stage(&mut self, seed: i64) -> Vec<i64> {
        let args = [("seed", Value::Int(seed)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        self.layer.current_draft().unwrap().concat()
    }

    /// Stages such a scramble, commits it and gives its order.
    fn scramble(&mut self, seed: i64) -> u64 {
        self.stage(seed);
        self.draft()
    }

    fn empty(&mut self, phase: &str) {
        let nothing = json::object([("text", text("word[]"))]);
        self.done("operation.phase.edit", json::object([("phase", text(phase)), ("word", nothing)]));
    }

    /// Goes back into `entry`, after its first `keep` turns, and gives the order of that action.
    fn inside(&mut self, entry: u64, keep: usize) -> u64 {
        self.done(PARTIAL_UNDO_ROW, json::object([("entry", number(entry)), ("move", number(keep as u64))]))
    }

    fn say(&mut self, solve: u64, entry: Option<u64>, said: &str) {
        self.done(NOTE, words(solve, entry, said));
    }

    /// The record of the solve that began at `solve`, which stands.
    fn read(&self, solve: u64) -> Value {
        self.layer.solve_record(solve).unwrap()
    }

    /// The entries since which orbits of the solve are finished, each with those orbits.
    fn finished(&self, solve: u64) -> Vec<(u64, Vec<i64>)> {
        let read = self.read(solve);
        let steps = read.get("finished").and_then(Value::as_array).expect("known facts").iter();
        let orbit = |row: &Value| row.get("orbit").unwrap().as_i64().unwrap();
        steps
            .map(|step| {
                let orbits = step.get("orbits").and_then(Value::as_array).unwrap();
                (step.get("entry").unwrap().as_i64().unwrap() as u64, orbits.iter().map(orbit).collect())
            })
            .collect()
    }
}

/// The text of `words` in a record, or `None` where there are none.
fn said(words: Option<&Value>) -> Option<String> {
    words.expect("the field").get("text").and_then(Value::as_str).map(str::to_owned)
}

/// The words of the step `entry` in the record `read`, wherever it lists them.
fn said_at(read: &Value, entry: u64) -> Option<String> {
    let of = |list: &str| read.get(list).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default();
    let mut steps = of("finished").into_iter().chain(of("elsewhere"));
    steps.find(|step| step.get("entry") == Some(&number(entry))).and_then(|step| said(step.get("words")))
}

/// The orbits but these.
fn but(left: &[i64]) -> Vec<i64> {
    (0..35).filter(|orbit| !left.contains(orbit)).collect()
}

/// Never: an orbit counts as finished that was broken later and not repaired, or a step is named that undo has taken out
/// of the line.
#[test]
fn an_orbit_is_finished_by_the_step_since_which_it_stands() {
    let (mut f, begun) = Solve::mixed();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33]))]);
    let first = f.turn(&back(&star(20)));
    let last = f.turn(&back(&star(33)));
    let whole = [(begun, but(&[20, 33])), (first, vec![20]), (last, vec![33])];
    assert_eq!(f.finished(begun), whole);
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(true)), Some(&number(last))));

    // Broken again, and not repaired.
    f.turn(&star(20));
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (last, vec![33])]);
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(false)), Some(&Value::Null)));
    assert_eq!(read.get("unfinished"), Some(&Value::Int(1)));
    // Repaired by another step, which is the one that is named.
    let again = f.turn(&back(&star(20)));
    let repaired = [(begun, but(&[20, 33])), (last, vec![33]), (again, vec![20])];
    assert_eq!(f.finished(begun), repaired);
    // One undo after another names the steps that stood before, and a redo the later ones again.
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (last, vec![33])]);
    f.undo();
    assert_eq!(f.finished(begun), whole);
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    (0..3).for_each(|_| f.redo());
    assert_eq!(f.finished(begun), repaired);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    // A step that a new turn replaced is gone for good.
    f.undo();
    f.undo();
    let other = f.turn(&star(33));
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);

    // A step back into an entry leaves each orbit to the step since which it stood there, and its undo gives back the rest.
    let part = f.inside(other, 0);
    assert_eq!(f.finished(begun), whole);
    f.undo();
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20])]);
    let mends = back(&star(33));
    let mended = f.turn(&[&mends[..], &[1]].concat());
    assert!(!f.finished(begun).iter().any(|(entry, _)| *entry == mended || *entry == part));
    f.inside(mended, mends.len());
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20]), (mended, vec![33])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));

    // Before all of the turns that began another solve is the solve before, and the other is off the line.
    let later = f.import(&star(5));
    assert_eq!(f.finished(later), [(later, but(&[5]))]);
    f.inside(later, 0);
    assert_eq!(f.finished(begun), [(begun, but(&[20, 33])), (first, vec![20]), (mended, vec![33])]);
    assert_eq!(f.layer.solve_record(later).unwrap_err().code, code::REVISION_GONE);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    f.undo();
    assert_eq!(f.finished(later), [(later, but(&[5]))]);
}

/// Never: a way to another line makes an orbit younger or older than it is there.
#[test]
fn a_way_to_another_line_takes_the_orbits_as_they_were_there() {
    let (mut f, begun) = Solve::mixed();
    let first = f.turn(&back(&star(20)));
    let last = f.turn(&back(&star(33)));
    f.undo();
    f.undo();
    let other = f.turn(&back(&star(33)));
    let (given, here) = ((begun, but(&[20, 33])), (other, vec![33]));
    assert_eq!(f.finished(begun), [given.clone(), here.clone()]);
    f.done("session.branch.select", json::object([("confirm", Value::Bool(true)), ("head", number(last))]));
    assert_eq!(f.finished(begun), [given.clone(), (first, vec![20]), (last, vec![33])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));
    f.undo();
    assert_eq!(f.finished(begun), [given.clone(), here]);
    let trial = f.done("session.branch.open", json::object([("at", number(first))]));
    assert_eq!(f.finished(begun), [given.clone(), (other, vec![33])], "the record is of the line that stands");
    f.done("session.branch.take", json::object([("line", number(trial))]));
    assert_eq!(f.finished(begun), [given, (first, vec![20])]);
    assert_eq!(f.reopened().read(begun), f.read(begun));
}

/// Never: words stand on another solve or another step than the one they were written for, also after undo of the
/// scramble and a new one.
#[test]
fn words_stand_on_their_own_solve_and_step() {
    let mut f = Solve::new();
    let session = f.session("session.new");
    let first = f.scramble(7);
    f.say(first, None, "the first");
    f.undo();
    // The undone solve is no solve of the line. Its words are still there and say what they are of.
    let gone = f.read(first);
    assert_eq!((said(gone.get("words")).as_deref(), gone.get("finished")), (Some("the first"), Some(&Value::Null)));
    assert_eq!(said(f.read(session).get("words")), None);
    f.redo();
    assert_eq!(said(f.read(first).get("words")).as_deref(), Some("the first"));
    f.undo();
    f.empty("Core");
    let second = f.scramble(8);
    assert_ne!(first, second);
    assert_eq!((said(f.read(second).get("words")), said(f.read(session).get("words"))), (None, None));
    assert_eq!(said(f.read(first).get("words")).as_deref(), Some("the first"), "confirmed words are not lost");
    // They can still be changed and taken away, and no others are written to a solve that is gone.
    f.say(first, None, "again");
    assert_eq!(said(f.read(first).get("words")).as_deref(), Some("again"));
    let gone = f.import(&[1]);
    f.undo();
    assert_eq!(refusal(&f.press(NOTE, words(gone, None, "none"))), code::REVISION_GONE);
    assert_eq!(
        refusal(&f.press(COMPLETION, json::object([("completion", reference(9_999, None))]))),
        code::REVISION_GONE
    );
    assert_eq!(f.layer.solve_record(9_999).unwrap_err().code, code::REVISION_GONE);

    // Steps: only one that finishes an orbit takes words, and they stay on it alone.
    let (mut f, begun) = Solve::mixed();
    let broken = f.turn(&star(5));
    assert_eq!(refusal(&f.press(NOTE, words(begun, Some(broken), "no orbit"))), code::REVISION_GONE);
    assert_eq!(refusal(&f.press(NOTE, words(broken, None, "no solve"))), code::REVISION_GONE);
    f.undo();
    let step = f.turn(&back(&star(20)));
    let last = f.turn(&back(&star(33)));
    f.say(begun, Some(step), "orbit 20");
    assert_eq!(refusal(&f.press(NOTE, words(0, Some(step), "another solve"))), code::REVISION_GONE);
    assert_eq!(refusal(&f.press(NOTE, words(begun, Some(begun), "its beginning"))), code::REVISION_GONE);
    let read = f.read(begun);
    assert_eq!((said_at(&read, step).as_deref(), said_at(&read, last)), (Some("orbit 20"), None));
    assert_eq!((said_at(&read, begun), said(read.get("words"))), (None, None));
    // The orbit is broken: the words are of the step still, and no longer of a finished orbit.
    f.turn(&star(20));
    let again = f.turn(&back(&star(20)));
    let read = f.read(begun);
    assert_eq!((said_at(&read, step).as_deref(), said_at(&read, again)), (Some("orbit 20"), None));
    assert_eq!(read.get("elsewhere").and_then(Value::as_array).unwrap().len(), 1);
    // Words on a step alone are not lost with their solve either.
    while f.layer.undo_hint(Direction::Undo).is_some() {
        f.undo();
    }
    assert_eq!(said_at(&f.read(begun), step).as_deref(), Some("orbit 20"));
    (0..5).for_each(|_| f.redo());
    assert_eq!(f.read(begun), read);
    // A later solve has a record of its own, and the earlier one keeps its own.
    let later = f.import(&star(5));
    assert_eq!((f.read(begun), f.finished(later).len()), (read.clone(), 1));
    assert_eq!(f.read(later).get("elsewhere"), Some(&Value::Array(vec![])));
    assert_eq!(f.reopened().read(begun), read);
    f.undo();
    assert_eq!(f.read(begun), read);
}

/// Never: a failed write of words takes back a turn, or a turn's undo takes the words.
#[test]
fn a_failed_write_takes_no_turn_and_an_undo_takes_no_words() {
    let (mut f, begun) = Solve::mixed();
    let step = f.turn(&back(&star(20)));
    f.say(begun, None, "stays");
    f.say(begun, Some(step), "orbit 20");
    let stands =
        |f: &Solve| (f.layer.revision().head.clone(), f.layer.revision().digest.clone(), f.layer.position().order);
    let before = (stands(&f), f.read(begun));
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new(code::COMMIT_FATE, "the disk is full")));
    let failed = f.press(NOTE, words(begun, None, "lost"));
    assert!(!landed(&failed), "{:?}", failed.status);
    assert_eq!((stands(&f), f.read(begun)), before);
    // An unknown fate says so, and a restart finds the words written or not, and every turn.
    for lands in [false, true] {
        f.layer.store_mut().unknown_writes = lands;
        f.layer.store_mut().inject.push_back(Fate::Unknown);
        assert_eq!(f.press(NOTE, words(begun, None, "unsure")).status, Status::UnknownOutcome);
        f.layer.restart(secret());
        f.shell.restart(secret());
        assert_eq!(f.layer.recovery(), None);
        assert_eq!(said(f.read(begun).get("words")).as_deref(), Some(if lands { "unsure" } else { "stays" }));
        assert_eq!((stands(&f).0, stands(&f).1), (before.0 .0.clone(), before.0 .1.clone()));
    }
    // The undo of the turn takes the turn. The words of its step wait for the redo, and the solve keeps its own.
    f.undo();
    let read = f.read(begun);
    assert_eq!(
        (said(read.get("words")).as_deref(), said_at(&read, step).as_deref()),
        (Some("unsure"), Some("orbit 20"))
    );
    assert!(f.finished(begun).iter().all(|(entry, _)| *entry == begun));
    f.redo();
    assert_eq!(said_at(&f.read(begun), step).as_deref(), Some("orbit 20"));

    // The text before stands beside the words, so that it can be put back, and an empty text takes them away.
    let earlier = |f: &Solve| {
        let read = f.read(begun);
        let held = read.get("words").unwrap();
        (held.get("version").and_then(Value::as_i64), said(Some(held)), said(held.get("earlier")))
    };
    let some = |s: &str| Some(s.to_owned());
    let version = earlier(&f).0.unwrap();
    assert_eq!(earlier(&f), (Some(version), some("unsure"), some("stays")));
    f.say(begun, None, "");
    let taken = (Some(version + 1), some(""), some("unsure"));
    assert_eq!((earlier(&f), earlier(&f.reopened())), (taken.clone(), taken));
    f.say(begun, None, "unsure");
    assert_eq!(earlier(&f), (Some(version + 2), some("unsure"), some("")));
    // What changes nothing is no write, so that the text before stays the one before.
    assert_eq!(refusal(&f.press(NOTE, words(begun, None, "unsure"))), code::NAMED_OBJECT_INVALID);
    // The bound is in characters, with line ends among them.
    let longest = "é\n".repeat(1_000);
    f.say(begun, None, &longest);
    assert_eq!(said(f.reopened().read(begun).get("words")), Some(longest.clone()));
    assert_eq!(refusal(&f.press(NOTE, words(begun, None, &(longest + "x")))), code::ARGUMENT_FORM);
}

/// Never: a write of words changes what undo or redo do next, or makes a standing preview or the Target useless.
#[test]
fn a_write_of_words_changes_no_step_no_preview_and_no_target() {
    let (mut f, begun) = Solve::mixed();
    let first = f.turn(&back(&star(20)));
    f.turn(&[1]);
    f.turn(&[2]);
    f.undo();
    f.undo();
    let rows = kernel().positions(&kernel().solved(), &(0..1200).collect::<Vec<_>>()).unwrap();
    let one = rows.iter().find(|row| row.orbit >= 0).unwrap();
    let other = rows.iter().find(|row| row.orbit == one.orbit && row.piece != one.piece).unwrap();
    let target = [("destination", Value::Int(other.piece as i64)), ("piece", Value::Int(one.piece as i64))];
    f.done(solving::TARGET_ROW, json::object(target));
    f.desk_undo();
    f.desk_redo();
    let hints = |f: &Solve| {
        [Direction::Undo, Direction::Redo].map(|way| {
            [f.layer.undo_hint(way), f.layer.desk_hint(way)]
                .map(|hint| hint.map(|hint| hint.to_json().get("target").cloned()))
        })
    };
    let before = hints(&f);
    assert!(f.layer.current_target().unwrap().current);
    let ready = f.preview_of(draft_args(&word(&back(&star(33)))));
    f.say(begun, None, "between");
    f.say(begun, Some(first), "a step");
    f.say(begun, None, "");
    assert_eq!(hints(&f), before);
    assert!(f.layer.current_target().unwrap().current, "the Target stands");
    let last = f.done("operation.execute", ready);
    assert_eq!(f.finished(begun).last(), Some(&(last, vec![33])), "the preview was as good as before");
    // The undo of the moves and that of the layout never reach the words.
    while f.layer.undo_hint(Direction::Undo).is_some() {
        f.undo();
    }
    while f.layer.desk_hint(Direction::Undo).is_some() {
        f.desk_undo();
    }
    assert_eq!(said_at(&f.read(begun), first).as_deref(), Some("a step"));
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
}

/// Never: a script reads or writes the words, or a recording, a receipt or a page of the history has them.
#[test]
fn no_run_and_no_answer_has_the_words() {
    const SECRET_WORDS: &str = "my own words 1f6b";
    let (mut f, begun) = Solve::mixed();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.press(RECORDING_START_ROW, json::object([("name", text("tape"))]));
    let receipt = f.press(NOTE, words(begun, None, SECRET_WORDS));
    assert!(landed(&receipt));
    let turn = f.done(TWIST_ROW, twist(3));
    f.press(RECORDING_STOP_ROW, json::object([("recording", text("tape"))]));
    let tape = format!("{:?}", f.layer.recording("tape").unwrap());
    assert!(tape.contains("operation.execute") && !tape.contains(NOTE) && !tape.contains(SECRET_WORDS), "{tape}");
    assert!(!format!("{receipt:?}").contains(SECRET_WORDS));

    let run = Caller::Runtime { run: "tool".into() };
    for (n, row, args) in [
        (1, NOTE, words(begun, None, "a script's")),
        (2, COMPLETION, json::object([("completion", reference(begun, None))])),
    ] {
        let epoch = f.layer.revision().epoch;
        let invocation =
            Invocation { command: format!("r{n}"), epoch, row: row.into(), args, token: None, budget: None };
        assert_eq!(refusal(&f.layer.invoke(&run, invocation)), code::NOT_GRANTED, "{row}");
    }
    // No program can take the place of either row, and get the words so.
    for row in [NOTE, COMPLETION] {
        let overlay = Overlay { module: "tools/mine".into(), entry: "run".into() };
        assert_eq!(f.layer.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    // Nor does a program's output write words, in their own form or another.
    f.layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
    let note = format!("solve-note/{begun}");
    let forged = f.layer.record(&note).unwrap().clone();
    let other = RecordValue { payload: text("x"), ..forged.clone() };
    for (name, value, lands) in [(&*note, forged, false), (&*note, other.clone(), false), ("design/theme", other, true)]
    {
        let Status::Running(job) = f.press("theme.select", json::object([("family", text("dawn"))])).status else {
            panic!("no job")
        };
        f.layer.take_program_job().unwrap();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records: [(name.to_owned(), value)].into() };
        let receipt = f.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert_eq!(landed(&receipt), lands, "{:?}", receipt.status);
    }
    // Nor does the solver's own general row write there.
    let args = kept(&format!("solve-note/{begun}"), "x");
    assert_eq!(refusal(&f.press(RECORD_ROW, args)), code::ARGUMENT_FORM);
    assert_eq!(said(f.read(begun).get("words")).as_deref(), Some(SECRET_WORDS));
    for history in ["moves", "layout"] {
        let page =
            [("history", text(history)), ("limit", Value::Int(200)), ("before", Value::Null), ("at", Value::Null)];
        let page = f.layer.history_page(&json::object(page)).unwrap().canonical();
        assert!(!page.contains(SECRET_WORDS));
    }
    assert!(f.layer.head_entry().unwrap().0 == turn);
}

/// The arguments of `twist.apply` for item `item` of the menu, pressed at the cap 3.
fn twist(item: u64) -> Value {
    let menu = menu();
    let binding = Binding {
        request: menu_request(&menu.identity, &menu.order, item),
        cap: 3,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("rotation", Value::Object(fields))])
}

/// Never: a journal of today reads differently.
#[test]
fn a_journal_of_before_opens_as_it_did() {
    // A record of the same name, from before the row had it, stays what it was and is no words.
    let mut f = Solve::new();
    let begun = f.session("session.new");
    f.done(RECORD_ROW, kept("elsewhere", "mine"));
    let mut store = f.layer.store().clone();
    let name = format!("solve-note/{begun}");
    store.log.last_mut().unwrap().record.as_mut().unwrap().name = name.clone();
    let mut old = Solve::over(open(store));
    assert_eq!(old.layer.recovery(), None);
    assert_eq!(old.layer.record(&name).unwrap().payload, text("mine"));
    assert_eq!(said(old.read(begun).get("words")), None);
    old.say(begun, None, "mine now");
    let words_of = old.read(begun).get("words").cloned();
    assert_eq!(
        (said(words_of.as_ref()).as_deref(), words_of.unwrap().get("earlier")),
        (Some("mine now"), Some(&Value::Null))
    );

    // The writes that only the row makes are refused from anywhere else.
    let (mut f, begun) = Solve::mixed();
    f.say(begun, None, "mine");
    let store = f.layer.store().clone();
    let forge = |change: &dyn Fn(&mut Transaction)| {
        let mut bad = store.clone();
        change(bad.log.last_mut().unwrap());
        open(bad).recovery().map(|error| error.code)
    };
    assert_eq!(forge(&|_| ()), None);
    let refused = Some(code::UNADMITTED_JOURNAL_ACTION);
    assert_eq!(forge(&|tx| tx.row = "setup.row.use".into()), refused, "words by another row");
    assert_eq!(forge(&|tx| tx.caller = Caller::Runtime { run: "r".into() }), refused, "a run's words");
    assert_eq!(forge(&|tx| tx.records[0].name = "solve-note/99".into()), refused, "words of a later solve");
    assert_eq!(forge(&|tx| tx.records[0].name = "macro/m".into()), refused, "words as a macro");
    assert_eq!(forge(&|tx| tx.records[0].value.as_mut().unwrap().payload = text("x")), refused, "another form");
}

/// Never: a solve gets a date that nobody measured, as the opening of an import would be.
#[test]
fn no_date_is_made_up() {
    // Those of the notes, on two days, and none where a note is lost.
    let mut f = Solve::new();
    let begun = f.session("session.new");
    f.turn(&[1, 2, 3]);
    f.done(TWIST_ROW, twist(3));
    CLOCK.fetch_add(DAY, Ordering::SeqCst);
    let last = f.turn(&[4, 5]);
    // The pressed rotation is two of the 1,200 turns, as the history counts it.
    let known = f.read(begun);
    let day = |read: &Value, field: &str| read.get(field).unwrap().as_str().map(|utc| utc[..10].to_owned());
    assert_eq!(
        (known.get("days"), known.get("turns"), known.get("commits")),
        (Some(&number(2)), Some(&number(7)), Some(&number(3)))
    );
    assert!(day(&known, "first").unwrap() < day(&known, "last").unwrap());
    assert_eq!(f.reopened().read(begun), known);
    let without = |orders: &[u64]| {
        let mut store = f.layer.store().clone();
        orders.iter().for_each(|order| drop(store.notes.remove(order)));
        open(store).solve_record(begun).unwrap()
    };
    let read = without(&[last]);
    assert_eq!(
        (read.get("days"), read.get("last"), read.get("turns")),
        (Some(&Value::Null), Some(&Value::Null), known.get("turns"))
    );
    assert_eq!((read.get("first"), read.get("macros")), (known.get("first"), Some(&Value::Null)));
    let read = without(&[begun]);
    assert_eq!(
        (read.get("first"), read.get("days"), read.get("last")),
        (Some(&Value::Null), known.get("days"), known.get("last"))
    );

    // An import has the time of the import, and what was done before it is not known.
    let (mut f, begun) = Solve::mixed();
    f.turn(&star(20));
    let read = f.read(begun);
    for field in ["first", "days", "turns", "commits", "macros", "macros_omitted"] {
        assert_eq!(read.get(field), Some(&Value::Null), "{field}");
    }
    assert!(day(&read, "last").is_some());
    let begins = &read.get("finished").and_then(Value::as_array).unwrap()[0];
    assert_eq!((begins.get("entry"), begins.get("utc")), (Some(&number(begun)), Some(&Value::Null)));
    // The start of a journal that opens at a state has no date either.
    let solved = Solve::new().read(0);
    assert_eq!(
        (solved.get("first"), solved.get("last"), solved.get("days")),
        (Some(&Value::Null), Some(&Value::Null), Some(&number(0)))
    );
}

/// What the record says of a whole solve: its puzzle and start, its counts, and the macros of the committed words, those of
/// the draft's phases among them.
#[test]
fn a_record_says_what_the_solver_did() {
    let mut f = Solve::new();
    let mixed = f.stage(7);
    let begun = f.draft();
    let save = |name: &str, letters: &[i64]| {
        json::object([
            ("confirm", Value::Bool(true)),
            ("name", text(name)),
            ("word", json::object([("recipe", word(letters))])),
        ])
    };
    let pin = |name: &str| json::object([("record", text(&macro_record(name))), ("version", Value::Int(1))]);
    f.done(MACRO_SAVE_ROW, save("a", &[1, 2]));
    f.done(MACRO_SAVE_ROW, save("b", &[9]));
    let add = |f: &mut Solve, phase: &str, name: &str| {
        f.done("macro.add", json::object([("macro", pin(name)), ("phase", text(phase))]));
    };
    f.empty("Core");
    // Prepare with b, a in the Core, and b again.
    add(&mut f, "Prepare", "b");
    add(&mut f, "Core", "a");
    add(&mut f, "Cleanup", "b");
    f.draft();
    f.again();
    f.draft();
    f.again();
    // The first turn of the draft alone: only the macro that it is of counts.
    let shown = f.preview_of(json::object([("draft", solving::draft_ref())]));
    let part = json::object([("first", Value::Int(1)), ("preview", shown.get("preview").unwrap().clone())]);
    let part = f.preview_of(json::object([("draft", json::object([("part", part)]))]));
    f.done("operation.execute", part);
    f.empty("Prepare");
    f.empty("Cleanup");
    f.draft();
    let seven = f.turn(&[7]);
    let read = f.read(begun);
    assert_eq!(read.get("macros").unwrap().canonical(), r#"[{"name":"a","times":3},{"name":"b","times":3}]"#);
    assert_eq!((read.get("turns"), read.get("commits")), (Some(&number(4 + 4 + 1 + 2 + 1)), Some(&number(5))));
    assert_eq!((read.get("start"), read.get("practice")), (Some(&text("mixed")), Some(&Value::Bool(false))));
    assert_eq!(read.get("puzzle"), Some(&text("jumble-off")));
    assert_eq!(f.reopened().read(begun), read);
    // Back before the last commit's only turn: it is no commit that stands.
    f.inside(seven, 0);
    let read = f.read(begun);
    assert_eq!((read.get("turns"), read.get("commits")), (Some(&number(4 + 4 + 1 + 2)), Some(&number(4))));

    // The whole puzzle, and the step that did it.
    while f.layer.head_entry().unwrap().0 != begun {
        f.undo();
    }
    let last = f.turn(&back(&mixed));
    let read = f.read(begun);
    assert_eq!((read.get("complete"), read.get("entry")), (Some(&Value::Bool(true)), Some(&number(last))));
    assert_eq!(read.get("unfinished"), Some(&number(0)));
    let receipt = f.press(COMPLETION, json::object([("completion", reference(begun, Some(last)))]));
    assert_eq!(receipt.status, Status::Accepted);

    // The solve that a session begins with is of the full puzzle until Jumble is turned on.
    let mut f = Solve::new();
    assert_eq!(f.read(0).get("puzzle"), Some(&text("jumble-off")));
    f.turn(&[7]);
    let read = f.read(0);
    assert_eq!((read.get("puzzle"), read.get("commits")), (Some(&text("jumble-off")), Some(&number(1))));
    f.undo();
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    let read = f.read(0);
    assert_eq!((read.get("puzzle"), read.get("complete")), (Some(&text("jumble-on")), Some(&Value::Bool(true))));
    assert_eq!((read.get("entry"), read.get("start")), (Some(&number(0)), Some(&text("home"))));
}

/// Never: turns that another line has count for the line that stands, or are told nowhere; or a solve that is finished on a
/// trial has the numbers of another line (ADR-D01.16).
#[test]
fn the_turns_of_the_line_that_stands_count_and_the_others_were_tried() {
    let mut f = Solve::new();
    let counts = |f: &Solve| {
        let read = f.read(0);
        assert_eq!(f.reopened().read(0), read);
        ["line", "turns", "tried", "commits"].map(|name| read.get(name).unwrap().as_i64().unwrap() as usize)
    };
    let complete = |f: &Solve| f.read(0).get("complete") == Some(&Value::Bool(true));
    let (mix, home33, home20) = ([star(33), star(20)].concat(), back(&star(33)), back(&star(20)));
    let (n, n33, n20) = (mix.len(), home33.len(), home20.len());
    let mixed = f.turn(&mix);
    // Nothing was finished at the start, where everything is at home from the beginning.
    f.done("session.branch.open", json::object([("at", number(0))]));
    assert_eq!((counts(&f), complete(&f)), ([0, n, 0, 1], false));
    f.undo();
    f.turn(&home20);
    assert_eq!(counts(&f), [0, n + n20, 0, 2]);
    // What is undone is on no other line until the solver turns anew.
    f.undo();
    assert_eq!(counts(&f), [0, n, 0, 1]);
    let other = f.turn(&[9]);
    let at = other as usize;
    assert_eq!(counts(&f), [at, n + 1, n20, 2]);

    // A trial counts nothing for the solve until it is finished there, and then it counts its own way.
    let trial = f.done("session.branch.open", json::object([("at", number(mixed))]));
    assert_eq!(counts(&f), [at, n + 1, n20, 2]);
    let first = f.turn(&home33);
    let stands = f.read(0);
    assert_eq!(counts(&f), [at, n + 1, n20 + n33, 2]);
    assert_eq!((f.finished(0), stands.get("entry")), (vec![], Some(&Value::Null)));
    let (file, _) = f.file(0, Some(first), false);
    assert_eq!(
        parsed(&file).get("turns"),
        Some(&number((n + n33) as u64)),
        "the file of a step is of the step's own line"
    );
    let last = f.turn(&home20);
    let whole = [trial as usize, n + n33 + n20, n20 + 1, 3];
    assert_eq!((counts(&f), complete(&f)), (whole, true));
    assert_eq!(f.finished(0).into_iter().map(|(entry, _)| entry).collect::<Vec<_>>(), [0, first, last]);

    // The files of its steps share the turns among them, those on the other lines too, and end where the steps did.
    let of = |f: &mut Solve, entry: Option<u64>| {
        let file = parsed(&f.file(0, entry, false).0);
        let number = |name: &str| file.get(name).unwrap().as_i64().unwrap() as usize;
        (["turns", "tried", "commits"].map(number), file.get("state").unwrap().clone())
    };
    let solved = text(&f.layer.revision().digest);
    assert_eq!(of(&mut f, None), ([whole[1], whole[2], whole[3]], solved.clone()));
    assert_eq!(of(&mut f, Some(last)), ([n20, 0, 1], solved.clone()));
    let (step, state) = of(&mut f, Some(first));
    assert_eq!((step, state != solved), ([n + n33, n20 + 1, 2], true));

    // A solve that begins there leaves the record as it was. So does a way to another line, once the trial is taken over.
    let record = f.read(0);
    f.session("session.reset");
    assert_eq!(f.read(0), record);
    f.undo();
    let select = |head: u64| json::object([("confirm", Value::Bool(true)), ("head", number(head))]);
    f.done("session.branch.select", select(other));
    assert_eq!((counts(&f), complete(&f)), ([at, n + 1, n20 + n33 + n20, 2], false));
    let gone = json::object([("record", reference(0, Some(first))), ("text", text("mine"))]);
    assert_eq!(refusal(&f.press(NOTE, gone)), code::REVISION_GONE, "no line that the record is of has the step");
    f.done("session.branch.take", json::object([("line", number(trial))]));
    assert_eq!(f.read(0), record);
    assert_eq!(f.reopened().read(0), record);
    f.say(0, Some(first), "mine");

    // A hidden line was tried too. The puzzle is the one of the line that stands.
    let hide = |line: u64| json::object([("line", number(line)), ("on", Value::Bool(true))]);
    f.done("session.branch.drop", hide(0));
    assert_eq!(counts(&f), whole);
    f.done("session.branch.open", json::object([("at", number(mixed))]));
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    assert_eq!((counts(&f), f.read(0).get("puzzle")), (whole, Some(&text("jumble-off"))));

    // What was tried after a step was tried in the place of the next one.
    f.done("session.branch.open", json::object([("at", number(first))]));
    f.turn(&[5]);
    f.done("session.branch.select", select(last));
    assert_eq!(of(&mut f, None).0, [whole[1], whole[2] + 1, whole[3]]);
    assert_eq!((of(&mut f, Some(first)), of(&mut f, Some(last)).0), ((step, state), [n20, 1, 1]));
}

/// Never (P3.27; owner, 1 January 2027): a solve that stands finished on another line is told as unfinished without a word of
/// that line, or one is named that is not finished, that counts, or on which the solver is.
#[test]
fn a_record_names_the_other_line_on_which_the_solve_stands_finished() {
    let (mut f, begun) = Solve::mixed();
    let (home33, home20) = (back(&star(33)), back(&star(20)));
    let select = |head: u64| json::object([("confirm", Value::Bool(true)), ("head", number(head))]);
    let take = |line: u64| json::object([("line", number(line))]);
    let named = |f: &Solve| {
        let read = f.read(begun);
        assert_eq!(f.reopened().read(begun), read);
        let on = read.get("finished_on").expect("the field").clone();
        let order = |name: &str| on.get(name).and_then(Value::as_i64).map(|n| n as u64);
        assert!(on == Value::Null || on.as_object().unwrap().keys().eq(["entry", "line", "name", "utc"]), "{on:?}");
        assert!(on == Value::Null || read.get("complete") == Some(&Value::Bool(false)), "{read:?}");
        order("line").zip(order("entry"))
    };
    assert_eq!(named(&f), None);
    let first = f.turn(&home20);
    let other = f.turn(&[9]);
    // Finished on a trial, and on that line itself the record is of it.
    let trial = f.done("session.branch.open", json::object([("at", number(first))]));
    assert_eq!(named(&f), None, "a line that is not finished");
    let last = f.turn(&home33);
    assert_eq!((named(&f), f.read(begun).get("complete")), (None, Some(&Value::Bool(true))));
    // At a step that the two lines share the solver is on the trial still, where the rest is undone now.
    f.done("session.branch.select", select(first));
    assert_eq!((named(&f), f.read(begun).get("complete")), (None, Some(&Value::Bool(false))));
    // Back on the line that counts, which is not finished: the other one is named, with its step and that step's date.
    f.done("session.branch.select", select(other));
    let read = f.read(begun);
    assert_eq!((named(&f), read.get("line")), (Some((trial, last)), Some(&number(begun))));
    let on = read.get("finished_on").unwrap();
    assert_eq!((on.get("name"), on.get("utc").and_then(Value::as_str).map(str::len)), (Some(&Value::Null), Some(20)));
    f.done("session.branch.name", json::object([("line", number(trial)), ("name", text("other corner"))]));
    let read = f.read(begun);
    assert_eq!(read.get("finished_on").unwrap().get("name"), Some(&text("other corner")));
    // What the list of the solves is told of it: finished, and where.
    let stands = json::object([
        ("finished", Value::Bool(true)),
        ("line", number(trial)),
        ("name", text("other corner")),
        ("after", number(first)),
    ]);
    assert_eq!(f.layer.stands_finished(), Some(stands));
    // More turns on the line that counts change nothing of it, and a further finished line is not the one that is named.
    let other = f.turn(&[9]);
    assert_eq!(named(&f), Some((trial, last)));
    let second = f.done("session.branch.open", json::object([("at", number(last))]));
    assert_eq!(f.read(begun).get("complete"), Some(&Value::Bool(true)));
    f.done("session.branch.select", select(other));
    assert_eq!(named(&f), Some((trial, last)));
    // A hidden line was finished too. One that is shown goes before it, since the solver can go there.
    let hide = |line: u64| json::object([("line", number(line)), ("on", Value::Bool(true))]);
    f.done("session.branch.drop", hide(trial));
    assert_eq!(named(&f), Some((second, last)));
    f.done("session.branch.drop", hide(second));
    assert_eq!(named(&f), Some((trial, last)));
    // The line that counts is finished itself: there is nothing to add.
    f.done("session.branch.drop", json::object([("line", number(trial)), ("on", Value::Bool(false))]));
    f.done("session.branch.take", take(trial));
    assert_eq!((named(&f), f.read(begun).get("complete")), (None, Some(&Value::Bool(true))));
}

/// Never: a solve is called finished on a line that went on and was broken there, on the solver's own line after steps back, or
/// where everything was at home from the beginning; or the line of another solve is named.
#[test]
fn a_line_that_does_not_stand_finished_is_not_named() {
    let on = |f: &Solve, solve: u64| {
        let read = f.read(solve);
        assert_eq!(f.reopened().read(solve), read);
        read.get("finished_on").expect("the field").get("line").and_then(Value::as_i64).map(|line| line as u64)
    };
    let select = |head: u64| json::object([("confirm", Value::Bool(true)), ("head", number(head))]);
    let open = |at: u64| json::object([("at", number(at))]);
    // A solve that begins at home has no finished line for that.
    let mut f = Solve::new();
    f.turn(&[9]);
    let trial = f.done("session.branch.open", open(0));
    f.done("session.branch.select", select(1));
    assert_eq!(on(&f, 0), None, "line {trial} was at home from the beginning");

    let (mut f, begun) = Solve::mixed();
    let whole = back(&[star(33), star(20)].concat());
    let counts = f.turn(&[9]);
    let trial = f.done("session.branch.open", open(begun));
    let finished = f.turn(&whole);
    // Back on that line: what is undone stands nowhere, and the record is of the line that counts.
    f.undo();
    assert_eq!((on(&f, begun), f.read(begun).get("complete")), (None, Some(&Value::Bool(false))));
    f.redo();
    f.done("session.branch.select", select(counts));
    assert_eq!(on(&f, begun), Some(trial));
    f.done("session.branch.select", select(finished));
    f.turn(&[9]);
    f.done("session.branch.select", select(counts));
    assert_eq!(on(&f, begun), None, "it went on there and was broken");

    // Undone and turned anew: the older line stands finished where it ended (A, B, C, back, and a new line).
    let (mut f, begun) = Solve::mixed();
    let done = f.turn(&whole);
    f.undo();
    assert_eq!(on(&f, begun), None);
    let other = f.turn(&[9]);
    assert_eq!((on(&f, begun), f.read(begun).get("line")), (Some(begun), Some(&number(other))));
    assert_eq!(f.read(begun).get("finished_on").unwrap().get("entry"), Some(&number(done)));
    // Another solve has lines of its own, and the one before keeps its fact.
    let later = f.import(&star(5));
    assert_eq!((on(&f, later), on(&f, begun)), (None, Some(begun)));
}

/// The list of the macros is cut, and the record and its file say how many it leaves out, of the whole solve and of a
/// stretch. Where the macros are not known, that number is not known either.
#[test]
fn a_record_says_how_many_macros_it_leaves_out() {
    let (mut f, begun) = (Solve::new(), 0);
    f.turn(&[star(33), star(20)].concat());
    let count = |record: &Value| {
        let listed = record.get("macros").unwrap().as_array().map(<[Value]>::len);
        (listed, record.get("macros_omitted").expect("the number of the others").clone())
    };
    let mut seen = Vec::new();
    // The last turn takes them all back, so that one stretch has them all.
    let letters: Vec<i64> = (1..=12).collect();
    for letter in &letters {
        let name = format!("m{letter:02}");
        let save = [
            ("confirm", Value::Bool(true)),
            ("name", text(&name)),
            ("word", json::object([("recipe", word(&[*letter]))])),
        ];
        f.done(MACRO_SAVE_ROW, json::object(save));
        let pin = json::object([("record", text(&macro_record(&name))), ("version", Value::Int(1))]);
        let shown = f.preview_of(json::object([("draft", json::object([("macro", pin)]))]));
        f.done("operation.execute", shown);
        seen.push(count(&f.read(begun)));
    }
    let of = |n: usize| (Some(n.min(10)), number(n.saturating_sub(10) as u64));
    assert_eq!(seen, (1..=12).map(of).collect::<Vec<_>>());
    let step = f.turn(&[back(&letters), back(&star(20))].concat());
    for entry in [None, Some(step)] {
        for words in [false, true] {
            let (file, answer) = f.file(begun, entry, words);
            assert_eq!(count(&parsed(&file)), of(12), "{file}");
            // A name that is not in the file is no text of it.
            assert_eq!(answer.get("texts"), Some(&number(if words { 10 } else { 0 })));
        }
    }
    let (f, imported) = Solve::mixed();
    assert_eq!(count(&f.read(imported)), (None, Value::Null));
}

// ----- the record as a file (SM-11) -----

/// The letters of a word that moves three pieces of orbit 33 and leaves every colour at home.
fn colours_word() -> Vec<i64> {
    let star = |node: i64, sign: i64| {
        let fields =
            [("kind", text("star")), ("node", Value::Int(node)), ("orbit", Value::Int(33)), ("sign", Value::Int(sign))];
        json::object(fields)
    };
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![star(132, -1), star(0, 1), star(31, -1), star(132, 1)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

const PLACE: &str = "mine/record.json";

fn file_args(solve: u64, entry: Option<u64>, words: bool) -> Value {
    json::object([("destination", text(PLACE)), ("record", reference(solve, entry)), ("words", Value::Bool(words))])
}

impl Solve {
    /// Runs the jobs, the one that `started` admitted among them, and gives its file and its answer.
    fn written(&mut self, started: &Receipt) -> (String, Value) {
        assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
        self.layer.run_jobs();
        let receipt = self.layer.outcome(&started.command, &started.request).unwrap();
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        let answer = self.layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().clone();
        (String::from_utf8(self.files.lock().unwrap().remove(PLACE).unwrap()).unwrap(), answer)
    }

    fn file(&mut self, solve: u64, entry: Option<u64>, words: bool) -> (String, Value) {
        self.serve();
        let started = self.press(RECORD_FILE_ROW, file_args(solve, entry, words));
        self.written(&started)
    }

    fn serve(&mut self) {
        self.layer.set_documents(Box::new(OneLog(Vec::new(), self.files.clone())));
    }
}

fn parsed(file: &str) -> Value {
    json::parse(file.as_bytes()).unwrap()
}

/// 1. Never: a path, a name of the solver, of the computer or of the solve, a macro's text or a text that nobody chose is in
/// the file.
#[test]
fn a_file_has_no_text_that_the_solver_did_not_choose() {
    let (k, store) = (kernel(), MemoryStore::default());
    let start = k.solved();
    let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "sess-7f3a", start, ProtectedSet::none());
    layer.pin_menu(ctx(), menu()).unwrap();
    let mut f = Solve::over(layer);
    let begun = 0;
    f.turn(&[star(33), star(20)].concat());
    let home = back(&star(20));
    let save = json::object([
        ("confirm", Value::Bool(true)),
        ("name", text("name-7f3a")),
        ("word", json::object([("recipe", word(&home))])),
    ]);
    f.done(MACRO_SAVE_ROW, save);
    let pin = json::object([("record", text(&macro_record("name-7f3a"))), ("version", Value::Int(1))]);
    let note = json::object([("note", text("note-7f3a")), ("tile", Value::Null)]);
    f.done(MACRO_METADATA_ROW, json::object([("macro", pin.clone()), ("metadata", note)]));
    f.done(RECORD_ROW, kept("kept-7f3a", "payload-7f3a"));
    f.done("macro.add", json::object([("macro", pin), ("phase", text("Core"))]));
    let first = f.draft();
    let last = f.turn(&back(&star(33)));
    f.say(begun, None, "earlier-7f3a");
    f.say(begun, None, "of the \"whole\" \u{7b2c}\u{4e00}\nnext line");
    f.say(begun, Some(first), "of the first step");
    f.say(begun, Some(last), "taken-7f3a");
    f.say(begun, Some(last), "");

    let mut never: Vec<String> = ["USERNAME", "USER", "COMPUTERNAME", "HOSTNAME", "USERPROFILE", "HOME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok().filter(|value| value.len() > 3))
        .collect();
    never.push(std::env::current_dir().unwrap().display().to_string());
    never.push("mine/".to_owned());
    let silent = |file: &str, but: &str| {
        let file = file.replace(but, "").to_lowercase();
        assert!(!never.iter().any(|mark| file.contains(&mark.to_lowercase())), "{file}");
        assert!(!file.contains("7f3a") && !file.contains('\\') && !file.contains("record.json"), "{file}");
    };
    for of in [None, Some(first), Some(last)] {
        let (file, answer) = f.file(begun, of, false);
        silent(&file, "-");
        assert!(!file.contains("of the") && !file.contains("words") && !file.contains("name"), "{file}");
        assert_eq!(answer.get("texts"), Some(&number(0)));
    }
    // The macro of the first step is counted, and nothing says which one it is.
    assert_eq!(parsed(&f.file(begun, None, false).0).get("macros").unwrap().canonical(), r#"[{"times":1}]"#);

    // The chosen texts are in it as a person reads them, with their number: no earlier one and none that was taken away.
    let (file, answer) = f.file(begun, None, true);
    silent(&file.replace("\\\"", "").replace("\\n", ""), "name-7f3a");
    assert!(file.contains("of the \\\"whole\\\" \u{7b2c}\u{4e00}\\nnext line"), "{file}");
    let said = parsed(&file).get("words").and_then(Value::as_array).unwrap().to_vec();
    let of = |step: Option<u64>, said: &str| (step.map_or(Value::Null, number), text(said));
    assert_eq!(
        said.iter().map(|row| (row.get("step").unwrap().clone(), row.get("text").unwrap().clone())).collect::<Vec<_>>(),
        [of(None, "of the \"whole\" \u{7b2c}\u{4e00}\nnext line"), of(Some(first), "of the first step")]
    );
    assert_eq!(parsed(&file).get("macros").unwrap().canonical(), r#"[{"name":"name-7f3a","times":1}]"#);
    // Two words, and the name of a macro, which is a text of the solver's too.
    assert_eq!(answer.get("texts"), Some(&number(3)));
    // A stretch has the words on its own step alone.
    let (file, answer) = f.file(begun, Some(first), true);
    assert!(file.contains("of the first step") && !file.contains("whole"), "{file}");
    assert_eq!(answer.get("texts"), Some(&number(2)));
}

/// 2. Never: a file says that a puzzle is solved when not every label is home, or gives the smaller moment, when every
/// colour is home, or one orbit's stretch as the whole.
#[test]
fn a_file_says_solved_only_when_every_label_is_home() {
    let three = colours_word();
    let mut f = Solve::new();
    let begun = f.import(&[&three[..], &[5]].concat());
    let solved = |file: &str| parsed(file).get("solved").cloned();
    let small = f.turn(&[-5]);
    assert!(f.layer.completion().facts.unwrap().colours_restored);
    let (file, _) = f.file(begun, None, false);
    assert_eq!((solved(&file), parsed(&file).get("step")), (Some(Value::Bool(false)), Some(&Value::Null)), "{file}");
    assert_eq!(parsed(&file).get("unfinished"), Some(&number(1)));
    let full = f.turn(&back(&three));
    let (file, _) = f.file(begun, None, false);
    assert_eq!((solved(&file), parsed(&file).get("step")), (Some(Value::Bool(true)), Some(&number(full))), "{file}");
    assert_eq!(parsed(&file).get("unfinished"), Some(&number(0)));
    // The stretch of 34 orbits, and the one that ended with the whole: neither says anything of the whole.
    for step in [small, full] {
        let (file, _) = f.file(begun, Some(step), false);
        assert!(!file.contains("solved") && !file.contains("unfinished"), "{file}");
        assert_eq!(parsed(&file).get("of"), Some(&text("step")));
    }
    // What undo has taken off the line is not known, and is no 0 and no false.
    f.say(begun, None, "mine");
    f.undo();
    f.undo();
    f.undo();
    let (file, _) = f.file(begun, None, false);
    for field in ["solved", "unfinished", "turns", "commits", "days", "macros", "macros_omitted", "state", "last"] {
        assert_eq!(parsed(&file).get(field), Some(&Value::Null), "{field}: {file}");
    }
    assert_eq!(f.read(begun).get("file"), Some(&text("600-cell-solve.json")));
    let rows = parsed(&file).get("orbits").and_then(Value::as_array).unwrap().to_vec();
    assert!(rows.len() == 35 && rows.iter().all(|row| row.get("step") == Some(&Value::Null)), "{file}");

    // A practice copy says so before anything else of it.
    let mut copy = Solve::new();
    copy.serve();
    let args = [("confirm", Value::Bool(true)), ("fixture", text("start")), ("session", text("solve"))];
    let at = copy.done("session.practice", json::object(args));
    let (file, _) = copy.file(at, None, false);
    assert_eq!(file.lines().nth(3), Some("  \"practice\": true,"), "{file}");
}

/// 3. Never: a file that was begun in one solve has the facts of the next one, or of a later turn.
#[test]
fn a_file_is_of_the_solve_that_it_was_begun_in() {
    let (mut f, begun) = Solve::mixed();
    f.turn(&back(&star(20)));
    f.say(begun, None, "then");
    let (before, _) = f.file(begun, None, true);
    let started = f.press(RECORD_FILE_ROW, file_args(begun, None, true));
    f.done(TWIST_ROW, twist(3));
    let state = f.layer.revision().digest.clone();
    f.say(begun, None, "later");
    f.session("session.reset");
    assert_eq!(f.written(&started).0, before);
    // The solve that ended keeps its own last state, and not the one of the solve after it.
    let (after, _) = f.file(begun, None, true);
    assert!(after != before && after.contains("later"), "{after}");
    assert_eq!(parsed(&after).get("state"), Some(&text(&state)));
    f.turn(&[7]);
    assert_eq!(f.file(begun, None, true).0, after);
}

/// 5. Never: the time of the timer is in it, or two times of day that give it: a file has days alone.
#[test]
fn a_file_has_days_and_no_time() {
    let (mut f, begun) = (Solve::new(), 0);
    f.turn(&[star(33), star(20)].concat());
    let first = f.turn(&back(&star(20)));
    CLOCK.fetch_add(2 * DAY, Ordering::SeqCst);
    let last = f.turn(&back(&star(33)));
    f.say(begun, None, "mine");
    for of in [None, Some(first), Some(last)] {
        let (file, _) = f.file(begun, of, true);
        let file = file.split("\"program\"").next().unwrap();
        let time = |part: &[u8]| part[0].is_ascii_digit() && part[1] == b':' && part[2].is_ascii_digit();
        assert!(!file.as_bytes().windows(3).any(time), "{file}");
        for word in ["timer", "seconds", "duration", "utc"] {
            assert!(!file.contains(word), "{word}: {file}");
        }
    }
    let day = |utc: &Value| text(&utc.as_str().unwrap()[..10]);
    let (read, file) = (f.read(begun), parsed(&f.file(begun, None, false).0));
    assert_eq!((file.get("last"), file.get("days")), (Some(&day(read.get("last").unwrap())), Some(&number(2))));
    // Nor has the name to propose for it, which is the same for every solve of that day.
    let name = format!("600-cell-solve-{}.json", &read.get("last").and_then(Value::as_str).unwrap()[..10]);
    assert_eq!(read.get("file"), Some(&text(&name)));
    assert_ne!(
        day(read.get("last").unwrap()),
        day(read.get("finished").unwrap().as_array().unwrap()[1].get("utc").unwrap())
    );
}

/// 6. Never: an export changes the journal, the revision, the layout, or what undo and redo do next; or a run begins one.
#[test]
fn a_file_changes_nothing() {
    let (mut f, begun) = Solve::mixed();
    f.turn(&back(&star(20)));
    f.turn(&[9]);
    f.undo();
    f.serve();
    let now = |f: &Solve| {
        let at = f.layer.position();
        let hints = [Direction::Undo, Direction::Redo]
            .map(|way| [f.layer.undo_hint(way), f.layer.desk_hint(way)].map(|hint| hint.map(|hint| hint.to_json())));
        let stands = (f.layer.revision().clone(), at.order, at.moves, at.layout, at.desk, hints);
        (stands, f.layer.store().log.len(), f.read(begun))
    };
    let before = now(&f);
    f.file(begun, None, true);
    let started = f.press(RECORD_FILE_ROW, file_args(begun, None, true));
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    f.press("job.stop", json::object([("job", number(job))]));
    f.layer.run_jobs();
    let stopped = f.layer.outcome(&started.command, &started.request).unwrap().status;
    assert!(matches!(stopped, Status::Cancelled(_)), "{stopped:?}");
    assert!(f.files.lock().unwrap().is_empty(), "a stopped export left a file");
    assert_eq!(now(&f), before);

    let run = Caller::Runtime { run: "tool".into() };
    let (epoch, args) = (f.layer.revision().epoch, file_args(begun, None, false));
    let row = RECORD_FILE_ROW.to_owned();
    let invocation = Invocation { command: "r1".into(), epoch, row, args, token: None, budget: None };
    assert_eq!(refusal(&f.layer.invoke(&run, invocation)), code::NOT_GRANTED);
    let overlay = Overlay { module: "tools/mine".into(), entry: "run".into() };
    assert_eq!(f.layer.serve_row(RECORD_FILE_ROW, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT);
}

/// What stands in a file: the orbits in the rail's order, each with its step, its day and its pieces, and of a stretch what
/// the solver did in it. What no record has is refused, before the job and in the row's availability.
#[test]
fn a_file_has_the_orbits_in_the_rails_order() {
    let (mut f, begun) = (Solve::new(), 0);
    f.turn(&[star(33), star(20)].concat());
    let first = f.turn(&back(&star(20)));
    f.turn(&star(33));
    let mends = back(&star(33));
    f.turn(&mends);
    let last = f.turn(&[&mends[..], &[11]].concat());
    f.inside(last, mends.len());
    let file = parsed(&f.file(begun, None, false).0);
    let atlas = json::parse(&std::fs::read(repository().join("assets/seed_atlas.json")).unwrap()).unwrap();
    let field = |row: &Value, name: &str| row.get(name).and_then(Value::as_i64).unwrap();
    let mut rail: Vec<Value> = atlas.as_array().unwrap().to_vec();
    rail.sort_by_key(|row| field(row, "stage"));
    let rows = file.get("orbits").and_then(Value::as_array).unwrap();
    let orbits =
        |rows: &[Value]| rows.iter().map(|row| (field(row, "orbit"), field(row, "pieces"))).collect::<Vec<_>>();
    assert_eq!(orbits(rows), orbits(&rail));
    let step = |orbit: i64| rows.iter().find(|row| field(row, "orbit") == orbit).unwrap().get("step").cloned();
    assert_eq!((step(20), step(33), step(5)), (Some(number(first)), Some(number(last)), Some(number(begun))));
    assert_eq!(file.get("solve"), Some(&number(begun)));
    let digest = f.layer.revision().digest.clone();
    assert_eq!((file.get("state"), file.get("puzzle")), (Some(&text(&digest)), Some(&text("600-cell-Full"))));
    assert_eq!(file.get("model"), Some(&text(&kernel().identity().model_id)));
    assert_eq!(file.get("program"), Some(&text(&c600_command::build())));

    // The stretch of orbit 33 begins after the step before it. A step back into its last commit left it as it stands.
    let file = parsed(&f.file(begun, Some(last), false).0);
    assert_eq!((file.get("after"), file.get("step")), (Some(&number(first)), Some(&number(last))));
    assert_eq!((file.get("commits"), file.get("turns")), (Some(&number(3)), Some(&number(3 * mends.len() as u64))));
    assert_eq!(orbits(file.get("orbits").and_then(Value::as_array).unwrap()), [(33, 2400)]);
    assert_eq!(file.get("state"), Some(&text(&digest)));
    let stretch = parsed(&f.file(begun, Some(first), false).0);
    assert_eq!((stretch.get("after"), stretch.get("commits")), (Some(&number(begun)), Some(&number(2))));
    assert_ne!(stretch.get("state"), file.get("state"));

    let none = [(begun, Some(begun)), (begun, Some(last - 1)), (last, None), (99, None)];
    for (solve, entry) in none {
        let args = file_args(solve, entry, false);
        let refused = f.press(RECORD_FILE_ROW, args.clone());
        assert_eq!(refusal(&refused), code::REVISION_GONE, "{solve}, {entry:?}");
        assert_eq!(f.layer.availability_for(RECORD_FILE_ROW, &args).unwrap_err().code, code::REVISION_GONE);
    }
    // Words stand on a step that finishes nothing any more: there is no stretch to write.
    f.say(begun, Some(last), "mine");
    f.undo();
    f.undo();
    assert_eq!(refusal(&f.press(RECORD_FILE_ROW, file_args(begun, Some(last), true))), code::REVISION_GONE);
    assert!(f.layer.live_jobs().is_empty());
}
