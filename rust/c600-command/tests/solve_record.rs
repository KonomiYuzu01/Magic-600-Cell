//! K2 SM-03 (draft; owner, 25 December 2026): the record of a solve, and the solver's own words on it. Each test is one
//! case that must never happen; `c600-session`'s `solve_record.rs` has the ones of the disk, a backup and a log.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use c600_command::macros::macro_record;
use c600_command::{
    code, draft_args, solving, Caller, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, Fate,
    HeadlessFrames, ImportPlan, Invocation, JobOutput, LogFormat, MemoryRecorder, MemoryStore, Overlay, Provenance,
    Receipt, RecordValue, Reserved, Secret, Shell, Status, Table, Transaction, JUMBLE_ON_ROW, LOG_IMPORT_ROW,
    MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW, SCRAMBLE_ROW, TWIST_ROW,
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

/// A document service that knows one log, whose line is these letters from solved.
struct OneLog(Vec<i64>);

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
    fn export_reserved(&mut self, _: &Reserved) -> Result<Value, Error> {
        none()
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
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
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

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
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
        self.layer.set_documents(Box::new(OneLog(letters.to_vec())));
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
    f.undo();
    f.redo();
    let hints = |f: &Solve| {
        [Direction::Undo, Direction::Redo]
            .map(|way| f.layer.undo_hint(way).map(|hint| hint.to_json().get("target").cloned()))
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
    assert!(tape.contains(TWIST_ROW) && !tape.contains(NOTE) && !tape.contains(SECRET_WORDS), "{tape}");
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
    for field in ["first", "days", "turns", "commits", "macros"] {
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
    f.draft();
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

    let mut f = Solve::new();
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    let read = f.read(0);
    assert_eq!((read.get("puzzle"), read.get("complete")), (Some(&text("jumble-on")), Some(&Value::Bool(true))));
    assert_eq!((read.get("entry"), read.get("start")), (Some(&number(0)), Some(&text("home"))));
}
