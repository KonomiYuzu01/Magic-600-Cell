//! The preview of a long word that a host computes on a worker (K2 P4, draft): what the worker gives is what
//! `CommandLayer::run_jobs` gives, a newer preview takes the running one's place, whatever changes what the computation
//! was made from ends it, and nothing commits while it runs.
//!
//! No test here waits or sleeps. The worker is the test itself: `PreviewJob::run_with` calls the test before every
//! letter, so an event falls before the first letter, between two letters or after the last one, as the test says.
//!
//! Headless evidence: the frames are [`HeadlessFrames`]; nothing here speaks of a real display.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use c600_command::layer::PreviewState;
use c600_command::{
    code, Caller, CancelReason, Clock, CommandLayer, Direction, Error, HeadlessFrames, Invocation, MemoryStore, Origin,
    Overlay, PreviewJob, ProgramJob, Provenance, Receipt, RunWord, Secret, Shell, Status, Table, JOB_STOP_ROW,
    JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW, POLICY_ROW, RECORD_ROW, REPAIR_LIST_ROW,
    TWIST_ROW,
};
use c600_jumble::codes::WORD_BLOCKED_PREFIX;
use c600_jumble::levels;
use c600_jumble::q5::transpose;
use c600_jumble::state::State;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
const PREVIEW: &str = "operation.preview";
const CANCEL: &str = "operation.preview.cancel";
const EXECUTE: &str = "operation.execute";
/// A tool's query row, which the solver invokes to run the tool.
const TOOL: &str = "tool.propose";
/// The pinned I_a menu's set and order digests.
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
const MANUAL: &str = "{\"author\":\"own\",\"producer\":{\"kind\":\"manual\"}}\n";
/// The longest word that these tests leave to the layer.
const SHORT: usize = 4;
/// The letters of the words that the worker computes, where the length does not matter.
const LONG: usize = 24;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| Arc::new(Kernel::load(&root().join("assets")).expect("the model loads"))))
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    Arc::clone(CTX.get_or_init(|| Arc::new(Context::load(&root().join("assets")).expect("the model loads"))))
}

fn fixture_json() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let path = root().join("research/jumbling/fixtures/wj-I_a.json");
        json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON")
    })
}

fn pinned() -> Menu {
    Menu::from_record(&ctx(), fixture_json().get("menu").expect("a menu")).expect("the pinned I_a menu")
}

/// The first `n` twists of the I_a fixture's journal: admissible from solved, and they leave the lattice.
fn journal(n: usize) -> Vec<Twist> {
    let records = fixture_json().get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
    let records = &records.expect("the fixture's journal")[..n];
    records.iter().map(|record| Twist::from_record(&ctx(), record).expect("a journal twist")).collect()
}

fn inverse(twist: &Twist) -> Twist {
    Twist::new(&ctx(), twist.grip, transpose(&twist.matrix)).expect("the exact inverse")
}

/// `n` letters that turn from solved: the first eight twists of the journal there and back, again and again.
fn menu_word(n: usize) -> Vec<Twist> {
    let there = journal(8);
    let back: Vec<_> = there.iter().rev().map(inverse).collect();
    there.into_iter().chain(back).cycle().take(n).collect()
}

/// `n` letters of 600-cell-Full, from all over the alphabet.
fn retained_word(n: usize) -> Vec<i64> {
    (0..n as i64).map(|i| (i * 37 % 600 + 1) * if i % 3 == 0 { -1 } else { 1 }).collect()
}

/// The letters of `word` as `jumble.word.commit` takes them.
fn letters(word: &[Twist]) -> Value {
    static CAPS: OnceLock<Mutex<HashMap<usize, Arc<Vec<Twist>>>>> = OnceLock::new();
    let menu_at = |cap: usize| {
        let mut caps = CAPS.get_or_init(Default::default).lock().unwrap();
        let items = caps.entry(cap).or_insert_with(|| {
            let items = pinned().for_cap(&ctx(), cap).expect("the menu at the grip");
            Arc::new(items.iter().cloned().collect())
        });
        Arc::clone(items)
    };
    let letter = |twist: &Twist| {
        let index = menu_at(twist.grip).iter().position(|item| item.matrix == twist.matrix);
        menu_letter(twist.grip as u32, index.expect("an item of the pinned menu") as u64)
    };
    Value::Array(word.iter().map(letter).collect())
}

fn menu_letter(cap: u32, index: u64) -> Value {
    let binding = Binding {
        request: wire::menu_request(SET, ORDER, index),
        cap,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").expect("a binding has a cap");
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn int(n: impl TryInto<i64>) -> Value {
    Value::Int(n.try_into().ok().expect("a small number"))
}

fn recipe(moves: &[i64]) -> Value {
    let moves = Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect());
    json::object([("recipe", Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]))])
}

fn at<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(value, |at, key| at.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", at.canonical())))
}

/// A clock the test moves by hand, in milliseconds.
#[derive(Clone, Default)]
struct Manual(Arc<AtomicU64>);

impl Clock for Manual {
    fn now(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::SeqCst))
    }
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit_kept(&self, _: &[u8], _: &BTreeMap<String, String>) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    clock: Manual,
}

