//! K2, the scramble of a jumbled solve (`jumble.scramble`): each test targets one "What must never happen" invariant.
//!
//! What must never happen to the reset of such a solve: it takes minutes, or its entry holds another turn than the pinned
//! menu's; one that is refused, by a lock or because no entry holds its way, stops the time or changes anything else.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    code, CancelReason, CommandLayer, Direction, Error, HeadlessFrames, MemoryRecorder, MemoryStore, Provenance,
    Receipt, Secret, Shell, Status, Table, TransactionKind, JUMBLE_ON_ROW, JUMBLE_SCRAMBLE_ROW, JUMBLE_TWIST_ROW,
    JUMBLE_WORD_ROW, PARTIAL_UNDO_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW,
};
use c600_jumble::codes::{MENU_WORD_NEEDS_JUMBLE_ON, PIECE_WOULD_MOVE};
use c600_jumble::rotation;
use c600_jumble::state::{State, Status as TurnStatus};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::completion::moments::SolveStart;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::Kernel;

const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
const GENERATOR: &str = "c600-jumble-scramble-10000-1";

fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let context = Arc::new(Context::load(&repo.join("assets")).unwrap());
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&repo.join("assets")).unwrap()), context, menu)
    })
}

fn secret() -> Secret {
    Secret::fixed([11; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn jscramble_args(seed: Value, length: Value) -> Value {
    json::object([("seed", seed), ("length", length)])
}

fn draft_ref() -> Value {
    json::object([("record", text("jumble/scramble"))])
}

fn jumble_origin(seed: i64, length: i64) -> Value {
    json::object([
        ("kind", text("scramble")),
        ("generator", text(GENERATOR)),
        ("lattice_length", Value::Int(10_000)),
        ("length", Value::Int(length)),
        ("seed", Value::Int(seed)),
    ])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn equip(mut layer: CommandLayer) -> Fixture {
    layer.set_provenance(Box::new(Reader));
    layer.set_settle(Duration::ZERO);
    Fixture { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
}

fn fixture(jumble_on: bool) -> Fixture {
    let (kernel, context, menu) = model();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let store = MemoryStore::default();
    let mut layer = CommandLayer::new(kernel.clone(), table, secret(), store, "jsolve", start, protected);
    layer.pin_menu(context.clone(), Menu::from_record(context, menu).unwrap()).unwrap();
    let mut f = equip(layer);
    let open = f.call("session.new", json::object([("session", text("jsolve")), ("confirm", Value::Bool(true))]));
    assert!(matches!(open.status, Status::Completed(_)), "{open:?}");
    if jumble_on {
        let rev = f.layer.revision().to_json();
        let on = f.call(JUMBLE_ON_ROW, json::object([("revision", rev)]));
        assert!(matches!(on.status, Status::Committed(_)), "{on:?}");
    }
    f
}

fn reopen(store: MemoryStore) -> CommandLayer {
    let (kernel, context, menu) = model();
    let table = Table::h08().with_drafts();
    let menu = Menu::from_record(context, menu).unwrap();
    CommandLayer::open_with_menu(kernel.clone(), table, secret(), store, context.clone(), menu).unwrap()
}

fn twist_args(cap: u32, item: u64, revision: Value) -> Value {
    let pin = MenuPin { set: SET.into(), order: ORDER.into() };
    let binding =
        Binding { request: menu_request(SET, ORDER, item), cap, operation: Operation::MenuDirect, menu: Some(pin) };
    let Value::Object(mut letter) = binding.to_json() else { panic!("binding") };
    let cap = letter.remove("cap").unwrap();
    json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", revision)])
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    #[track_caller]
    fn stage_sync(&mut self, seed: Value, length: Value) -> (u64, Receipt) {
        let r = self.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(seed, length));
        let Status::Running(job) = r.status else { panic!("expected running: {r:?}") };
        self.layer.run_jobs();
        let ended = self.layer.outcome(&r.command, &r.request).expect("outcome");
        (job, ended)
    }

    #[track_caller]
    fn preview_scramble(&mut self) -> u64 {
        let r = self.call("operation.preview", json::object([("draft", draft_ref())]));
        let Status::Running(id) = r.status else { panic!("expected running preview: {r:?}") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        id
    }

    #[track_caller]
    fn commit_scramble(&mut self, preview_id: u64) -> Receipt {
        let commit_args = self.layer.word_preview().expect("word preview").commit_args();
        assert_eq!(commit_args.get("preview"), Some(&Value::Int(preview_id as i64)));
        self.call(JUMBLE_WORD_ROW, commit_args)
    }

    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("hint");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.call(row, json::object([("hint", hint.to_json())]))
    }
}

fn contains_letter_leak(value: &Value) -> bool {
    let text = value.canonical();
    text.contains("c600-rot-1|") || text.contains("\"matrix\"") || text.contains("\"rotations\"")
}

/// Invariant 1: The puzzle never changes before the solver's own commit; the scramble never counts as the solver's
/// turns, ends a solve, or earns a moment.
#[test]
fn inv1_puzzle_unchanged_before_commit_and_no_turn_or_moment() {
    let mut f = fixture(true);
    let before_digest = f.layer.revision().digest.clone();
    let before_state = f.layer.revision().state;
    let before_solve = f.layer.completion().solve;

    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    let rec = f.call(RECORDING_START_ROW, json::object([("name", text("rec"))]));
    assert!(matches!(rec.status, Status::Completed(_)));

    let (_job, staged) = f.stage_sync(Value::Int(7), Value::Int(5));
    assert!(matches!(staged.status, Status::Completed(_)), "{staged:?}");
    assert_eq!(f.layer.revision().digest, before_digest, "staging must not change puzzle");
    assert_eq!(f.layer.revision().state, before_state, "staging must not advance state revision");
    assert_eq!(f.layer.completion().solve, before_solve, "staging must not begin a solve");
    assert!(f.layer.position().moments.is_empty());

    let preview_id = f.preview_scramble();
    assert_eq!(f.layer.revision().digest, before_digest, "preview must not change puzzle");
    assert_eq!(f.layer.revision().state, before_state, "preview must not advance state revision");
    assert_eq!(f.layer.completion().solve, before_solve);

    let committed = f.commit_scramble(preview_id);
    assert!(matches!(committed.status, Status::Committed(_)), "{committed:?}");
    assert_ne!(f.layer.revision().digest, before_digest, "commit moves the puzzle");
    assert_eq!(f.layer.revision().state, before_state + 1);
    let completion = f.layer.completion();
    assert_eq!(completion.solve, f.layer.position().order, "commit begins a new solve");
    assert_eq!(completion.start, SolveStart::Mixed);
    assert!(completion.moments.is_empty() && f.layer.position().moments.is_empty(), "scramble earns no moment");
    assert!(completion.facts.as_ref().unwrap().left > 100_000);

    // A solver turn is recorded, while scramble staging, preview and commit are left out of recordings.
    let rev = f.layer.revision().to_json();
    let _ = f.call(JUMBLE_TWIST_ROW, twist_args(0, 1, rev));
    let stop = f.call(RECORDING_STOP_ROW, json::object([("recording", text("rec"))]));
    assert!(matches!(stop.status, Status::Completed(_)));
    let steps = f.layer.recording("rec").map_or_else(Vec::new, |recording| recording.steps);
    let rows: Vec<&str> = steps.iter().map(|s| s.row.as_str()).collect();
    assert!(!rows.contains(&JUMBLE_SCRAMBLE_ROW), "scramble staging recorded: {rows:?}");
    assert!(!rows.contains(&"operation.preview"), "scramble preview recorded: {rows:?}");
    assert!(!rows.contains(&JUMBLE_WORD_ROW), "scramble commit recorded: {rows:?}");

    // Undo restores prior solve and poses; redo restores mixed solve.
    let _ = f.step(Direction::Undo); // undo solver turn if it landed
    if f.layer.revision().digest != before_digest {
        let u = f.step(Direction::Undo);
        assert!(matches!(u.status, Status::Committed(_)));
    }
    assert_eq!(f.layer.revision().digest, before_digest);
    assert_eq!(f.layer.completion().solve, before_solve);
    assert!(f.layer.position().moments.is_empty());
    let r = f.step(Direction::Redo);
    assert!(matches!(r.status, Status::Committed(_)));
    assert_eq!(f.layer.completion().start, SolveStart::Mixed);
    assert!(f.layer.position().moments.is_empty());
}

/// Invariant 2: No reading, history row, export, receipt, log or error shows letters of the scramble; after undo,
/// redo and restart it stays hidden and whole, and a part is never undone.
#[test]
fn inv2_word_stays_hidden_and_whole_across_undo_redo_and_restart() {
    let mut f = fixture(true);
    let (job, staged) = f.stage_sync(Value::Int(42), Value::Int(6));
    assert!(matches!(staged.status, Status::Completed(_)), "{staged:?}");

    // Workspace record and job result carry metadata only, zero letters.
    let rec = f.layer.record("jumble/scramble").expect("staged record");
    assert!(!contains_letter_leak(&rec.payload), "workspace record leaked letters: {:?}", rec.payload);
    let result = f.layer.jumble_scramble_result(job).expect("scramble result");
    assert!(!contains_letter_leak(result), "job result leaked letters: {result:?}");
    assert_eq!(result.get("scramble").and_then(|s| s.get("generator")), Some(&text(GENERATOR)));
    assert_eq!(result.get("scramble").and_then(|s| s.get("lattice_length")), Some(&Value::Int(10_000)));
    assert_eq!(result.get("scramble").and_then(|s| s.get("length")), Some(&Value::Int(6)));
    assert_eq!(result.get("scramble").and_then(|s| s.get("seed")), Some(&Value::Int(42)));

    // Preview summary, effect, commit_args, and prefix access expose no letters.
    let preview_id = f.preview_scramble();
    let wp = f.layer.word_preview().expect("word preview");
    let summary = wp.summary();
    assert_eq!(summary.get("letters"), Some(&Value::Null), "preview summary leaked letters");
    assert!(!contains_letter_leak(&summary), "summary leaked letters: {summary:?}");
    assert!(!contains_letter_leak(&wp.effect_json()), "effect leaked letters");
    assert!(!contains_letter_leak(&wp.commit_args()), "commit_args leaked letters");
    assert_eq!(summary.get("origin"), Some(&jumble_origin(42, 6)));
    assert_eq!(summary.get("steps"), Some(&Value::Int(10_006)));
    assert!(wp.prefix(&model().1, 1).is_err(), "hidden preview must refuse prefix inspection");
    assert!(wp.prefix(&model().1, 10_005).is_err(), "hidden preview must refuse prefix inspection");

    // Partial preview of a scramble is refused.
    let part = json::object([("preview", Value::Int(preview_id as i64)), ("first", Value::Int(3))]);
    let part_r = f.call("operation.preview", json::object([("draft", json::object([("part", part)]))]));
    assert_eq!(part_r.status.code(), Some(code::ARGUMENT_FORM));

    // Commit and inspect history, history_action, receipts, and after undo/redo/restart (with and without notes).
    let committed = f.commit_scramble(preview_id);
    assert!(matches!(committed.status, Status::Committed(_)), "{committed:?}");
    let commit_order = f.layer.position().order;

    let check_hidden = |layer: &mut CommandLayer, tag: &str| {
        let req = json::object([
            ("history", text("moves")),
            ("limit", Value::Int(50)),
            ("before", Value::Null),
            ("at", Value::Null),
        ]);
        let page = layer.history_page(&req).unwrap();
        assert!(!contains_letter_leak(&page), "{tag}: history page leaked letters");
        let entries = page.get("entries").and_then(Value::as_array).unwrap();
        let entry = entries.iter().find(|e| e.get("entry") == Some(&Value::Int(commit_order as i64))).unwrap();
        assert_eq!(entry.get("origin"), Some(&jumble_origin(42, 6)), "{tag}: origin");
        assert_eq!(entry.get("letters"), Some(&Value::Int(10_006)), "{tag}: total length");
        for action in ["copy", "preview", "partial"] {
            let act = layer
                .history_action(&json::object([
                    ("history", text("moves")),
                    ("at", page.get("reading").unwrap().clone()),
                    ("entry", Value::Int(commit_order as i64)),
                    ("action", text(action)),
                ]))
                .unwrap();
            assert!(act.get("unavailable").is_some(), "{tag}: {action} should be unavailable: {act:?}");
            assert!(!contains_letter_leak(&act), "{tag}: {action} leaked letters");
        }
        assert!(layer.availability(PARTIAL_UNDO_ROW).is_err(), "{tag}: partial undo must be refused");
    };

    check_hidden(&mut f.layer, "committed");
    let before = f.layer.revision().digest.clone();
    assert!(matches!(f.step(Direction::Undo).status, Status::Committed(_)));
    assert_ne!(f.layer.revision().digest, before);
    check_hidden(&mut f.layer, "undone");
    assert!(matches!(f.step(Direction::Redo).status, Status::Committed(_)));
    assert_eq!(f.layer.revision().digest, before);
    check_hidden(&mut f.layer, "redone");

    let mut store = f.layer.store().clone();
    let mut reopened = reopen(store.clone());
    assert_eq!(reopened.recovery(), None);
    check_hidden(&mut reopened, "reopened");
    store.notes.clear();
    let mut bare = reopen(store);
    assert_eq!(bare.recovery(), None);
    check_hidden(&mut bare, "reopened without notes");
}

/// Invariant 3: Every step is legal at its place on the exact state before it; a blocked draw leaves no trace.
#[test]
fn inv3_every_step_legal_and_blocked_draw_leaves_no_trace() {
    let mut f = fixture(true);
    let (_job, staged) = f.stage_sync(Value::Int(19), Value::Int(12));
    assert!(matches!(staged.status, Status::Completed(_)), "{staged:?}");
    let preview_id = f.preview_scramble();
    let committed = f.commit_scramble(preview_id);
    assert!(matches!(committed.status, Status::Committed(_)), "{committed:?}");

    // Independently replay every recorded rotation from solved poses and verify every single step is Admissible.
    let (ctx, menu_json) = (&model().1, &model().2);
    let menu = Arc::new(Menu::from_record(ctx, menu_json).unwrap());
    let tx = f.layer.store().log.last().unwrap();
    assert_eq!(tx.kind, TransactionKind::JumbleWord);
    assert_eq!(tx.rotations.len(), 10_012);
    let mut state = State::new(Some(menu.clone()));
    let mut blocked_probe_seen = false;
    for (i, rec) in tx.rotations.iter().enumerate() {
        let twist = rotation::replay(ctx, rec).expect("valid recorded twist");
        assert!(menu.contains(ctx, &twist), "step {i} off menu");
        let outcome = state.apply(ctx, &twist, None, &[]).unwrap();
        assert_eq!(outcome.status, TurnStatus::Admissible, "step {i} was not legal at its place");
        if i >= 10_000 && !blocked_probe_seen {
            // Probe a blocked cap on this off-lattice state and verify state digest is untouched.
            let snap = state.digest(ctx);
            for cap in 0..600 {
                let probe = menu.item_at(ctx, cap, 1).unwrap();
                let mut check = state.clone();
                let res = check.apply(ctx, &probe, None, &[]).unwrap();
                if res.status == TurnStatus::Blocked {
                    assert_eq!(check.digest(ctx), snap, "blocked draw left a trace in state");
                    blocked_probe_seen = true;
                    break;
                }
            }
        }
    }
    assert!(blocked_probe_seen, "expected at least one off-lattice state with a blocked cap");
    assert_eq!(state.digest(ctx), tx.post);
}

/// Invariant 4: Retries per step are bounded; at the bound the whole scramble is refused in words, never shorter.
#[test]
fn inv4_bounded_retries_refuse_whole_scramble_in_words() {
    let mut f = fixture(true);
    // Move off the lattice first so there exist blocked caps, then set retry bound to 0 so any blocked draw hits it.
    let rev = f.layer.revision().to_json();
    let t = f.call(JUMBLE_TWIST_ROW, twist_args(0, 12, rev));
    assert!(matches!(t.status, Status::Committed(_)), "{t:?}");
    let before_digest = f.layer.revision().digest.clone();
    let before_log = f.layer.store().log.len();

    // Retry bound 0 means even the first blocked draw fails the whole scramble (never producing a shorter word).
    f.layer.fault_jumble_scramble_retry_bound(0);
    // Run with 50 jumble steps; starting off-lattice guarantees hitting a blocked cap quickly.
    let mut failed = None;
    for seed in 0..20i64 {
        let (_job, ended) = f.stage_sync(Value::Int(seed), Value::Int(50));
        if let Status::Failed(err) = ended.status {
            failed = Some(err);
            break;
        }
        // If this seed happened to avoid blocked caps, undo staging and try next seed.
        let _ = f.step(Direction::Undo);
    }
    let err = failed.expect("expected a blocked draw to hit retry bound 0");
    assert!(!err.detail.is_empty() && err.detail.contains("bound"), "refusal in words: {err:?}");
    assert!(f.layer.staged_jumble_scramble().is_none(), "no shorter scramble may be staged");
    assert_eq!(f.layer.revision().digest, before_digest);
    // No scramble record written for the failed run.
    let last_row = f.layer.store().log.last().map(|t| t.row.as_str());
    assert_ne!(last_row, Some(JUMBLE_SCRAMBLE_ROW));
    let _ = before_log;
}

/// Invariant 5: Stop is heard within one step; two scrambles never run at once; late answer for moved-on solve drops.
#[test]
fn inv5_stop_within_one_step_no_two_at_once_and_late_answer_dropped() {
    let mut f = fixture(true);
    let r1 = f.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(3), Value::Int(5)));
    let Status::Running(job1) = r1.status else { panic!("{r1:?}") };

    // A second jumble.scramble while the first is queued/running is refused.
    let r2 = f.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(4), Value::Int(5)));
    assert_eq!(r2.status.code(), Some(code::LANE_FULL), "two scrambles must never run at once: {r2:?}");

    // Take job1 to a worker, stop it via job.stop after 3 steps, and verify worker halts within 1 step.
    let worker_job = f.layer.take_jumble_scramble_job().expect("handed out job");
    assert_eq!(worker_job.id(), job1);
    let r3 = f.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(5), Value::Int(5)));
    assert_eq!(r3.status.code(), Some(code::LANE_FULL), "two scrambles must never run at once while running");

    let stop_r = f.call("job.stop", json::object([("job", Value::Int(job1 as i64))]));
    assert!(matches!(stop_r.status, Status::Completed(_)), "{stop_r:?}");
    assert_eq!(
        f.layer.outcome(&r1.command, &r1.request).unwrap().status,
        Status::Cancelled(CancelReason::ByUser),
        "stopped scramble receipt"
    );
    let mut steps_seen = 0u64;
    let built = worker_job.run_with(&mut |_, _| steps_seen += 1);
    assert!(built.abandoned());
    assert!(steps_seen <= 1, "stop must be heard within one step, saw {steps_seen}");
    assert!(f.layer.finish_jumble_scramble_job(built).is_none(), "stopped result must be dropped");
    assert!(f.layer.staged_jumble_scramble().is_none());

    // Late answer after the solve moved on is discarded.
    let r4 = f.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(8), Value::Int(3)));
    let Status::Running(job4) = r4.status else { panic!("{r4:?}") };
    let worker_job4 = f.layer.take_jumble_scramble_job().expect("handed out job4");
    assert_eq!(worker_job4.id(), job4);
    let built4 = worker_job4.run();
    // Move the solve on with a live twist before finish_jumble_scramble_job arrives.
    let rev = f.layer.revision().to_json();
    let moved = f.call(JUMBLE_TWIST_ROW, twist_args(0, 1, rev));
    assert!(matches!(moved.status, Status::Committed(_)), "{moved:?}");
    let after_move = f.layer.revision().clone();
    assert!(f.layer.finish_jumble_scramble_job(built4).is_none(), "late answer must be discarded");
    assert_eq!(f.layer.revision(), &after_move);
    assert!(f.layer.staged_jumble_scramble().is_none());
}

