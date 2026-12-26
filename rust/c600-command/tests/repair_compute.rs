//! The repair list that a host computes on a worker (K2 P7-06, draft): what the worker gives is the kernel's list, byte
//! for byte; the solver goes on beside it; whatever moves the state ends it; an ask at another cap takes its place; and
//! nothing but a completed list ever stands in for one.
//!
//! No test here waits or sleeps. The worker is the test itself: `RepairListJob::run_with` calls the test before the first
//! pair and after every pair, so an event falls where the test says.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::{
    code, digest, Caller, CancelReason, CommandLayer, Completion, CompletionKind, Direction, HeadlessFrames,
    Invocation, Kind, LiveJob, MemoryStore, Origin, Overlay, Profile, Receipt, RepairListJob, Secret, Shell, Status,
    Table, JOB_STOP_ROW, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW, REPAIR_LIST_ROW,
};
use c600_jumble::levels::{self, Base};
use c600_jumble::observe::cuts::repair_list;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectionMode};

const SECRET: [u8; 32] = [7; 32];
const PREVIEW: &str = "operation.preview";
/// The pinned I_a menu's set and order digests.
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
/// The two caps that are misaligned after the first two turns of the journal; they meet, so each list has 59 pairs.
const CAPS: [i64; 2] = [57, 86];
const PAIRS: u64 = 59;
/// A cap that is closed there.
const CLOSED: i64 = 0;
const MIDDLE: u64 = 9;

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

/// The first `n` twists of the I_a fixture's jumbling journal.
fn journal(n: usize) -> Vec<Twist> {
    let records = fixture_json().get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
    let records = &records.expect("the fixture's journal")[..n];
    records.iter().map(|record| Twist::from_record(&ctx(), record).expect("a journal twist")).collect()
}

fn item(cap: usize, index: usize) -> Twist {
    pinned().for_cap(&ctx(), cap).expect("the menu at the cap")[index].clone()
}