/// A solved session that protects `orbits`, with the I_a menu, a provenance reader, a tool row and the manual clock at
/// zero.
fn session(jumble: bool, orbits: &[i64]) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(orbits).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.pin_menu(ctx(), pinned()).unwrap();
    layer.set_provenance(Box::new(Reader));
    let overlay = Overlay { module: "tools/propose".into(), entry: "run".into() };
    layer.register_overlay(TOOL, c600_command::Kind::Query, &[], overlay).unwrap();
    let clock = Manual::default();
    layer.set_clock(Box::new(clock.clone()));
    let mut f = Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), clock };
    if jumble {
        assert!(committed(&f.cross(JUMBLE_ON_ROW)));
    }
    f
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn jumble(&self) -> bool {
        self.layer.jumbled().is_some()
    }

    fn draft(&mut self, draft: Value) -> Receipt {
        self.call(PREVIEW, json::object([("draft", draft)]))
    }

    /// Previews `draft`, which the layer builds; the preview's number.
    fn preview(&mut self, draft: Value) -> u64 {
        let receipt = self.draft(draft);
        let id = running(&receipt);
        assert_eq!(self.layer.run_jobs(), 1);
        assert_eq!(self.pending(), Some(id), "{:?}", self.receipt(&receipt));
        id
    }

    /// Previews `draft`, whose word is long, and takes its job for the worker.
    fn long(&mut self, draft: Value) -> (Receipt, PreviewJob) {
        let receipt = self.draft(draft);
        let id = running(&receipt);
        let job = self.layer.take_preview_job(SHORT).expect("the preview of a long word goes to the worker");
        assert_eq!(self.layer.computing(), Some((id, job.letters())));
        (receipt, job)
    }

    /// A short word of the mode in force.
    fn short_draft(&self, n: usize) -> Value {
        match self.jumble() {
            true => json::object([("letters", letters(&menu_word(n)))]),
            false => recipe(&retained_word(n)),
        }
    }

    fn pending(&self) -> Option<u64> {
        self.layer.pending_preview().map(|preview| preview.id)
    }

    fn receipt(&self, receipt: &Receipt) -> Receipt {
        self.layer.outcome(&receipt.command, &receipt.request).expect("a receipt")
    }

    fn show(&mut self, id: u64) {
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
    }

    fn wait(&self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }

    /// Commits the pending preview as a press of the solver's does.
    fn commit(&mut self) -> Receipt {
        match self.layer.word_preview().map(|word| word.commit_args()) {
            Some(args) => self.call(JUMBLE_WORD_ROW, args),
            None => {
                let id = self.pending().expect("a pending preview");
                self.call(EXECUTE, json::object([("preview", int(id))]))
            }
        }
    }

    fn turn(&mut self) -> Receipt {
        match self.jumble() {
            true => {
                let revision = self.layer.revision().to_json();
                let Value::Object(mut args) = letters(&journal(1)).as_array().unwrap()[0].clone() else { panic!() };
                args.insert("revision".to_owned(), revision);
                self.call(JUMBLE_TWIST_ROW, Value::Object(args))
            }
            false => {
                let letter = menu_letter(0, 1);
                let args = [("cap", at(&letter, &["cap"]).clone()), ("rotation", at(&letter, &["letter"]).clone())];
                self.call(TWIST_ROW, json::object(args))
            }
        }
    }

    fn undo(&mut self) -> Receipt {
        let hint = self.layer.undo_hint(Direction::Undo).expect("an eligible target");
        self.call("session.undo", json::object([("hint", hint.to_json())]))
    }

    fn cross(&mut self, row: &str) -> Receipt {
        let revision = self.layer.revision().to_json();
        self.call(row, json::object([("revision", revision)]))
    }

    /// Protects `orbits` and no other, with the word that releasing one takes.
    fn protect(&mut self, orbits: &[i64]) -> Receipt {
        let orbits = Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit)).collect());
        self.call("protection.orbit.set", json::object([("confirm", Value::Bool(true)), ("orbits", orbits)]))
    }

    fn policy(&mut self, policy: &str) -> Receipt {
        self.call(POLICY_ROW, json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]))
    }

    /// Keeps `moves` as the solver's record `name`.
    fn keep(&mut self, name: &str, moves: &[i64]) -> Receipt {
        let payload = Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect());
        self.call(
            RECORD_ROW,
            json::object([("payload", payload), ("provenance", text(MANUAL)), ("record", text(name))]),
        )
    }

    fn log(&self) -> usize {
        self.layer.store().log.len()
    }

    /// Nothing is left of a computation: no preview is computed, no lane is taken, no commit needs it, and the solver's
    /// next preview builds and commits.
    fn goes_on(&mut self, what: &str) {
        assert_eq!(self.layer.computing(), None, "{what}");
        assert_eq!(self.layer.live_jobs(), [], "{what}: a job is left");
        assert_eq!(self.layer.run_jobs(), 0, "{what}: a job is left");
        assert_eq!(at(&self.layer.preview_status(), &["computing"]), &Value::Null, "{what}");
        let log = self.log();
        let id = self.preview(self.short_draft(2));
        self.show(id);
        self.wait(250);
        let receipt = self.commit();
        assert!(committed(&receipt), "{what}: {:?}", receipt.status);
        assert_eq!(self.log(), log + 1, "{what}");
    }
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(_))
}

fn running(receipt: &Receipt) -> u64 {
    match receipt.status {
        Status::Running(id) => id,
        ref status => panic!("not admitted: {status:?}"),
    }
}

/// What happens while a long word's preview is computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Nothing,
    Turn,
    Undo,
    /// Jumble on, or off again.
    Cross,
    Protect,
    Policy,
    /// The record that a retained draft read.
    EditRead,
    /// A record that no draft read.
    EditOther,
    /// The solver previews a short word, which the layer builds at once.
    Shorter,
    /// The solver previews another long word.
    Longer,
    Cancel,
    Stop,
    /// The session ends and another one opens, which computes a preview with the same number.
    Switch,
    /// The session ends.
    Close,
}

const EVENTS: [Event; 14] = [
    Event::Nothing,
    Event::Turn,
    Event::Undo,
    Event::Cross,
    Event::Protect,
    Event::Policy,
    Event::EditRead,
    Event::EditOther,
    Event::Shorter,
    Event::Longer,
    Event::Cancel,
    Event::Stop,
    Event::Switch,
    Event::Close,
];

/// When it happens: before the worker's first letter, between two letters, or after its last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    Start,
    Middle,
    End,
}

/// The session as a computation of `event` finds it: an older preview is on the screen, and the long word's is computed.
fn computing(jumble: bool, event: Event) -> (Fixture, Receipt, PreviewJob, Option<u64>) {
    let mut f = session(jumble, &[]);
    assert!(completed(&f.keep("read", &retained_word(LONG))));
    assert!(completed(&f.keep("other", &[1, 2])));
    if event == Event::Undo {
        assert!(committed(&f.turn()));
    }
    // A turn away from solved, eight there and eight back is not always open, so an undo's word is one that is.
    let old = f.preview(f.short_draft(1));
    f.show(old);
    f.wait(250);
    let draft = match jumble {
        true if event == Event::Undo => json::object([("letters", repeated())]),
        true => json::object([("letters", letters(&menu_word(LONG)))]),
        false => json::object([("record", text("read"))]),
    };
    let (receipt, job) = f.long(draft);
    (f, receipt, job, Some(old))
}

/// [`LONG`] turns of one cap, which nothing blocks.
fn repeated() -> Value {
    let one = &journal(1)[0];
    letters(&(0..LONG).map(|i| if i % 2 == 0 { inverse(one) } else { one.clone() }).collect::<Vec<_>>())
}