/// Invariant 6: Same seed, lengths, menu and generator always give the exact same word and digest; bad args refused.
#[test]
fn inv6_deterministic_across_runs_and_same_seed() {
    let run_once = |seed: i64, length: i64| {
        let mut f = fixture(true);
        let (_job, staged) = f.stage_sync(Value::Int(seed), Value::Int(length));
        assert!(matches!(staged.status, Status::Completed(_)), "{staged:?}");
        let p = f.preview_scramble();
        let c = f.commit_scramble(p);
        assert!(matches!(c.status, Status::Committed(_)), "{c:?}");
        let tx = f.layer.store().log.last().unwrap().clone();
        (tx.literal, tx.post, tx.rotations.len())
    };
    let a = run_once(12345, 8);
    let b = run_once(12345, 8);
    assert_eq!(a, b, "same seed and length must produce identical literal and post");
    assert_eq!(a.2, 10_008);
    let c = run_once(12346, 8);
    assert_ne!(a.0, c.0, "different seed produces a different scramble");

    // Default arguments (null seed -> 32 random bits, null length -> 1_000) and invalid arguments refused.
    let mut f = fixture(true);
    for bad in [
        jscramble_args(Value::Int(-1), Value::Int(5)),
        jscramble_args(text("1"), Value::Int(5)),
        jscramble_args(Value::Int(1), Value::Int(0)),
        jscramble_args(Value::Int(1), Value::Int(-1)),
        jscramble_args(Value::Int(1), Value::Int(10_001)),
        jscramble_args(Value::Int(1), text("10")),
        json::object([("policy", text("uniform"))]),
    ] {
        let r = f.call(JUMBLE_SCRAMBLE_ROW, bad.clone());
        assert_eq!(r.status.code(), Some(code::ARGUMENT_FORM), "expected argument_form for {bad:?}: {r:?}");
    }
    let mut seeds = BTreeSet::new();
    for _ in 0..2 {
        let (job, ended) = f.stage_sync(Value::Null, Value::Int(2));
        assert!(matches!(ended.status, Status::Completed(_)), "{ended:?}");
        let res = f.layer.jumble_scramble_result(job).unwrap();
        let seed = res.get("scramble").unwrap().get("seed").and_then(Value::as_i64).unwrap();
        assert!((0..1 << 32).contains(&seed), "{seed}");
        seeds.insert(seed);
        // The staged scramble is a record, so its undo is the desk's.
        let hint = f.layer.desk_hint(Direction::Undo).expect("the staged scramble");
        let undone = f.call("desk.undo", json::object([("hint", hint.to_json())]));
        assert!(matches!(undone.status, Status::Committed(_)), "{undone:?}");
    }
    assert_eq!(seeds.len(), 2, "random seeds differ");
}