/// `twist` as a letter of `jumble.word.commit`.
fn letter(twist: &Twist) -> Value {
    let items = pinned().for_cap(&ctx(), twist.grip).expect("the menu at the grip");
    let index = items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the pinned menu");
    let binding = Binding {
        request: wire::menu_request(SET, ORDER, index as u64),
        cap: twist.grip as u32,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").expect("a binding has a cap");
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

/// The kernel's whole list at `cap` after the first `n` turns of the journal, computed in one piece.
fn kernel_list(n: usize, cap: i64) -> Value {
    let ctx = ctx();
    let menu = Arc::new(pinned());
    let identity = ctx.identity(Some(&menu));
    let solved = levels::Snapshot::solved(&ctx, Some(menu));
    let derived = levels::derive(&ctx, Base::Snapshot(&solved), &identity, &journal(n), ProtectionMode::Net, &[]);
    let Ok(levels::Derivation::Derived(derived)) = derived.expect("no engine error") else { panic!("a blocked turn") };
    repair_list(&ctx, derived.state(), cap, None, None, None).expect("no engine error")
}

/// `value` without the layer's `statement`.
fn unworded(value: &Value) -> Value {
    let Value::Object(mut fields) = value.clone() else { panic!("a list is an object") };
    assert!(fields.remove("statement").is_some(), "the layer words the list");
    Value::Object(fields)
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

/// A solving session with Jumble on after the first `n` turns of the journal, with the query row `tool.repairs`.
fn after(n: usize) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let (table, store, secret) = (Table::h08().with_drafts(), MemoryStore::default(), Secret::fixed(SECRET));
    let mut layer = CommandLayer::new_with_profile(k, table, secret, store, "s1", start, protected, Profile::Solving);
    let overlay = Overlay { module: "tools/jumbling".into(), entry: "repairs".into() };
    layer.register_overlay("tool.repairs", Kind::Query, &[], overlay).unwrap();
    layer.pin_menu(ctx(), pinned()).unwrap();
    let mut f = Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") };
    f.cross(JUMBLE_ON_ROW);
    for twist in journal(n) {
        f.turn(&twist);
    }
    f
}

fn list_args(f: &Fixture, cap: i64, chunk: i64) -> Value {
    let revision = f.layer.revision().to_json();
    json::object([("snapshot", revision), ("cap", Value::Int(cap)), ("max_chunk", Value::Int(chunk))])
}

fn running(receipt: &Receipt) -> u64 {
    match receipt.status {
        Status::Running(id) => id,
        ref status => panic!("not admitted: {status:?}"),
    }
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn cross(&mut self, row: &str) {
        let revision = self.layer.revision().to_json();
        let receipt = self.call(row, json::object([("revision", revision)]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn turn(&mut self, twist: &Twist) {
        let Value::Object(mut args) = letter(twist) else { panic!("a letter is an object") };
        args.insert("revision".to_owned(), self.layer.revision().to_json());
        let receipt = self.call(JUMBLE_TWIST_ROW, Value::Object(args));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn undo(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).expect("an eligible target");
        let receipt = self.call("session.undo", json::object([("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn ask(&mut self, cap: i64) -> Receipt {
        let args = list_args(self, cap, 8);
        self.call(REPAIR_LIST_ROW, args)
    }

    /// Asks for the list at `cap` and takes its job for the worker.
    fn take(&mut self, cap: i64) -> (Receipt, RepairListJob) {
        let receipt = self.ask(cap);
        let job = self.layer.take_repair_job().expect("the list goes to the worker");
        assert_eq!((job.id(), job.cap()), (running(&receipt), cap));
        assert_eq!(self.layer.run_jobs(), 0, "it is the worker's");
        (receipt, job)
    }

    /// The whole list at `cap`, by the worker.
    fn listed(&mut self, cap: i64) -> (u64, Value) {
        let (receipt, job) = self.take(cap);
        let id = job.id();
        assert_eq!(self.layer.finish_repair_job(job.run()), Some(self.receipt(&receipt)));
        (id, self.layer.repair_list(id).expect("the list").clone())
    }

    fn receipt(&self, receipt: &Receipt) -> Receipt {
        self.layer.outcome(&receipt.command, &receipt.request).expect("a receipt")
    }

    fn list_job(&self) -> Option<LiveJob> {
        self.layer.live_jobs().into_iter().find(|job| job.row == REPAIR_LIST_ROW)
    }

    /// Previews `word`; the preview's number.
    fn preview(&mut self, word: &[Twist]) -> u64 {
        let letters = Value::Array(word.iter().map(letter).collect());
        let receipt = self.call(PREVIEW, json::object([("draft", json::object([("letters", letters)]))]));
        assert_eq!(self.layer.run_jobs(), 1, "{:?}", receipt.status);
        assert_eq!(self.layer.pending_preview().map(|preview| preview.id), receipt.job);
        running(&receipt)
    }

    /// Commits `word` as the solver does; the origin that its note gives.
    fn commit(&mut self, word: &[Twist]) -> Option<Origin> {
        let id = self.preview(word);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        let args = self.layer.word_preview().expect("a word's preview").commit_args();
        let receipt = self.call(JUMBLE_WORD_ROW, args);
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        self.layer.store().notes.last_key_value().unwrap().1.origin.clone()
    }

    fn from_run(&mut self, run: &str, command: &str, row: &str, args: Value) -> Receipt {
        let epoch = self.layer.revision().epoch;
        let (command, row) = (command.to_owned(), row.to_owned());
        let invocation = Invocation { command, row, args, token: None, epoch, budget: None };
        self.layer.invoke(&Caller::Runtime { run: run.to_owned() }, invocation)
    }
}

/// The word of the first row of `list`, the kernel's answer at `cap`.
fn first_row(list: &Value, cap: i64) -> [Twist; 3] {
    let rows = list.get("rows").and_then(Value::as_array).expect("rows");
    let row: Vec<usize> = rows[0].as_array().unwrap()[..4].iter().map(|n| n.as_i64().unwrap() as usize).collect();
    [item(cap as usize, row[0]), item(row[1], row[2]), item(cap as usize, row[3])]
}

/// What happens beside a list that the worker computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    Turn,
    Undo,
    Preview,
    Protect,
    Stop,
    Restart,
}

/// Every command of the solver's is answered in its call while the worker is before its first pair, between two pairs or
/// after the last one. What moves the state ends the list with its receipt, and so does a cancel; the worker then looks at
/// no further pair, and what it still gives is nobody's. A preview and a protection leave the list, which arrives whole.
#[test]
fn the_solver_goes_on_while_a_list_is_computed() {
    use Act::*;
    let whole = kernel_list(2, CAPS[0]);
    for act in [Nothing, Turn, Undo, Preview, Protect, Stop, Restart] {
        for moment in [0, MIDDLE, PAIRS] {
            let what = format!("{act:?} after {moment} pairs");
            let mut f = after(2);
            let (sent, job) = f.take(CAPS[0]);
            let id = running(&sent);
            let (mut seen, mut late) = (Vec::new(), 0);
            let found = job.run_with(&mut |done, total| {
                assert_eq!(total, PAIRS, "{what}");
                if seen.contains(&moment) {
                    late += 1;
                }
                seen.push(done);
                if done != moment {
                    return;
                }
                match act {
                    Nothing => {}
                    Turn => f.turn(&journal(3)[2]),
                    Undo => f.undo(),
                    Preview => {
                        f.preview(&journal(3)[2..]);
                    }
                    Protect => {
                        let orbits = Value::Array(vec![Value::Int(3)]);
                        let args = json::object([("confirm", Value::Bool(true)), ("orbits", orbits)]);
                        let receipt = f.call("protection.orbit.set", args);
                        assert!(receipt.status.code().is_none(), "{:?}", receipt.status);
                    }
                    Stop => {
                        let args = json::object([("job", Value::Int(id as i64))]);
                        let receipt = f.call(JOB_STOP_ROW, args);
                        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
                    }
                    Restart => f.layer.restart(Secret::fixed(SECRET)),
                }
            });
            let reason = match act {
                Nothing | Preview | Protect => None,
                Stop => Some(CancelReason::ByUser),
                _ => Some(CancelReason::ReplacedRevision),
            };
            if act == Restart {
                assert_eq!((f.layer.finish_repair_job(found), late), (None, 0), "{what}");
                assert_eq!((f.layer.live_jobs(), f.layer.repair_list(id)), (vec![], None), "{what}");
            } else if let Some(reason) = reason {
                assert_eq!(f.receipt(&sent).status, Status::Cancelled(reason), "{what}");
                assert!(found.abandoned(), "{what}");
                assert_eq!((f.layer.finish_repair_job(found), late), (None, 0), "{what}");
                assert_eq!((f.list_job(), f.layer.repair_list(id)), (None, None), "{what}");
            } else {
                assert_eq!(seen, (0..=PAIRS).collect::<Vec<_>>(), "{what}");
                let receipt = f.layer.finish_repair_job(found).expect("the list's answer");
                assert!(matches!(receipt.status, Status::Completed(_)), "{what}: {:?}", receipt.status);
                assert_eq!(unworded(f.layer.repair_list(id).expect("the list")), whole, "{what}");
            }
            assert_eq!(f.layer.run_jobs(), 0, "{what}: nothing is left");
        }
    }
}

/// Jumble goes off from the lattice alone, where the kernel answers at once that no cap is misaligned: the list ends too.
#[test]
fn jumble_off_ends_the_list() {
    let mut f = after(0);
    let (sent, job) = f.take(CAPS[0]);
    f.cross(JUMBLE_OFF_ROW);
    assert_eq!(f.receipt(&sent).status, Status::Cancelled(CancelReason::ReplacedRevision));
    assert_eq!(f.layer.finish_repair_job(job.run()), None);
    assert_eq!(f.layer.repair_list(running(&sent)), None);
}

/// The layer's end stops the worker too, wherever it is.
#[test]
fn the_layers_end_stops_the_worker() {
    for moment in [0, MIDDLE] {
        let mut f = after(2);
        let (_, job) = f.take(CAPS[0]);
        let (mut layer, mut newest) = (Some(f.layer), 0);
        let found = job.run_with(&mut |done, _| {
            newest = done;
            if done == moment {
                layer = None;
            }
        });
        assert_eq!((newest, found.abandoned()), (moment, true), "no pair after the end");
    }
}

/// JI.12, JI.14: whatever the chunk that the invocation names, the list is the kernel's whole one, byte for byte, with the
/// layer's `statement` and no other field; so is the kernel's error for a closed cap. The layer that builds it where it
/// stands gives the same bytes.
#[test]
fn a_list_is_the_kernels_whatever_the_chunk() {
    for (n, cap) in [(1, CAPS[0]), (2, CAPS[0]), (2, CAPS[1]), (2, CLOSED)] {
        let kernel = kernel_list(n, cap);
        let mut answers = Vec::new();
        for chunk in [1, 8, i64::MAX] {
            for worker in [true, false] {
                let mut f = after(n);
                let args = list_args(&f, cap, chunk);
                let receipt = f.call(REPAIR_LIST_ROW, args);
                let id = running(&receipt);
                match worker {
                    true => {
                        let job = f.layer.take_repair_job().expect("a list");
                        assert!(f.layer.finish_repair_job(job.run()).is_some());
                    }
                    false => assert_eq!(f.layer.run_jobs(), 1),
                }
                let value = f.layer.repair_list(id).expect("the list").clone();
                assert_eq!(unworded(&value).canonical(), kernel.canonical(), "cap {cap}, chunk {chunk}");
                let Status::Completed(Completion { kind, revision, result: Some(result) }) = f.receipt(&receipt).status
                else {
                    panic!("no completion")
                };
                assert_eq!((kind, &revision), (CompletionKind::Query, f.layer.revision()));
                assert_eq!((result.job, result.digest), (Some(id), digest(&value)));
                answers.push(value.canonical());
            }
        }
        assert!(answers.windows(2).all(|pair| pair[0] == pair[1]), "cap {cap}");
    }
}

/// A computation that was cancelled, lost or replaced is never a list, and leaves the earlier list of the same state, whose
/// rows still name their words. So does the kernel's error for a closed cap, whose own answer stays readable.
#[test]
fn an_earlier_list_stays_until_another_one_is_whole() {
    #[derive(Clone, Copy, Debug)]
    enum End {
        Stopped,
        Lost,
        Replaced,
        Closed,
    }
    for end in [End::Stopped, End::Lost, End::Replaced, End::Closed] {
        let mut f = after(2);
        let (first, list) = f.listed(CAPS[0]);
        let what = format!("{end:?}");
        match end {
            End::Stopped => {
                let (sent, job) = f.take(CAPS[1]);
                f.call(JOB_STOP_ROW, json::object([("job", Value::Int(running(&sent) as i64))]));
                assert_eq!(f.layer.finish_repair_job(job.run()), None);
                assert_eq!(f.receipt(&sent).status, Status::Cancelled(CancelReason::ByUser));
                assert_eq!(f.layer.repair_list(running(&sent)), None);
            }
            End::Lost => {
                let (sent, job) = f.take(CAPS[1]);
                let lost = job.lost("the worker ended");
                assert_eq!((lost.id(), lost.abandoned()), (running(&sent), false));
                let receipt = f.layer.finish_repair_job(lost).expect("the list's answer");
                let Status::Failed(error) = &receipt.status else { panic!("{:?}", receipt.status) };
                assert_eq!((error.code, error.detail.as_str()), (code::ENGINE_LOST, "the worker ended"));
                assert_eq!(f.layer.repair_list(running(&sent)), None);
                assert_eq!(f.layer.finish_repair_job(job.run()), None, "the job is over");
            }
            End::Replaced => {
                let (sent, job) = f.take(CAPS[1]);
                let (newer, next) = f.take(CLOSED);
                let by = CancelReason::Superseded(newer.command.clone());
                assert_eq!(f.receipt(&sent).status, Status::Cancelled(by));
                assert_eq!(f.layer.finish_repair_job(job.run()), None);
                assert_eq!(f.layer.repair_list(running(&sent)), None);
                assert!(f.layer.finish_repair_job(next.lost("the worker ended")).is_some());
            }
            End::Closed => {
                let (closed, answer) = f.listed(CLOSED);
                assert_eq!(answer.get("status").and_then(Value::as_str), Some("error"));
                assert_eq!(f.layer.repair_list(closed), Some(&answer));
            }
        }
        assert_eq!(f.layer.repair_list(first), Some(&list), "{what}");
        assert_eq!(f.commit(&first_row(&list, CAPS[0])), Some(Origin::Repair), "{what}");
        assert_eq!(f.layer.repair_list(first), None, "{what}: it spoke of the state before");
    }

    // A whole list takes the place of the one before.
    let mut f = after(2);
    let (first, list) = f.listed(CAPS[0]);
    let (second, other) = f.listed(CAPS[1]);
    assert_eq!((f.layer.repair_list(first), f.layer.repair_list(second)), (None, Some(&other)));
    assert_eq!(f.commit(&first_row(&list, CAPS[0])), Some(Origin::Typed));
}

/// A word is no repair of a list that is still computed, nor of one that did not end.
#[test]
fn a_running_list_names_no_word() {
    let word = first_row(&kernel_list(2, CAPS[0]), CAPS[0]);
    let mut f = after(2);
    let (_, job) = f.take(CAPS[0]);
    assert_eq!(f.commit(&word), Some(Origin::Typed));
    assert_eq!(f.layer.finish_repair_job(job.run()), None);
    f.undo();
    assert_eq!(f.commit(&word), Some(Origin::Typed), "the list was of an earlier revision");
}

/// One list is computed at a time. A second ask at its cap has the same job, and both commands get its answer, or its end;
/// an ask at another cap takes its place.
#[test]
fn an_ask_joins_the_list_that_runs_or_takes_its_place() {
    let mut f = after(2);
    let (first, job) = f.take(CAPS[0]);
    let second = f.ask(CAPS[0]);
    assert_eq!((second.job, &second.status), (first.job, &first.status), "the same job");
    assert_ne!(second.command, first.command);
    assert!(f.layer.take_repair_job().is_none(), "nothing more to compute");
    assert_eq!(f.layer.live_jobs().len(), 1);
    let answer = f.layer.finish_repair_job(job.run()).expect("the answer");
    assert!(matches!(answer.status, Status::Completed(_)));
    assert_eq!((f.receipt(&first).status, f.receipt(&second).status), (answer.status.clone(), answer.status));

    let (first, job) = f.take(CAPS[0]);
    let second = f.ask(CAPS[0]);
    let (third, next) = f.take(CAPS[1]);
    for ended in [&first, &second] {
        let by = CancelReason::Superseded(third.command.clone());
        assert_eq!(f.receipt(ended).status, Status::Cancelled(by));
    }
    assert_eq!(f.layer.live_jobs().iter().map(|job| job.id).collect::<Vec<_>>(), [running(&third)]);
    let mut looked = 0;
    let found = job.run_with(&mut |_, _| looked += 1);
    assert_eq!((looked, f.layer.finish_repair_job(found)), (0, None), "the first one ends before its first pair");
    let fourth = f.ask(CAPS[1]);
    f.call(JOB_STOP_ROW, json::object([("job", Value::Int(running(&third) as i64))]));
    for ended in [&third, &fourth] {
        assert_eq!(f.receipt(ended).status, Status::Cancelled(CancelReason::ByUser));
    }
    let (fifth, last) = f.take(CAPS[1]);
    let sixth = f.ask(CAPS[1]);
    f.undo();
    for ended in [&fifth, &sixth] {
        assert_eq!(f.receipt(ended).status, Status::Cancelled(CancelReason::ReplacedRevision));
    }
    assert_eq!([next, last].map(|job| f.layer.finish_repair_job(job.run())), [None, None]);
}

/// A result comes back to the layer that it was made for, even where another session has given the same number.
#[test]
fn a_list_of_another_session_changes_nothing() {
    let (mut old, mut new) = (after(2), after(2));
    let ((_, theirs), (sent, mine)) = (old.take(CAPS[0]), new.take(CAPS[0]));
    assert_eq!(theirs.id(), mine.id());
    assert_eq!(new.layer.finish_repair_job(theirs.run()), None);
    assert_eq!(new.receipt(&sent).status, Status::Running(mine.id()));
    assert_eq!(new.layer.repair_list(mine.id()), None);
}

/// The list has the exclusive lane against runs, as a preview that is computed has; the solver's own ask takes the place
/// of a run's.
#[test]
fn a_run_does_not_push_the_solvers_list_away() {
    let mut f = after(2);
    let tool = f.shell.invoke(&mut f.layer, "tool.repairs", json::object([])).unwrap();
    let run = f.layer.take_program_job().expect("the tool's job").run();
    assert!(tool.job.is_some());
    let (sent, job) = f.take(CAPS[0]);
    for (n, cap) in CAPS.into_iter().enumerate() {
        let args = list_args(&f, cap, 8);
        let receipt = f.from_run(&run, &format!("{run}/{n}"), REPAIR_LIST_ROW, args);
        assert_eq!(receipt.status.code(), Some(code::LANE_FULL), "{:?}", receipt.status);
    }
    assert_eq!(f.layer.finish_repair_job(job.run()), Some(f.receipt(&sent)));

    let args = list_args(&f, CAPS[0], 8);
    let theirs = f.from_run(&run, &format!("{run}/9"), REPAIR_LIST_ROW, args);
    let job = f.layer.take_repair_job().expect("the run's list");
    assert_eq!(f.layer.availability(REPAIR_LIST_ROW), Ok(()));
    let (mine, next) = f.take(CAPS[1]);
    assert_eq!(f.layer.finish_repair_job(job.run()), None);
    let ended = f.layer.kernel_outcome(&Caller::Runtime { run }, &theirs.command, &theirs.request);
    assert_eq!(ended.status, Status::Cancelled(CancelReason::Superseded(mine.command.clone())));
    assert!(f.layer.finish_repair_job(next.run()).is_some());
}

/// The list of the live jobs names the list with the pairs that it has looked at and all of them, once the kernel has
/// counted them.
#[test]
fn the_live_jobs_tell_how_far_the_list_is() {
    let mut f = after(2);
    let sent = f.ask(CAPS[0]);
    let told = |f: &Fixture| f.list_job().map(|job| (job.id, job.running, job.progress));
    assert_eq!(told(&f), Some((running(&sent), false, None)));
    let job = f.layer.take_repair_job().expect("a list");
    assert_eq!(told(&f), Some((running(&sent), true, None)), "nothing is counted yet");
    let mut steps = BTreeMap::new();
    let found = job.run_with(&mut |done, _| {
        steps.insert(done, told(&f));
    });
    let expected = (0..=PAIRS).map(|done| (done, Some((running(&sent), true, Some((done, PAIRS))))));
    assert_eq!(steps, expected.collect());
    f.layer.finish_repair_job(found);
    assert_eq!(told(&f), None);
}

/// No list starts without its row: not when Jumble comes on, a word is previewed or the lane's rows are asked about.
#[test]
fn only_the_row_starts_a_list() {
    let mut f = after(2);
    f.preview(&journal(3)[2..]);
    assert_eq!(f.layer.availability(REPAIR_LIST_ROW), Ok(()));
    f.undo();
    assert!(f.layer.take_repair_job().is_none());
    // An ask that is refused starts none either.
    let mut args = list_args(&f, CAPS[0], 8);
    if let Value::Object(fields) = &mut args {
        fields.remove("cap");
    }
    assert!(f.call(REPAIR_LIST_ROW, args).status.code().is_some());
    assert!(f.layer.take_repair_job().is_none());
    assert_eq!(f.list_job(), None);
}