/// Does `event` in the session, which may end it; the receipt of the solver's own command, and what the journal gains.
fn happen(event: Event, f: &mut Option<Fixture>, computing: u64) -> (Option<Receipt>, usize) {
    if event == Event::Close {
        *f = None;
        return (None, 0);
    }
    if event == Event::Switch {
        let jumble = f.take().expect("a session").jumble();
        let (other, receipt, job, _) = self::computing(jumble, Event::Nothing);
        assert_eq!(job.id(), computing, "both sessions gave their previews the same number");
        // The other session's own worker still holds its job, which nothing here reports.
        std::mem::forget(job);
        *f = Some(other);
        return (Some(receipt), 0);
    }
    let f = f.as_mut().expect("a session");
    let (receipt, entries) = match event {
        Event::Nothing => return (None, 0),
        Event::Turn => (f.turn(), 1),
        Event::Undo => (f.undo(), 1),
        Event::Cross => (f.cross(if f.jumble() { JUMBLE_OFF_ROW } else { JUMBLE_ON_ROW }), 1),
        Event::Protect => (f.protect(&[3]), 1),
        Event::Policy => (f.policy("strict"), 1),
        Event::EditRead => (f.keep("read", &[5]), 1),
        Event::EditOther => (f.keep("other", &[5]), 1),
        Event::Shorter => (f.draft(f.short_draft(3)), 0),
        Event::Longer => (f.draft(f.short_draft(LONG - 1)), 0),
        Event::Cancel => (f.call(CANCEL, json::object([("preview", int(computing))])), 0),
        Event::Stop => (f.call(JOB_STOP_ROW, json::object([("job", int(computing))])), 0),
        Event::Switch | Event::Close => unreachable!("the session has ended"),
    };
    let fine = match event {
        Event::Shorter | Event::Longer => matches!(receipt.status, Status::Running(_)),
        _ => committed(&receipt) || completed(&receipt),
    };
    assert!(fine, "{event:?}: {:?}", receipt.status);
    (Some(receipt), entries)
}

/// The rulings' list, whole: every event before the worker's first letter, between two of its letters and after its last,
/// in both modes. No stale preview is pending afterwards, no lane stays taken, the journal holds the event's own entry
/// and nothing else, and a computation that nobody needs stops at its next letter.
#[test]
fn whatever_happens_while_a_preview_is_computed_leaves_the_session_whole() {
    const MIDDLE: usize = 9;
    for jumble in [false, true] {
        for event in EVENTS {
            for moment in [Moment::Start, Moment::Middle, Moment::End] {
                let what = format!("Jumble {jumble}, {event:?} at the {moment:?}");
                let (f, sent, job, old) = computing(jumble, event);
                let (mut f, id) = (Some(f), job.id());
                let log = f.as_ref().unwrap().log();
                let (mut happened, mut last) = (None, None);
                if moment == Moment::Start {
                    happened = Some(happen(event, &mut f, id));
                }
                let built = job.run_with(&mut |letter| {
                    if letter == MIDDLE && moment == Moment::Middle {
                        happened = Some(happen(event, &mut f, id));
                    }
                    last = Some(letter);
                });
                if moment == Moment::End {
                    happened = Some(happen(event, &mut f, id));
                }
                let (did, entries) = happened.expect("it happened");

                // What the worker did after the event: nothing, when nobody needs the preview any more.
                let survives = match event {
                    Event::Nothing | Event::EditOther => true,
                    // A menu word reads no record.
                    Event::EditRead => jumble,
                    _ => false,
                };
                let stops_at = match (survives, moment) {
                    (false, Moment::Start) => (!jumble).then_some(0),
                    (false, Moment::Middle) => Some(MIDDLE),
                    _ => Some(LONG - 1),
                };
                assert_eq!(last, stops_at, "{what}: the last letter that the worker came to");
                assert_eq!(built.abandoned(), !survives, "{what}");

                let Some(mut f) = f else {
                    assert_eq!(event, Event::Close, "{what}");
                    continue;
                };
                if event == Event::Switch {
                    // The other session keeps its own computation, and takes nothing from this one.
                    assert_eq!(f.layer.finish_preview_job(built), None, "{what}");
                    assert_eq!(f.layer.computing(), Some((id, LONG)), "{what}");
                    assert!(matches!(f.receipt(did.as_ref().unwrap()).status, Status::Running(_)), "{what}");
                    assert!(completed(&f.call(CANCEL, json::object([("preview", int(id))]))), "{what}");
                    f.goes_on(&what);
                    continue;
                }
                // The host runs the layer's jobs on every frame, whether the worker is done or not.
                let ran = f.layer.run_jobs();
                assert_eq!(ran, usize::from(matches!(event, Event::Shorter | Event::Longer)), "{what}");
                assert_eq!(f.log(), log + entries, "{what}");
                let answer = f.layer.finish_preview_job(built);
                assert_eq!(f.log(), log + entries, "{what}: a result writes nothing");

                let status = f.receipt(&sent).status;
                if survives {
                    assert_eq!(answer, Some(f.receipt(&sent)), "{what}");
                    assert!(completed(&f.receipt(&sent)), "{what}: {status:?}");
                    assert_eq!(f.pending(), Some(id), "{what}");
                    assert_eq!(f.layer.preview_state(old.unwrap()), Some(PreviewState::Replaced), "{what}");
                    if let Some(word) = f.layer.word_preview() {
                        let revision = f.layer.revision().to_json();
                        assert_eq!(at(&word.summary(), &["revision"]), &revision, "{what}: the revision of now");
                    }
                    f.show(id);
                    f.wait(250);
                    let receipt = f.commit();
                    assert!(committed(&receipt), "{what}: {:?}", receipt.status);
                } else {
                    assert_eq!(answer, None, "{what}: a late result says nothing");
                    let newer = did.expect("an event has a receipt");
                    let reason = match event {
                        Event::Shorter | Event::Longer => CancelReason::Superseded(newer.command.clone()),
                        Event::Cancel | Event::Stop => CancelReason::ByUser,
                        _ => CancelReason::ReplacedRevision,
                    };
                    assert_eq!(status, Status::Cancelled(reason), "{what}");
                    let (state, pending) = match event {
                        Event::Shorter | Event::Longer => (PreviewState::Replaced, Some(running(&newer))),
                        Event::Cancel | Event::Stop => (PreviewState::Cancelled, old),
                        Event::Turn | Event::Undo | Event::Cross => (PreviewState::Discarded, None),
                        _ => (PreviewState::Discarded, old),
                    };
                    assert_eq!(f.layer.preview_state(id), Some(state), "{what}");
                    assert_eq!(f.pending(), pending, "{what}: the preview that is pending");
                    let fresh = !matches!(event, Event::Protect | Event::Policy);
                    assert_eq!(f.layer.preview_fresh(), fresh && pending.is_some(), "{what}");
                }
                if event == Event::Protect {
                    assert!(completed(&f.protect(&[])), "{what}");
                }
                f.goes_on(&what);
            }
        }
    }
}

/// A newer preview that is long too takes the worker, again and again, and only the last one arrives. The solver's own
/// previews never meet a full lane.
#[test]
fn the_newest_of_many_long_previews_arrives() {
    for jumble in [false, true] {
        let mut f = session(jumble, &[]);
        let mut sent: Vec<(Receipt, PreviewJob)> = Vec::new();
        for n in 0..4 {
            let draft = f.short_draft(LONG + n);
            let one = f.long(draft);
            sent.push(one);
        }
        let newest = sent.last().expect("a preview").0.clone();
        let commands: Vec<_> = sent.iter().map(|(receipt, _)| receipt.command.clone()).collect();
        // The results come in any order; here the newest comes first.
        for (n, (receipt, job)) in sent.into_iter().enumerate().rev() {
            let answer = f.layer.finish_preview_job(job.run());
            assert_eq!(answer.is_some(), receipt == newest);
            if let Some(next) = commands.get(n + 1) {
                let superseded = Status::Cancelled(CancelReason::Superseded(next.clone()));
                assert_eq!(f.receipt(&receipt).status, superseded);
            }
            assert_eq!(f.pending(), Some(running(&newest)));
        }
        f.goes_on("four previews in a row");
    }
}