/// Invariant 7: Non-empty draft is never replaced; locked orbit is never crossed (Net and Strict); Jumble off refuses
/// in words and does nothing.
#[test]
fn inv7_nonempty_draft_locked_orbit_and_jumble_off_refused() {
    // 1. With Jumble off: refuses in words, changes nothing, availability refuses.
    let mut off = fixture(false);
    let before = (off.layer.store().log.len(), off.layer.revision().clone());
    assert_eq!(off.layer.availability(JUMBLE_SCRAMBLE_ROW).unwrap_err().code, MENU_WORD_NEEDS_JUMBLE_ON);
    let refused = off.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(1), Value::Int(5)));
    assert_eq!(refused.status.code(), Some(MENU_WORD_NEEDS_JUMBLE_ON), "{refused:?}");
    let Status::Refused(err) = &refused.status else { panic!("{refused:?}") };
    assert!(err.detail.contains("Jumble on"), "refusal in words: {err:?}");
    assert_eq!((off.layer.store().log.len(), off.layer.revision().clone()), before);

    // 2. Non-empty retained draft (written before jumble.on) blocks jumble.scramble and is never replaced.
    let edit = json::object([
        ("phase", text("Core")),
        (
            "word",
            json::object([(
                "recipe",
                Value::Array(vec![json::object([
                    ("kind", text("word")),
                    ("moves", Value::Array(vec![Value::Int(5)])),
                ])]),
            )]),
        ),
    ]);
    assert!(matches!(off.call("operation.phase.edit", edit).status, Status::Completed(_)));
    let rev = off.layer.revision().to_json();
    assert!(matches!(off.call(JUMBLE_ON_ROW, json::object([("revision", rev)])).status, Status::Committed(_)));
    let r = off.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(1), Value::Int(5)));
    assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "non-empty retained draft must refuse: {r:?}");
    assert!(!off.layer.draft_phases()[1].parts.is_empty(), "retained draft must not be replaced");

    // 3. Already-staged jumble scramble is never replaced by a second jumble.scramble.
    let mut f = fixture(true);
    let (_job, staged) = f.stage_sync(Value::Int(1), Value::Int(4));
    assert!(matches!(staged.status, Status::Completed(_)));
    let first_meta = f.layer.staged_jumble_scramble().unwrap();
    let second = f.call(JUMBLE_SCRAMBLE_ROW, jscramble_args(Value::Int(2), Value::Int(4)));
    assert_eq!(
        second.status.code(),
        Some(code::NAMED_OBJECT_INVALID),
        "staged scramble must not be replaced: {second:?}"
    );
    assert_eq!(f.layer.staged_jumble_scramble(), Some(first_meta));

    // 4. Locked orbit is never crossed under Net or Strict protection.
    for policy in ["net", "strict"] {
        let mut f = fixture(true);
        if policy == "strict" {
            let p = f.call(
                "protection.policy.set",
                json::object([("policy", text("strict")), ("confirm", Value::Bool(true))]),
            );
            assert!(matches!(p.status, Status::Completed(_)));
        }
        let lock = f.call("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
        assert!(matches!(lock.status, Status::Completed(_)));
        let before_digest = f.layer.revision().digest.clone();
        let (_job, staged) = f.stage_sync(Value::Int(7), Value::Int(4));
        assert!(matches!(staged.status, Status::Completed(_)));
        let preview_id = f.preview_scramble();
        let wp = f.layer.word_preview().unwrap();
        let summary = wp.summary();
        assert_eq!(summary.get("verdict"), Some(&text("moves")), "{policy}: verdict must be moves");
        assert_eq!(summary.get("commit_args"), Some(&Value::Null), "{policy}: commit_args must be null");
        // Even forging commit_args directly must be refused with PIECE_WOULD_MOVE and move nothing.
        let forged = json::object([
            ("letters", json::object([("scramble", text("jumble/scramble"))])),
            ("revision", f.layer.revision().to_json()),
            ("post", text(&wp.post)),
            ("orbits", Value::Array(vec![Value::Int(0)])),
            ("preview", Value::Int(preview_id as i64)),
        ]);
        let refused = f.call(JUMBLE_WORD_ROW, forged);
        assert_eq!(refused.status.code(), Some(PIECE_WOULD_MOVE), "{policy}: {refused:?}");
        assert_eq!(f.layer.revision().digest, before_digest, "{policy}: locked orbit must not move");
    }
}

