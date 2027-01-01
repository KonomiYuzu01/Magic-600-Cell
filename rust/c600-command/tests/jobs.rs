//! K2 P1, items 1 and 4: what a host reads of the layer to keep one route for commands and results. `job.stop` ends any
//! live job, not a playback's only; the list of the live jobs; where the two histories stand; and the commands an
//! unattended playback dispatched itself.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    code, CancelReason, CommandLayer, Direction, Fate, HeadlessFrames, Kind, MemoryRecorder, MemoryStore, Overlay,
    PreviewState, Receipt, Secret, Shell, Status, Table,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
/// A language-defined query row: its program job is the host's to run.
const TOOL: &str = "tool.m.go";
const STOP: &str = "job.stop";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| match Kernel::load(&repository().join("assets")) {
            Ok(kernel) => Arc::new(kernel),
            Err(error) => panic!("the model in assets/ does not load: {error}"),
        })
        .clone()
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

struct F {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

/// A session with one language row and no recorder, as the product host opens one before its services exist.
fn fixture() -> F {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let mut layer =
        CommandLayer::new(k, Table::h08(), Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_settle(Duration::ZERO);
    layer.set_program_capacity(4);
    let tool = Overlay { module: "m".into(), entry: "go".into() };
    layer.register_overlay(TOOL, Kind::Query, &[], tool).unwrap();
    F { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

impl F {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn started(&mut self, row: &str, args: Value) -> (Receipt, u64) {
        let receipt = self.press(row, args);
        let Status::Running(job) = receipt.status else { panic!("{row}: {:?}", receipt.status) };
        (receipt, job)
    }

    fn stop(&mut self, job: u64) -> Receipt {
        self.press(STOP, json::object([("job", Value::Int(job as i64))]))
    }

    fn now(&self, sent: &Receipt) -> Status {
        self.layer.outcome(&sent.command, &sent.request).expect("the shell sent it").status
    }

    fn commit(&mut self, moves: &[i64]) -> Receipt {
        let (_, id) = self.started("operation.preview", json::object([("draft", draft(moves))]));
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]))
    }

    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.press(row, json::object([("hint", hint.to_json())]))
    }
}

fn draft(moves: &[i64]) -> Value {
    json::object([("recipe", word(moves))])
}

/// Item 4: a program job stops whether it still waits or the host runs it already. Its receipt is `cancelled(by_user)`,
/// a late report of the stopped run publishes nothing, a stopped job is no longer live, and the other job goes on. No
/// recorder is installed: only a playback needs one.
#[test]
fn job_stop_ends_a_waiting_and_a_running_program_job() {
    let mut f = fixture();
    let (first, one) = f.started(TOOL, json::object([]));
    let (second, two) = f.started(TOOL, json::object([]));
    let (third, three) = f.started(TOOL, json::object([]));
    assert_eq!(f.layer.take_program_job().map(|taken| taken.job), Some(one));

    let stopped = f.stop(one);
    assert!(matches!(stopped.status, Status::Completed(_)), "the running job stops: {:?}", stopped.status);
    assert_eq!(f.now(&first), Status::Cancelled(CancelReason::ByUser));
    assert_eq!(f.layer.finish_program_job(one, Ok(Value::Int(1))), None, "a late report publishes nothing");
    assert_eq!(f.now(&first), Status::Cancelled(CancelReason::ByUser), "and changes no receipt");

    let stopped = f.stop(two);
    assert!(matches!(stopped.status, Status::Completed(_)), "the waiting job stops: {:?}", stopped.status);
    assert_eq!(f.now(&second), Status::Cancelled(CancelReason::ByUser));
    assert_eq!(f.stop(two).status.code(), Some(code::JOB_NOT_LIVE), "it is live no longer");

    assert_eq!(f.layer.take_program_job().map(|taken| taken.job), Some(three), "the stopped job never runs");
    assert!(matches!(f.layer.finish_program_job(three, Ok(Value::Null)).unwrap().status, Status::Completed(_)));
    assert!(matches!(f.now(&third), Status::Completed(_)));
}

/// Item 4: a preview that is not built yet stops as its own cancel stops it, and the state and both histories stay.
#[test]
fn job_stop_ends_a_waiting_preview() {
    let mut f = fixture();
    let (sent, id) = f.started("operation.preview", json::object([("draft", draft(&[1]))]));
    let revision = f.layer.revision().clone();
    assert!(matches!(f.stop(id).status, Status::Completed(_)));
    assert_eq!(f.now(&sent), Status::Cancelled(CancelReason::ByUser));
    assert_eq!(f.layer.preview_state(id), Some(PreviewState::Cancelled));
    assert_eq!(f.layer.run_jobs(), 0, "nothing is left to build");
    assert_eq!(*f.layer.revision(), revision);
}

/// `job.stop` is offered while a job is live, and its refusal says otherwise that there is nothing to stop, with or
/// without a recorder (F05 of the stage 3 player).
#[test]
fn job_stop_is_available_while_a_job_is_live() {
    for recorder in [false, true] {
        let mut f = fixture();
        if recorder {
            f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
        }
        assert_eq!(f.layer.availability(STOP).unwrap_err().code, code::JOB_NOT_LIVE);
        assert_eq!(f.stop(1).status.code(), Some(code::JOB_NOT_LIVE));
        let (_, job) = f.started(TOOL, json::object([]));
        assert_eq!(f.layer.availability(STOP), Ok(()));
        assert_eq!(f.stop(job + 1).status.code(), Some(code::JOB_NOT_LIVE), "another job is live");
        assert!(matches!(f.stop(job).status, Status::Completed(_)));
        assert_eq!(f.layer.availability(STOP).unwrap_err().code, code::JOB_NOT_LIVE);
    }
}