/// The poses of `state` and its digest.
fn poses(state: &State) -> (String, Vec<u32>) {
    (state.digest(&ctx()), state.pose_ids().iter().map(|&id| id as u32).collect())
}

/// Everything that the pending preview says, field by field.
fn fields(f: &Fixture) -> Vec<(&'static str, String)> {
    let head = f.layer.pending_preview().expect("a preview");
    let mut said = vec![("head", format!("{head:?}")), ("status", f.layer.preview_status().canonical())];
    if let Some(preview) = f.layer.preview() {
        said.push(("preview", format!("{preview:?}")));
        said.push(("summary", preview.summary().canonical()));
        said.push(("effect", preview.effect_json().canonical()));
        said.push(("base", preview.base.digest().to_owned()));
        said.push(("end", format!("{:?}", preview.end.as_ref().map(|end| end.digest()))));
    }
    if let Some(word) = f.layer.word_preview() {
        said.push(("summary", word.summary().canonical()));
        said.push(("effect", word.effect_json().canonical()));
        said.push(("arguments", word.commit_args().canonical()));
        said.push(("start", format!("{:?}", poses(word.start()))));
        said.push(("end", format!("{:?}", poses(word.end()))));
        let steps = at(&word.summary(), &["steps"]).as_i64().unwrap() as usize;
        for first in (0..=steps).step_by(steps.div_ceil(5)) {
            said.push(("prefix", format!("{first}: {:?}", poses(&word.prefix(&ctx(), first).unwrap()))));
        }
    }
    said
}

/// The preview of 500 letters that another thread computes is the one that the layer builds itself, field by field, and
/// so are its receipt and the reason of a word that cannot turn. Protection judges the letters alike under both
/// policies.
#[test]
fn a_worker_gives_the_preview_that_the_layer_builds() {
    let blocked = |n: usize| {
        let mut word = menu_word(n - 2);
        word.extend([1, 3].map(|letter| levels::primitive(&ctx(), letter).expect("a letter")));
        json::object([("letters", letters(&word))])
    };
    // 504 letters end where the journal's eighth twist leaves the puzzle, and there letter 3 is blocked after letter 1.
    let words = [
        (false, recipe(&retained_word(500)), 500),
        (true, json::object([("letters", letters(&menu_word(500)))]), 500),
        (true, blocked(506), 506),
    ];
    for (case, (jumble, draft, n)) in words.into_iter().enumerate() {
        for (policy, orbits) in [("net", &[][..]), ("net", &[3]), ("strict", &[3])] {
            let what = format!("word {case} under {policy} with {orbits:?} protected");
            let [mut here, mut there] = [(); 2].map(|()| {
                let mut f = session(jumble, orbits);
                assert!(completed(&f.policy(policy)));
                // The preview that it replaces, which a frame showed, so the new one settles.
                let old = f.preview(f.short_draft(1));
                f.show(old);
                f
            });
            let sent = here.draft(draft.clone());
            assert_eq!(here.layer.run_jobs(), 1);
            let (also, job) = there.long(draft.clone());
            assert_eq!((&also, job.letters()), (&sent, n));
            let built = std::thread::spawn(move || job.run()).join().expect("the worker ends");
            assert_eq!(there.layer.finish_preview_job(built), Some(here.receipt(&sent)), "{what}");
            assert_eq!(fields(&there), fields(&here), "{what}");
            let id = running(&sent);
            assert_eq!(there.layer.refused_preview(id), here.layer.refused_preview(id), "{what}");
            if case == 2 {
                assert_eq!(here.receipt(&sent).status.code(), Some(WORD_BLOCKED_PREFIX), "{what}");
                let reason = here.layer.refused_preview(id).expect("a reason");
                assert_eq!(at(reason, &["first_refused_prefix"]), &int(n), "{what}");
            } else {
                assert_eq!(here.pending(), Some(id), "{what}");
            }
            assert_eq!(there.layer.store().log, here.layer.store().log, "{what}");
        }
    }
}

/// While a preview is computed nothing commits, not even the older one that is still on the screen, and the refusal says
/// why. The window reads how long the word is. Afterwards the new preview commits as any other: shown first, and after
/// its interval.
#[test]
fn nothing_commits_while_a_preview_is_computed() {
    for jumble in [false, true] {
        let mut f = session(jumble, &[]);
        let old = f.preview(f.short_draft(1));
        f.show(old);
        f.wait(250);
        let row = if jumble { JUMBLE_WORD_ROW } else { EXECUTE };
        assert_eq!(f.layer.availability(row), Ok(()));
        let args = match f.layer.word_preview() {
            Some(word) => word.commit_args(),
            None => json::object([("preview", int(old))]),
        };
        let early = f.shell.prepare(&f.layer, row, args.clone()).unwrap();
        let log = f.log();

        let (sent, job) = f.long(f.short_draft(LONG));
        let id = running(&sent);
        let status = f.layer.preview_status();
        let said = json::object([("done", int(0)), ("letters", int(LONG)), ("preview", int(id))]);
        assert_eq!(at(&status, &["computing"]), &said);
        assert_eq!(
            (at(&status, &["preview"]), at(&status, &["end"])),
            (&int(old), &Value::Null),
            "the older one stays"
        );
        let why = format!("the preview of {LONG} letters is still being computed");
        assert_eq!(f.layer.availability(row).unwrap_err().detail, why);
        let late = f.shell.prepare(&f.layer, row, args).unwrap();
        for (press, when) in [(early, "before"), (late, "after")] {
            let receipt = f.shell.send(&mut f.layer, press);
            let Status::Refused(error) = receipt.status else { panic!("a press from {when} it: {:?}", receipt.status) };
            assert_eq!((error.code, error.detail.as_str()), (code::NO_FRESH_PREVIEW, why.as_str()), "{when}");
        }
        // The commit key, also when no frame shows a preview.
        if !jumble {
            let key = f.shell.press(&mut f.layer, "Ctrl+Enter", false).unwrap().expect("a receipt");
            assert_eq!(key.status.code(), Some(code::NO_FRESH_PREVIEW));
        }
        f.shell.presentation_unavailable(&mut f.layer);
        let key = f.shell.press(&mut f.layer, "Ctrl+Enter", false).unwrap_err();
        assert_eq!((key.code, key.detail.as_str()), (code::NO_FRESH_PREVIEW, why.as_str()));
        assert_eq!((f.log(), f.layer.live_jobs().len()), (log, 1));
        assert!(f.layer.live_jobs()[0].running);

        assert!(f.layer.finish_preview_job(job.run()).is_some());
        assert_eq!(at(&f.layer.preview_status(), &["computing"]), &Value::Null);
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::NO_FRESH_PREVIEW, "no frame showed it yet");
        f.show(id);
        let receipt = f.commit();
        assert_eq!(receipt.status.code(), Some(code::PREVIEW_SETTLING), "it replaced one that was on the screen");
        f.wait(250);
        assert!(committed(&f.commit()));
        assert_eq!(f.log(), log + 1);
    }
}