/// The kept time: a jumbled scramble begins a solve, so the running time stops before it and stays with the solve that
/// ended; its undo gives that solve and its time back.
#[test]
fn a_jumbled_scramble_ends_the_running_time() {
    /// No store here keeps the running time alive, and a busy machine may take over the minute that ends it.
    struct Still;
    impl c600_command::Clock for Still {
        fn now(&self) -> Duration {
            Duration::ZERO
        }
    }
    let mut f = fixture(true);
    f.layer.set_clock(Box::new(Still));
    let before = f.layer.completion().solve;
    let started = f.call("session.timer.start", json::object([]));
    assert_eq!(started.status.code(), None, "{:?}", started.status);
    assert_eq!(f.layer.solve_time().get("running"), Some(&Value::Bool(true)));
    f.stage_sync(Value::Int(3), Value::Int(2));
    let preview = f.preview_scramble();
    let Value::Object(mut wrong) = f.layer.word_preview().unwrap().commit_args() else { panic!("arguments") };
    wrong.insert("post".into(), Value::String(f.layer.revision().digest.clone()));
    let refused = f.call(JUMBLE_WORD_ROW, Value::Object(wrong));
    assert_eq!(refused.status.code(), Some(code::STATE_HASH_MISMATCH), "{:?}", refused.status);
    assert_eq!(f.layer.solve_time().get("running"), Some(&Value::Bool(true)), "a refused commit stops no time");
    let committed = f.commit_scramble(preview);
    assert!(matches!(committed.status, Status::Committed(_)), "{:?}", committed.status);
    assert_ne!(f.layer.completion().solve, before, "the scramble begins a solve");
    let time = f.layer.solve_time();
    assert_eq!((time.get("running"), time.get("seconds")), (Some(&Value::Bool(false)), Some(&Value::Int(0))));
    let undone = f.step(Direction::Undo);
    assert_eq!(undone.status.code(), None, "{:?}", undone.status);
    assert_eq!(f.layer.completion().solve, before);
    assert_eq!(f.layer.solve_time().get("running"), Some(&Value::Bool(false)));
}