/// Read-only recovery keeps the queries, so a solver can stop them: the stop ends the job and writes nothing. What writes
/// the solve stays refused.
#[test]
fn job_stop_works_in_read_only_recovery() {
    let mut f = fixture();
    let (first, one) = f.started(TOOL, json::object([]));
    let (second, two) = f.started(TOOL, json::object([]));
    assert_eq!(f.layer.take_program_job().map(|taken| taken.job), Some(one));
    f.layer.store_mut().inject.push_back(Fate::Unknown);
    assert_eq!(f.commit(&[1]).status, Status::UnknownOutcome);
    assert!(f.layer.recovery().is_some());
    let (written, state) = (f.layer.store().log.len(), f.layer.snapshot().digest().to_owned());

    for (job, sent) in [(one, &first), (two, &second)] {
        assert_eq!(f.layer.availability(STOP), Ok(()));
        let stopped = f.stop(job);
        assert!(matches!(stopped.status, Status::Completed(_)), "{:?}", stopped.status);
        assert_eq!(f.now(sent), Status::Cancelled(CancelReason::ByUser));
    }
    assert!(f.layer.live_jobs().is_empty() && f.layer.take_program_job().is_none());
    assert_eq!(f.layer.finish_program_job(one, Ok(Value::Int(1))), None, "a late report publishes nothing");
    assert_eq!(f.layer.availability(STOP).unwrap_err().code, code::JOB_NOT_LIVE);
    assert_eq!(f.stop(one).status.code(), Some(code::JOB_NOT_LIVE));
    assert_eq!((f.layer.store().log.len(), f.layer.snapshot().digest()), (written, state.as_str()));
    assert_eq!(f.layer.availability("session.undo").unwrap_err().code, code::READ_ONLY_RECOVERY);
}

/// Item 4: the live jobs with their command, request, row and state, oldest first, and none once they ended.
#[test]
fn the_live_jobs_are_listed_with_their_commands() {
    let mut f = fixture();
    assert!(f.layer.live_jobs().is_empty());
    let (tool, one) = f.started(TOOL, json::object([]));
    let (preview, two) = f.started("operation.preview", json::object([("draft", draft(&[1]))]));
    f.layer.take_program_job().expect("the tool's job");
    let live = f.layer.live_jobs();
    let named: Vec<_> = live.iter().map(|job| (job.id, job.row.as_str(), job.running)).collect();
    assert_eq!(named, [(one, TOOL, true), (two, "operation.preview", false)]);
    for (job, sent) in live.iter().zip([&tool, &preview]) {
        assert_eq!((&job.command, &job.request), (&sent.command, &sent.request));
    }
    f.layer.run_jobs();
    f.layer.finish_program_job(one, Ok(Value::Null));
    assert!(f.layer.live_jobs().is_empty());
}

/// Items 1 and 3: where the move history stands after a commit, an undo, a redo and a new commit that ends the redo. A
/// protection change moves no history and leaves the turns' redo (ADR-D01.14). The other two stay where they were, and a
/// refusal moves none.
#[test]
fn the_histories_place_follows_every_step() {
    let mut f = fixture();
    let place = |f: &F| {
        let place = f.layer.position();
        assert_eq!((place.layout.undo, place.layout.redo), (0, 0));
        assert_eq!(place.revision, *f.layer.revision());
        let hint = |direction| f.layer.undo_hint(direction).map(|hint| hint.target);
        assert_eq!(place.moves.undo_target, hint(Direction::Undo));
        assert_eq!(place.moves.redo_target, hint(Direction::Redo));
        assert_eq!(f.layer.desk_hint(Direction::Undo), None);
        assert_eq!((place.desk.undo, place.desk.redo), (0, 0));
        (place.moves.undo, place.moves.redo, place.order)
    };
    assert_eq!(place(&f), (0, 0, 0));
    f.commit(&[1]);
    f.commit(&[2]);
    assert_eq!(place(&f), (2, 0, 2));
    f.step(Direction::Undo);
    assert_eq!(place(&f), (1, 1, 3), "an undo is an action of its own");
    f.step(Direction::Redo);
    assert_eq!(place(&f), (2, 0, 4));
    f.step(Direction::Undo);
    let mut stale = f.layer.undo_hint(Direction::Undo).expect("a target");
    stale.order -= 1;
    let refused = f.press("session.undo", json::object([("hint", stale.to_json())]));
    assert_eq!(refused.status.code(), Some(code::UNDO_SUPERSEDED));
    assert_eq!(place(&f), (1, 1, 5), "a refusal moves nothing");
    f.commit(&[3]);
    assert_eq!(place(&f), (2, 0, 6), "a new commit ends the redo");
    f.step(Direction::Undo);
    f.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    assert_eq!(place(&f), (1, 1, 8), "a protection change is a step of no history and leaves the redo of the turns");
}