/// The commit of a menu word beside a computation is refused before its letters are looked up in the menu, however many
/// they are: a letter that is none says so only once nothing is computed.
#[test]
fn a_menu_words_commit_beside_a_computation_is_refused_before_its_letters_resolve() {
    let mut f = session(true, &[]);
    let old = f.preview(f.short_draft(2));
    f.show(old);
    f.wait(250);
    let Value::Object(mut args) = f.layer.word_preview().expect("a menu word").commit_args() else { panic!() };
    args.insert("letters".to_owned(), Value::Array(vec![menu_letter(0, 1), menu_letter(0, 1_000_000)]));
    let press = f.shell.prepare(&f.layer, JUMBLE_WORD_ROW, Value::Object(args.clone())).unwrap();
    let (_, job) = f.long(f.short_draft(LONG));
    let receipt = f.shell.send(&mut f.layer, press);
    let Status::Refused(error) = receipt.status else { panic!("{:?}", receipt.status) };
    let why = format!("the preview of {LONG} letters is still being computed");
    assert_eq!((error.code, error.detail), (code::NO_FRESH_PREVIEW, why));

    let id = job.id();
    assert!(completed(&f.call(CANCEL, json::object([("preview", int(id))]))));
    let receipt = f.call(JUMBLE_WORD_ROW, Value::Object(args));
    assert_eq!(receipt.status.code().map(|code| code.starts_with("KN2:")), Some(true), "{:?}", receipt.status);
    f.show(old);
    f.wait(250);
    assert!(committed(&f.commit()));
}

/// The cancel key ends the preview that is computed, and leaves the older one that the screen shows. A second press ends
/// that one.
#[test]
fn the_cancel_key_ends_the_preview_that_is_computed_first() {
    for shown in [true, false] {
        let mut f = session(false, &[]);
        let old = shown.then(|| f.preview(recipe(&[1])));
        old.into_iter().for_each(|old| f.show(old));
        let (sent, job) = f.long(recipe(&retained_word(LONG)));
        let key = f.shell.press(&mut f.layer, "Ctrl+Shift+Backspace", false).unwrap().expect("a receipt");
        assert!(completed(&key), "{:?}", key.status);
        assert_eq!(f.receipt(&sent).status, Status::Cancelled(CancelReason::ByUser));
        assert_eq!((f.pending(), f.layer.computing()), (old, None));
        assert_eq!(f.layer.finish_preview_job(job.run()), None);
        assert_eq!(f.pending(), old);
        if let Some(old) = old {
            f.show(old);
            f.wait(250);
            let key = f.shell.press(&mut f.layer, "Ctrl+Shift+Backspace", false).unwrap().expect("a receipt");
            assert!(completed(&key), "{:?}", key.status);
        } else {
            let end = at(&f.layer.preview_status(), &["end"]).clone();
            assert_eq!((at(&end, &["preview"]), at(&end, &["state"])), (&int(running(&sent)), &text("dropped")));
        }
        assert_eq!(f.pending(), None);
        f.goes_on("a cancelled preview");
    }
}

/// A computation that never came back is an ordinary failure of that preview: the older preview stays and commits, and
/// the lane is free.
#[test]
fn a_lost_worker_fails_one_preview() {
    for jumble in [false, true] {
        let mut f = session(jumble, &[]);
        let old = f.preview(f.short_draft(1));
        f.show(old);
        f.wait(250);
        let (sent, job) = f.long(f.short_draft(LONG));
        let lost = job.lost("the worker ended");
        assert_eq!((lost.id(), lost.abandoned()), (running(&sent), false));
        let receipt = f.layer.finish_preview_job(lost).expect("the preview's answer");
        let Status::Failed(error) = receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!((error.code, error.detail.as_str()), (code::ENGINE_LOST, "the worker ended"));
        assert_eq!(f.pending(), Some(old));
        // The thread may have been about to answer all the same: the job is over.
        assert_eq!(f.layer.finish_preview_job(job.run()), None);
        assert!(committed(&f.commit()));
        f.goes_on("a lost worker");
    }
}

/// A run's preview waits for no worker of the solver's: it is refused with a full lane, as beside any preview of theirs.
/// The solver's own preview takes the place of a run's.
#[test]
fn a_run_does_not_push_the_solvers_preview_away() {
    let mut f = session(false, &[]);
    let start = |f: &mut Fixture| {
        assert!(matches!(f.call(TOOL, json::object([])).status, Status::Running(_)));
        f.layer.take_program_job().expect("the tool's job").run()
    };
    let mut asked = 0;
    let mut propose = |f: &mut Fixture, run: &str, n: usize| {
        asked += 1;
        let invocation = Invocation {
            command: format!("{run}/{asked}"),
            row: PREVIEW.into(),
            args: json::object([("draft", recipe(&retained_word(n)))]),
            token: None,
            epoch: f.layer.revision().epoch,
            budget: None,
        };
        f.layer.invoke(&Caller::Runtime { run: run.to_owned() }, invocation)
    };
    let run = start(&mut f);
    let (sent, job) = f.long(recipe(&retained_word(LONG)));
    for n in [1, LONG] {
        let receipt = propose(&mut f, &run, n);
        assert_eq!(receipt.status.code(), Some(code::LANE_FULL), "{:?}", receipt.status);
    }
    assert_eq!(f.layer.finish_preview_job(job.run()), Some(f.receipt(&sent)));
    assert_eq!(f.pending(), Some(running(&sent)));
    let args = json::object([("preview", int(running(&sent)))]);
    f.show(running(&sent));
    assert!(completed(&f.call(CANCEL, args)));

    // The run's own long preview goes to the worker too, and the solver's takes its place.
    let theirs = propose(&mut f, &run, LONG);
    let id = running(&theirs);
    let job = f.layer.take_preview_job(SHORT).expect("a long word");
    assert_eq!(f.layer.computing(), Some((id, LONG)));
    let mine = f.preview(recipe(&[1]));
    assert_eq!(f.layer.finish_preview_job(job.run()), None);
    assert_eq!((f.pending(), f.layer.preview_state(id)), (Some(mine), Some(PreviewState::Replaced)));
}