/// Once committed, a staged scramble is used up: the same state may come back, by a reset or because the solver finished
/// the puzzle, and the next scramble is a new one. Undoing the commit gives the staged one back.
#[test]
fn a_committed_scramble_is_no_longer_staged() {
    let mut f = fixture(true);
    let first = |f: &mut Fixture, seed: i64| {
        let (_, staged) = f.stage_sync(Value::Int(seed), Value::Int(2));
        assert_eq!(staged.status.code(), None, "{:?}", staged.status);
        let preview = f.preview_scramble();
        assert!(f.layer.word_preview().is_some_and(|word| word.derived()));
        let committed = f.commit_scramble(preview);
        assert!(matches!(committed.status, Status::Committed(_)), "{:?}", committed.status);
        f.layer.revision().digest.clone()
    };
    let one = first(&mut f, 3);
    let session = Value::String(f.layer.revision().session.clone());
    let reset = f.call("session.reset", json::object([("session", session), ("confirm", Value::Bool(true))]));
    assert_eq!(reset.status.code(), None, "{:?}", reset.status);
    // Its entry says of each turn what the menu says of it.
    let (_, context, menu) = model();
    let menu = Menu::from_record(context, menu).unwrap();
    let turns = &f.layer.store().log.last().unwrap().rotations;
    assert_eq!(turns.len(), 10_002);
    for turn in turns.iter().step_by(400).chain(turns.last()) {
        let of = |value: Option<&Value>| value.and_then(Value::as_i64).unwrap();
        let item = of(turn.get("choice").and_then(|choice| choice.get("index"))) as u64;
        let pin = Some(MenuPin { set: SET.into(), order: ORDER.into() });
        let (request, cap) = (menu_request(SET, ORDER, item), of(turn.get("cap")) as u32);
        let binding = Binding { request, cap, operation: Operation::MenuDirect, menu: pin };
        assert_eq!(*turn, rotation::resolve(context, Some(&menu), &binding).unwrap().to_json());
    }
    let old = f.call("operation.preview", json::object([("draft", draft_ref())]));
    assert_eq!(old.status.code(), Some(code::NAMED_OBJECT_INVALID), "the old scramble is not shown again");
    let two = first(&mut f, 4);
    assert_ne!(one, two);
    let undone = f.step(Direction::Undo);
    assert_eq!(undone.status.code(), None, "{:?}", undone.status);
    let preview = f.preview_scramble();
    let again = f.commit_scramble(preview);
    assert!(matches!(again.status, Status::Committed(_)), "{:?}", again.status);
    assert_eq!(f.layer.revision().digest, two, "the undone commit gave its scramble back");
    // The session opens again over the reset.
    let again = reopen(f.layer.store().clone());
    assert_eq!((again.recovery().is_none(), &again.revision().digest), (true, &two));
}