/// The solver's list of repairs, which has the same lane, runs beside a preview that is computed, and leaves it.
#[test]
fn the_list_of_repairs_runs_beside_a_computation() {
    let mut f = session(true, &[]);
    let (sent, job) = f.long(f.short_draft(LONG));
    let revision = f.layer.revision().to_json();
    let args = json::object([("snapshot", revision), ("cap", Value::Int(57)), ("max_chunk", Value::Int(8))]);
    let list = f.call(REPAIR_LIST_ROW, args);
    running(&list);
    assert_eq!(f.layer.run_jobs(), 1);
    assert!(completed(&f.receipt(&list)), "{:?}", f.receipt(&list).status);
    assert_eq!(f.layer.computing(), Some((running(&sent), LONG)));
    assert_eq!(f.layer.finish_preview_job(job.run()), Some(f.receipt(&sent)));
    assert_eq!(f.pending(), Some(running(&sent)));
}

/// A short word is never the worker's, nor is a repair: the layer builds it when the host runs the jobs, in the frame of its
/// press.
#[test]
fn a_short_word_is_left_to_the_layer() {
    for jumble in [false, true] {
        let mut f = session(jumble, &[]);
        for (n, goes) in [(1, false), (SHORT, false), (SHORT + 1, true)] {
            let sent = f.draft(f.short_draft(n));
            let id = running(&sent);
            let job = f.layer.take_preview_job(SHORT);
            assert_eq!(job.is_some(), goes, "{n} letters");
            assert_eq!(f.layer.run_jobs(), usize::from(!goes), "{n} letters");
            job.into_iter().for_each(|job| assert!(f.layer.finish_preview_job(job.run()).is_some()));
            assert_eq!(f.pending(), Some(id), "{n} letters");
        }
        assert!(f.layer.take_preview_job(0).is_none(), "nothing is queued");
    }
    // A repair stays whatever the limit is: the host answers with it in the call that asks for it.
    let mut f = session(true, &[]);
    let id = running(&f.draft(json::object([("repair", letters(&menu_word(2)))])));
    assert!(f.layer.take_preview_job(0).is_none(), "a repair");
    assert_eq!((f.layer.run_jobs(), f.pending()), (1, Some(id)));
}

// ----- the word that a run gave -----

/// The session as a run ends in it with the word `moves`: the tool's job is taken, and nobody has reported it.
fn ended_run(f: &mut Fixture, moves: &[i64]) -> (Receipt, ProgramJob, RunWord) {
    let sent = f.call(TOOL, json::object([]));
    let job = f.layer.take_program_job().expect("the tool's job");
    assert_eq!(running(&sent), job.job);
    let word = RunWord {
        command: job.command.clone(),
        revision: job.revision.clone(),
        profile: f.layer.profile(),
        letters: moves.to_vec(),
        block: MANUAL.to_owned(),
        document: Some("mine.6cs".to_owned()),
    };
    (sent, job, word)
}

/// A run that ended with a long word, whose preview goes to the worker while the run's job goes on.
fn long_run(f: &mut Fixture) -> (Receipt, u64, PreviewJob, RunWord) {
    let (sent, job, word) = ended_run(f, &retained_word(LONG));
    let work = f.layer.take_run_preview(job.job, &word, SHORT).expect("a run's long word goes to the worker");
    assert_eq!(f.layer.computing(), Some((work.id(), LONG)));
    (sent, job.job, work, word)
}

fn value() -> Value {
    text("what the entry returned")
}

/// A run's word may be longer than one word step of a recipe, as the way of a reset may be: it is one preview and one
/// entry, and ends where the solver's own recipe of the same turns does.
#[test]
fn a_runs_word_may_be_longer_than_one_word_step() {
    const STEP: usize = 100_000;
    let moves = retained_word(STEP + 1);
    let [mut f, mut own] = [(); 2].map(|()| session(false, &[]));
    let (_, job, word) = ended_run(&mut f, &moves);
    let work = f.layer.take_run_preview(job.job, &word, SHORT).expect("a run's long word goes to the worker");
    assert_eq!(f.layer.computing(), Some((work.id(), STEP + 1)));
    f.layer.finish_preview_job(work.run());
    let end = f.layer.end_run(job.job, value(), &word).expect("the job runs");
    let id = end.preview.expect("a preview");
    assert!(completed(&end.receipt), "{:?}", end.receipt.status);

    let steps = moves.chunks(STEP).map(|step| at(&recipe(step), &["recipe"]).as_array().unwrap()[0].clone()).collect();
    let (_, work) = own.long(json::object([("recipe", Value::Array(steps))]));
    let same = work.id();
    own.layer.finish_preview_job(work.run());
    for (f, id) in [(&mut f, id), (&mut own, same)] {
        f.show(id);
        f.wait(250);
        assert!(committed(&f.commit()));
    }
    assert_eq!(f.layer.revision().digest, own.layer.revision().digest);
    assert_eq!(f.layer.position().order, 1, "one entry");
}

/// A run's word over the ceiling of a recipe is refused before anything of it turns, and the run says so in words.
#[test]
fn a_runs_word_over_the_ceiling_of_a_recipe_is_refused_in_words() {
    let mut f = session(false, &[]);
    let (_, job, word) = ended_run(&mut f, &retained_word(3_000_001));
    assert!(f.layer.take_run_preview(job.job, &word, SHORT).is_none());
    assert_eq!(f.layer.computing(), None);
    let end = f.layer.finish_run(job.job, value(), word).expect("the job runs");
    let why = end.preview.expect_err("too long");
    let said = "Preview expansion exceeds 3,000,000 primitives; split the batch";
    assert_eq!((why.code, &*why.detail), (c600_kernel::codes::PRIMITIVE_CEILING, said));
    assert!(matches!(end.receipt.status, Status::Failed(error) if error == why));
    assert!(f.layer.preview().is_none());
}

/// The preview that a worker computes of a run's word is the one that the layer builds itself, with the run as its caller,
/// its block and its origin. Until it is there the run goes on; then the run has its one answer, which is the same too,
/// and nothing is written.
#[test]
fn a_runs_long_word_is_previewed_as_the_layer_previews_it() {
    for moves in [retained_word(LONG), retained_word(500)] {
        let [mut here, mut there] = [(); 2].map(|()| session(false, &[]));
        let (_, job, word) = ended_run(&mut here, &moves);
        let end = here.layer.finish_run(job.job, value(), word).expect("the job runs");
        let id = end.preview.clone().expect("a preview");

        let (sent, job, word) = ended_run(&mut there, &moves);
        let log = there.log();
        let work = there.layer.take_run_preview(job.job, &word, SHORT).expect("it goes to the worker");
        assert_eq!((work.id(), work.letters()), (id, moves.len()));
        // The run goes on, and says so.
        assert_eq!((there.layer.run_preview(job.job), there.layer.end_run(job.job, value(), &word)), (None, None));
        assert!(matches!(there.receipt(&sent).status, Status::Running(_)), "{:?}", there.receipt(&sent).status);
        let live: Vec<_> = there.layer.live_jobs().into_iter().map(|job| (job.id, job.row, job.running)).collect();
        assert_eq!(live, [(job.job, TOOL.to_owned(), true), (id, PREVIEW.to_owned(), true)]);
        assert_eq!((there.layer.run_jobs(), there.pending()), (0, None), "the worker has it");

        let built = std::thread::spawn(move || work.run()).join().expect("the worker ends");
        let landed = there.layer.finish_preview_job(built).expect("the preview's answer");
        assert!(completed(&landed), "{:?}", landed.status);
        assert!(matches!(there.receipt(&sent).status, Status::Running(_)), "the run's own answer is still to come");
        assert_eq!(there.layer.run_preview(job.job), Some(Ok(id)));
        assert_eq!(there.layer.end_run(job.job, value(), &word), Some(end));
        assert_eq!(there.layer.end_run(job.job, value(), &word), None, "a run has one answer");
        assert_eq!(fields(&there), fields(&here));
        assert_eq!(there.layer.preview().unwrap().block.as_deref(), Some(MANUAL));
        assert_eq!((there.log(), there.layer.live_jobs().len()), (log, 0));

        there.show(id);
        assert_eq!(there.commit().status.code(), Some(code::PREVIEW_SETTLING), "a run prepared it");
        there.wait(250);
        assert!(committed(&there.commit()));
        there.goes_on("a run's word");
    }
}

/// Every event while a run's word is computed, before the first letter, between two and after the last. When what the run
/// read changed, the run is over or void with it, as any run in progress. The solver's own preview, cancel or stop ends the computation
/// alone, and the run completes with the reason in words. No event leaves a lane taken, and a late result says nothing.
#[test]
fn whatever_happens_while_a_runs_word_is_computed_leaves_the_session_whole() {
    let events = EVENTS.into_iter().filter(|event| !matches!(event, Event::Switch));
    for (event, moment) in events.flat_map(|e| [Moment::Start, Moment::Middle, Moment::End].map(|m| (e, m))) {
        let what = format!("{event:?} at the {moment:?}");
        let mut f = session(false, &[]);
        assert!(completed(&f.keep("read", &[1])));
        if event == Event::Undo {
            assert!(committed(&f.turn()));
        }
        let (sent, run, work, word) = long_run(&mut f);
        let (id, log, mut f) = (work.id(), f.log(), Some(f));
        let mut happened = (moment == Moment::Start).then(|| happen(event, &mut f, id));
        let built = work.run_with(&mut |letter| {
            if letter == 9 && moment == Moment::Middle {
                happened = Some(happen(event, &mut f, id));
            }
        });
        let (did, entries) = happened.unwrap_or_else(|| happen(event, &mut f, id));
        let Some(mut f) = f else {
            assert!(built.abandoned(), "{what}");
            continue;
        };
        let survives = matches!(event, Event::Nothing | Event::EditRead | Event::EditOther);
        assert_eq!(built.abandoned(), !survives, "{what}");
        let newer = usize::from(matches!(event, Event::Shorter | Event::Longer));
        assert_eq!(f.layer.run_jobs(), newer, "{what}: only the solver's own preview is left to build");
        assert_eq!(f.layer.finish_preview_job(built).is_some(), survives, "{what}");
        let preview = f.layer.run_preview(run);
        let end = f.layer.end_run(run, value(), &word);
        assert_eq!(f.layer.end_run(run, value(), &word), None, "{what}: one answer");
        assert_eq!(end.as_ref().map(|end| end.preview.clone()), preview, "{what}");
        assert_eq!(f.log(), log + entries, "{what}");
        let status = f.receipt(&sent).status;
        match (survives, event) {
            (true, _) => {
                assert_eq!((preview, f.pending()), (Some(Ok(id)), Some(id)), "{what}");
                assert!(matches!(status, Status::Completed(_)), "{what}: {status:?}");
            }
            (_, Event::Shorter | Event::Longer | Event::Cancel | Event::Stop) => {
                let error = preview.expect("the run waits for its end").expect_err("no preview");
                let (code, words) = match event {
                    Event::Cancel | Event::Stop => (code::BY_USER, "was cancelled while it was computed"),
                    _ => (code::PREVIEW_REPLACED, "was replaced while it was computed"),
                };
                assert_eq!((error.code, error.detail), (code, format!("preview {id} {words}")), "{what}");
                assert!(matches!(status, Status::Completed(_)), "{what}: {status:?}");
                assert_eq!(f.pending(), did.filter(|_| newer == 1).map(|mine| running(&mine)), "{what}");
            }
            // The state stands, so the run is still there to end, and it is void as one that ends after the change.
            (_, Event::Protect | Event::Policy) => {
                let void = "the protection changed after the run started, so its result is void";
                let void = Error::new(code::REVISION_CHANGED, void);
                assert_eq!((preview, f.pending()), (Some(Err(void.clone())), None), "{what}");
                assert_eq!(status, Status::Failed(void), "{what}");
                assert_eq!(f.layer.preview_state(id), Some(PreviewState::Discarded), "{what}");
            }
            _ => {
                assert_eq!((preview, f.pending()), (None, None), "{what}: the run is over");
                assert_eq!(status, Status::Cancelled(CancelReason::ReplacedRevision), "{what}");
                assert_eq!(f.layer.preview_state(id), Some(PreviewState::Discarded), "{what}");
            }
        }
        if event == Event::Protect {
            assert!(completed(&f.protect(&[])), "{what}");
        }
        f.goes_on(&what);
    }
}

/// The run itself ends while its word is computed: the solver stops it, or the host reports it as void, because its script
/// is not the active one any more. The computation ends with it, and its preview never comes.
#[test]
fn a_run_that_is_over_takes_its_computation_with_it() {
    for stopped in [true, false] {
        let mut f = session(false, &[]);
        let (sent, run, work, word) = long_run(&mut f);
        let id = work.id();
        let status = if stopped {
            assert!(completed(&f.call(JOB_STOP_ROW, json::object([("job", int(run))]))));
            Status::Cancelled(CancelReason::ByUser)
        } else {
            let void = Error::new(code::REVISION_CHANGED, "another text of the module is in use");
            let receipt = f.layer.finish_program_job(run, Err(void.clone())).expect("the run's answer");
            assert_eq!(receipt.status, Status::Failed(void.clone()));
            Status::Failed(void)
        };
        assert_eq!((f.layer.computing(), f.layer.live_jobs().len()), (None, 0), "stopped: {stopped}");
        let built = work.run();
        assert!(built.abandoned());
        assert_eq!(f.layer.finish_preview_job(built), None);
        assert_eq!((f.layer.run_preview(run), f.layer.end_run(run, value(), &word)), (None, None));
        assert_eq!((f.pending(), f.receipt(&sent).status), (None, status));
        assert_eq!(
            f.layer.preview_state(id),
            Some(if stopped { PreviewState::Cancelled } else { PreviewState::Discarded })
        );
        f.goes_on("a run that is over");
        // The solver never got the word, so it is their own when they type it.
        assert_eq!(typed_origin(&mut f), Some(Origin::Typed), "stopped: {stopped}");
    }
    // A restart ends everything of its epoch.
    let mut f = session(false, &[]);
    let (_, run, work, word) = long_run(&mut f);
    f.layer.restart(Secret::fixed(SECRET));
    assert_eq!(f.layer.finish_preview_job(work.run()), None);
    assert_eq!((f.layer.run_preview(run), f.layer.end_run(run, value(), &word), f.pending()), (None, None, None));
}