/// The running time and everything else that a refused reset must leave alone.
fn refused_reset(f: &mut Fixture, why: &str) {
    let started = f.call("session.timer.start", json::object([]));
    assert_eq!(started.status.code(), None, "{:?}", started.status);
    let whole = |f: &Fixture| {
        let (layer, revision) = (&f.layer, f.layer.revision().to_json());
        (revision, layer.store().log.len(), layer.completion().solve, layer.solve_time().get("running").cloned())
    };
    let before = whole(f);
    assert_eq!(before.3, Some(Value::Bool(true)));
    assert_eq!(f.layer.may_reset(true).unwrap_err().code, why);
    let session = Value::String(f.layer.revision().session.clone());
    let reset = f.call("session.reset", json::object([("session", session), ("confirm", Value::Bool(true))]));
    assert_eq!(reset.status.code(), Some(why), "{:?}", reset.status);
    assert_eq!(whole(f), before);
}

#[test]
fn a_reset_over_a_locked_orbit_stops_no_time() {
    let mut f = fixture(true);
    let revision = f.layer.revision().to_json();
    let turned = f.call(JUMBLE_TWIST_ROW, twist_args(0, 1, revision));
    assert_eq!(turned.status.code(), None, "{:?}", turned.status);
    let lock = f.call("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    assert_eq!(lock.status.code(), None, "{:?}", lock.status);
    refused_reset(&mut f, PIECE_WOULD_MOVE);
}

#[test]
fn a_way_back_that_no_entry_holds_stops_no_time() {
    let mut f = fixture(false);
    let enter = |f: &mut Fixture| {
        let revision = f.layer.revision().to_json();
        let on = f.call(JUMBLE_ON_ROW, json::object([("revision", revision)]));
        assert!(matches!(on.status, Status::Committed(_)), "{on:?}");
    };
    // One word of 13,000 turns can be taken back in one entry, and two of them can not.
    for fits in [true, false] {
        let moves = Value::Array((0..13_000).map(|n| Value::Int(1 + n * 7 % 1_200)).collect());
        let word = json::object([("kind", text("word")), ("moves", moves)]);
        let draft = json::object([("recipe", Value::Array(vec![word]))]);
        let shown = f.call("operation.preview", json::object([("draft", draft)]));
        let Status::Running(id) = shown.status else { panic!("{shown:?}") };
        f.layer.run_jobs();
        f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
        let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert_eq!(done.status.code(), None, "{:?}", done.status);
        enter(&mut f);
        assert_eq!(f.layer.may_reset(true).is_ok(), fits);
        if fits {
            f.step(Direction::Undo);
        }
    }
    refused_reset(&mut f, c600_kernel::codes::PRIMITIVE_CEILING);
}