/// A preview of the solver's that a frame shows by the time the run's is computed stays, as it does when the layer builds
/// the run's word itself, and the run says why its word is none. One that nobody has seen yet is replaced.
#[test]
fn a_runs_word_lands_on_no_preview_that_the_solver_sees() {
    for seen in [true, false] {
        let mut f = session(false, &[]);
        let mine = f.preview(recipe(&[1]));
        let (sent, run, work, word) = long_run(&mut f);
        let id = work.id();
        if seen {
            f.show(mine);
        }
        assert!(f.layer.finish_preview_job(work.run()).is_some());
        let end = f.layer.end_run(run, value(), &word).expect("the run's end");
        assert!(completed(&end.receipt) && completed(&f.receipt(&sent)), "{:?}", end.receipt.status);
        if seen {
            let error = end.preview.expect_err("the shown preview stays");
            assert_eq!((error.code, error.detail), (code::PREVIEW_SHOWN, format!("preview {mine} is open")));
            f.wait(250);
            assert_eq!(f.pending(), Some(mine));
            assert!(committed(&f.commit()));
        } else {
            assert_eq!((end.preview, f.pending()), (Ok(id), Some(id)));
            assert_eq!(f.layer.preview_state(mine), Some(PreviewState::Replaced));
        }
        f.goes_on("a run beside a preview");
    }
}

/// A computation that never came back leaves the run's value, and the run says that there is no preview.
#[test]
fn a_lost_worker_leaves_a_runs_value_and_says_so() {
    let mut f = session(false, &[]);
    let (sent, run, work, word) = long_run(&mut f);
    assert!(f.layer.finish_preview_job(work.lost("the worker ended")).is_some());
    assert_eq!(f.layer.finish_preview_job(work.run()), None);
    let end = f.layer.end_run(run, value(), &word).expect("the run's end");
    assert_eq!(end.preview, Err(Error::new(code::ENGINE_LOST, "the worker ended")));
    assert_eq!((end.receipt.clone(), f.pending()), (f.receipt(&sent), None));
    assert!(completed(&end.receipt));
    f.goes_on("a lost worker");
    // The value has the word, so it is the run's when the solver types it.
    assert_ne!(typed_origin(&mut f), Some(Origin::Typed));
}

/// The origin of the word of [`long_run`] once the solver types it.
fn typed_origin(f: &mut Fixture) -> Option<Origin> {
    f.preview(recipe(&retained_word(LONG)));
    f.layer.preview().expect("the typed word").origin.clone()
}

/// A preview that the solver asked for after the run began stays, though no frame has shown it yet, whether the worker
/// or the layer would build the run's. The run has its value and says why its word is no preview.
#[test]
fn a_newer_preview_of_the_solvers_outlasts_an_older_run() {
    for beside in [true, false] {
        let mut f = session(false, &[]);
        let (sent, job, word) = ended_run(&mut f, &retained_word(LONG));
        let mine = f.preview(recipe(&[1]));
        let end = match beside.then(|| f.layer.take_run_preview(job.job, &word, SHORT)).flatten() {
            Some(work) => {
                f.layer.finish_preview_job(work.run());
                f.layer.end_run(job.job, value(), &word)
            }
            None => f.layer.finish_run(job.job, value(), word),
        };
        let end = end.expect("the run's end");
        assert_eq!(f.pending(), Some(mine), "beside: {beside}");
        let error = end.preview.expect_err("the solver's newer preview stays");
        assert_eq!((error.code, error.detail), (code::PREVIEW_SHOWN, format!("preview {mine} is open")));
        assert!(completed(&f.receipt(&sent)));
        f.show(mine);
        f.wait(250);
        assert!(committed(&f.commit()));
    }
}

/// Only a word that would be a preview goes to the worker. For any other, and for a short one, nothing changes, and
/// `finish_run` gives the run its end: a word of another revision or another command, one beside a preview that the solver
/// sees or that a worker computes for them, and one of a job that does not run.
#[test]
fn a_word_that_is_no_preview_is_left_to_the_end_of_its_run() {
    type Case = (&'static str, fn(&mut Fixture), fn(&mut RunWord), Option<&'static str>);
    let nothing: fn(&mut Fixture) = |_| {};
    let cases: [Case; 5] = [
        ("a short word", nothing, |word| word.letters.truncate(SHORT), None),
        ("another command's", nothing, |word| word.command = "shell/99".into(), Some(code::OUTSIDE_SOLVER_COMMAND)),
        ("another state's", nothing, |word| word.revision.state += 1, Some(code::REVISION_CHANGED)),
        (
            "beside a preview on the screen",
            |f| {
                let mine = f.preview(recipe(&[1]));
                f.show(mine);
            },
            |_| {},
            Some(code::PREVIEW_SHOWN),
        ),
        (
            "beside a computation",
            |f| {
                let (_, job) = f.long(recipe(&retained_word(LONG + 1)));
                std::mem::forget(job);
            },
            |_| {},
            Some(code::LANE_FULL),
        ),
    ];
    for (what, before, change, refused) in cases {
        let mut f = session(false, &[]);
        let (_, job, mut word) = ended_run(&mut f, &retained_word(LONG));
        before(&mut f);
        change(&mut word);
        let (pending, computing, live) = (f.pending(), f.layer.computing(), f.layer.live_jobs());
        assert!(f.layer.take_run_preview(job.job, &word, SHORT).is_none(), "{what}");
        assert_eq!((f.pending(), f.layer.computing(), f.layer.live_jobs()), (pending, computing, live), "{what}");
        assert_eq!((f.layer.run_preview(job.job), f.layer.end_run(job.job, value(), &word)), (None, None), "{what}");
        let end = f.layer.finish_run(job.job, value(), word.clone()).expect("the job runs");
        assert_eq!(end.preview.as_ref().err().map(|error| error.code), refused, "{what}: {end:?}");
        assert!(f.layer.take_run_preview(job.job, &word, SHORT).is_none(), "{what}: the run is over");
    }
}
