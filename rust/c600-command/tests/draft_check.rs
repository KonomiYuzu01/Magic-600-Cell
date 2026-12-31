//! `operation.check` (T-24; ADR-D03.32; K2, gap package 15; draft): the check of a draft that is no preview. What it says
//! is what the preview of the same draft says, it opens, replaces and ends none, only the solver asks for one, and whatever
//! changes what it was made from takes it back for good.
//!
//! No test here waits or sleeps: the worker is the test itself, which `CheckJob::run` calls before every letter.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::solving::draft_ref;
use c600_command::{
    code, Caller, CancelReason, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames, Invocation,
    MemoryRecorder, MemoryStore, Overlay, PreviewState, Provenance, Receipt, Secret, Shell, Status, Table, CHECK_ROW,
    JOB_STOP_ROW, JUMBLE_ON_ROW, POLICY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW,
};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
const EDIT: &str = "operation.phase.edit";
const PREVIEW: &str = "operation.preview";
const TOOL: &str = "tool.propose";
const EVERY: [&str; 6] = ["end", "first_refused_prefix", "gains", "losses", "net", "support"];
const PROGRAM: &str =
    concat!(r#"{"author":"imported","producer":{"entry":"run","kind":"program","module":"m"}}"#, "\n");

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| Arc::new(Kernel::load(&root().join("assets")).expect("the model loads"))))
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

fn typed(letters: &[i64]) -> Value {
    json::object([("recipe", if letters.is_empty() { Value::Array(vec![]) } else { word(letters) })])
}

fn reference(name: &str) -> Value {
    json::object([("record", text(name))])
}

fn of<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

/// The host's reader of these tests, which admits every block.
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

fn fixture(orbits: &[i64]) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(orbits).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_provenance(Box::new(Reader));
    layer.set_settle(Duration::ZERO);
    layer.register_overlay(TOOL, c600_command::Kind::Query, &[], overlay()).unwrap();
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn overlay() -> Overlay {
    Overlay { module: "m".into(), entry: "propose".into() }
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) {
        let receipt = self.call(row, args);
        assert_eq!(receipt.status.code(), None, "{row}: {:?}", receipt.status);
        assert!(!matches!(receipt.status, Status::Running(_)), "{row}");
    }

    /// The draft is `letters`, all of them in Core.
    fn draft(&mut self, letters: &[i64]) {
        self.phase("Core", typed(letters));
    }

    fn phase(&mut self, phase: &str, word: Value) {
        self.done(EDIT, json::object([("phase", text(phase)), ("word", word)]));
    }

    fn record(&mut self, name: &str, letters: &[i64], origin: &str) {
        let payload = Value::Array(letters.iter().map(|&letter| Value::Int(letter)).collect());
        self.done(
            RECORD_ROW,
            json::object([("record", text(name)), ("provenance", text(origin)), ("payload", payload)]),
        );
    }

    fn args(&self, draft: Value, fields: &[&str], chunk: i64) -> Value {
        json::object([
            ("draft", draft),
            ("snapshot", self.layer.revision().to_json()),
            ("fields", Value::Array(fields.iter().map(|name| text(name)).collect())),
            ("max_chunk", Value::Int(chunk)),
        ])
    }

    /// Asks for a check of the draft; the job.
    fn ask(&mut self) -> u64 {
        let args = self.args(draft_ref(), &EVERY, 100);
        running(&self.call(CHECK_ROW, args))
    }

    /// The answer of a check of the draft that is computed where it stands.
    fn check(&mut self) -> (u64, Value) {
        let job = self.ask();
        assert_eq!(self.layer.run_jobs(), 1);
        (job, self.layer.checked(job).expect("the check's answer").clone())
    }

    fn preview(&mut self) -> u64 {
        let id = running(&self.call(PREVIEW, json::object([("draft", draft_ref())])));
        self.layer.run_jobs();
        id
    }

    fn present(&mut self) -> u64 {
        let id = self.layer.preview().expect("a pending preview").id;
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        id
    }

    fn commit(&mut self) -> Receipt {
        let id = self.present();
        self.call("operation.execute", json::object([("preview", Value::Int(id as i64))]))
    }

    /// A step over the last change of the draft.
    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).expect("a step to take");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    fn turn_back(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).expect("a commit");
        self.done("session.undo", json::object([("hint", hint.to_json())]));
    }

    fn lock(&mut self, orbits: &[i64]) {
        let orbits = Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit)).collect());
        self.done("protection.orbit.set", json::object([("orbits", orbits), ("confirm", Value::Bool(true))]));
    }

    fn policy(&mut self, policy: &str) {
        self.done(POLICY_ROW, json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]));
    }

    /// What became of the command that `asked` answered.
    fn outcome(&self, asked: &Receipt) -> Status {
        self.layer.kernel_outcome(&Caller::Shell, &asked.command, &asked.request).status
    }
}

fn running(receipt: &Receipt) -> u64 {
    match receipt.status {
        Status::Running(job) => job,
        ref status => panic!("not admitted: {status:?}"),
    }
}

fn refused(receipt: &Receipt) -> (&str, &str) {
    match &receipt.status {
        Status::Refused(error) => (error.code, &error.detail),
        status => panic!("not refused: {status:?}"),
    }
}

/// xorshift64*: the same drafts on every machine.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n
    }

    fn letter(&mut self) -> i64 {
        (self.below(600) as i64 + 1) * if self.below(2) == 0 { -1 } else { 1 }
    }

    /// Turns that nothing binds, a word and its way back, or a commutator, which moves few orbits or none.
    fn word(&mut self) -> Vec<i64> {
        let n = self.below(6) + 1;
        let turns: Vec<i64> = (0..n).map(|_| self.letter()).collect();
        let back = |word: &[i64]| word.iter().rev().map(|letter| -letter).collect::<Vec<_>>();
        match self.below(3) {
            0 => turns,
            1 => [turns.clone(), back(&turns)].concat(),
            _ => {
                let (a, b) = (vec![self.letter()], vec![self.letter()]);
                [a.clone(), b.clone(), back(&a), back(&b)].concat()
            }
        }
    }
}

// ----- never 1 -----

#[test]
fn never_1_a_check_opens_replaces_and_ends_no_preview() {
    let mut f = fixture(&[]);
    f.draft(&[1, 2, 3]);
    let (_, answer) = f.check();
    assert_eq!(of(&answer, "verdict"), &text("clear"));
    assert!(f.layer.preview().is_none() && f.layer.pending_preview().is_none(), "a check opened a preview");

    let id = f.preview();
    f.present();
    let held = |f: &Fixture| {
        let shown = f.layer.pending_preview().map(|preview| (preview.id, preview.state));
        (shown, f.layer.revision().clone(), f.layer.store().log.len(), f.layer.records().clone())
    };
    let before = held(&f);
    assert_eq!(before.0, Some((id, PreviewState::Presented)));
    f.check();
    assert_eq!(held(&f), before, "a check that ran where it stands");
    let job = f.ask();
    assert_eq!(held(&f), before, "a check that waits");
    let built = f.layer.take_check_job().expect("the check's job").run(&mut |_| {});
    assert_eq!(held(&f), before, "a check that a worker has");
    assert!(f.layer.finish_check_job(built).is_some());
    assert_eq!(held(&f), before, "a check that landed");

    // It is no preview that a row could commit, drop or cut.
    let named = json::object([("preview", Value::Int(job as i64))]);
    assert!(f.call("operation.execute", named.clone()).status.code().is_some(), "a check was committed");
    assert_eq!(refused(&f.call("operation.preview.cancel", named)).0, code::NO_FRESH_PREVIEW);
    assert_eq!(held(&f), before);

    // The preview commits while a worker still has a check, which was of the state before.
    f.ask();
    let late = f.layer.take_check_job().expect("the check's job");
    assert!(matches!(f.commit().status, Status::Committed(_)));
    assert!(f.layer.finish_check_job(late.run(&mut |_| {})).is_none(), "a check of the state before was taken in");
}

#[test]
fn never_1_a_check_and_a_preview_that_are_computed_leave_each_other_alone() {
    let mut f = fixture(&[]);
    f.draft(&[1, 2, 3, 4, 5, 6]);
    let preview = running(&f.call(PREVIEW, json::object([("draft", draft_ref())])));
    let work = f.layer.take_preview_job(1).expect("the preview's job");
    let check = f.ask();
    let job = f.layer.take_check_job().expect("the check's job");
    assert_eq!(f.layer.computing(), Some((preview, 6)), "the check took the preview's place");
    let mut jobs: Vec<_> = f.layer.live_jobs().into_iter().map(|job| (job.id, job.row, job.running)).collect();
    jobs.sort();
    assert_eq!(jobs, [(preview, PREVIEW.to_owned(), true), (check, CHECK_ROW.to_owned(), true)]);
    // The solver's next preview ends the one before it, and no check.
    let next = running(&f.call(PREVIEW, json::object([("draft", draft_ref())])));
    assert!(work.run().abandoned());
    assert!(f.layer.finish_check_job(job.run(&mut |_| {})).is_some(), "a preview ended the check");
    assert!(f.layer.checked(check).is_some());
    f.layer.run_jobs();
    assert_eq!(f.layer.preview().map(|preview| preview.id), Some(next));
}

// ----- never 2 -----

/// Every part of the answer that a preview has too is the preview's, over 200 drafts in Net and in Strict, with locks and
/// without.
#[test]
fn never_2_a_check_says_what_the_preview_of_the_same_draft_says() {
    let mut random = Random(0x600C_E115);
    let mut seen = std::collections::BTreeMap::<(&str, bool, String), usize>::new();
    for (policy, orbits) in [("net", &[][..]), ("net", &[7, 20, 33]), ("strict", &[]), ("strict", &[7, 20, 33])] {
        let mut f = fixture(orbits);
        if policy == "strict" {
            f.policy(policy);
        }
        // The state is none that a draft's word brings home.
        f.draft(&[11, -205, 598]);
        f.preview();
        if orbits.is_empty() {
            assert!(matches!(f.commit().status, Status::Committed(_)));
        }
        for n in 0..50 {
            let letters = random.word();
            // The phases are the solver's: a word stands in one of them or in two.
            let cut = random.below(letters.len() as u64 + 1) as usize;
            f.phase("Prepare", typed(&letters[..cut]));
            f.phase("Core", typed(&letters[cut..]));
            let answer = match n % 2 {
                0 => f.check().1,
                _ => {
                    let job = f.ask();
                    let built = f.layer.take_check_job().expect("the check's job").run(&mut |_| {});
                    assert!(f.layer.finish_check_job(built).is_some());
                    f.layer.checked(job).unwrap().clone()
                }
            };
            f.preview();
            let preview = f.layer.preview().expect("the draft's preview");
            let summary = preview.summary();
            let parts = ["literal", "base", "end", "net_sha256", "net_moved_stickers", "net_moved_pieces"];
            for part in parts.into_iter().chain(["primitive_count", "support", "conflicts", "verdict"]) {
                assert_eq!(of(&answer, part), of(&summary, part), "`{part}` of {letters:?}, {policy}, {orbits:?}");
            }
            let first = preview.protection.first_refused_prefix.map_or(Value::Null, |n| Value::Int(n as i64));
            assert_eq!(of(&answer, "first_refused_prefix"), &first, "{letters:?}");
            assert_eq!(
                (of(&answer, "mode"), of(&answer, "letters")),
                (&text(policy), &Value::Int(letters.len() as i64))
            );
            let verdict = of(&answer, "verdict").as_str().unwrap().to_owned();
            *seen.entry((policy, orbits.is_empty(), verdict)).or_default() += 1;
        }
    }
    let count = |policy, free, verdict: &str| seen.get(&(policy, free, verdict.to_owned())).copied().unwrap_or(0);
    assert_eq!((count("net", true, "clear"), count("strict", true, "clear")), (50, 50), "nothing is locked");
    assert!(count("net", false, "clear") > 5 && count("net", false, "moves") > 5, "{seen:?}");
    assert_eq!(count("strict", false, "moves"), 50, "every turn moves every orbit");
}

// ----- never 3 -----

/// Everything that a check depends on, each with the step that takes the change back: neither leaves the answer.
#[test]
fn never_3_no_check_outlives_a_change_of_what_it_was_made_from() {
    type Change = (&'static str, fn(&mut Fixture));
    let changes: [Change; 9] = [
        ("another word in the draft", |f| f.phase("Cleanup", typed(&[9]))),
        ("the draft edited and undone", |f| {
            f.phase("Core", typed(&[9]));
            f.step(Direction::Undo);
        }),
        ("the macro in the draft saved again", |f| f.record("kept", &[5, 6], PROGRAM)),
        ("the head", |f| {
            f.preview();
            assert!(matches!(f.commit().status, Status::Committed(_)));
        }),
        ("the head there and back", |f| {
            f.preview();
            assert!(matches!(f.commit().status, Status::Committed(_)));
            f.turn_back();
        }),
        ("a lock", |f| f.lock(&[7])),
        ("a lock and its release", |f| {
            f.lock(&[7]);
            f.lock(&[]);
        }),
        ("the policy", |f| f.policy("strict")),
        ("a restart", |f| f.layer.restart(Secret::fixed([9; 32]))),
    ];
    for (what, change) in changes {
        // Kept, and then in a worker's hands.
        for lands in [true, false] {
            let mut f = fixture(&[]);
            f.record("kept", &[5], PROGRAM);
            f.phase("Prepare", reference("kept"));
            f.draft(&[1, 2]);
            let args = f.args(draft_ref(), &EVERY, 100);
            let asked = f.call(CHECK_ROW, args);
            let job = running(&asked);
            let built = f.layer.take_check_job().expect("the check's job").run(&mut |_| {});
            if lands {
                assert!(f.layer.finish_check_job(built).is_some());
                assert!(f.layer.checked(job).is_some());
                change(&mut f);
                assert!(f.layer.checked(job).is_none(), "{what}: the answer stands");
            } else {
                change(&mut f);
                assert!(f.layer.finish_check_job(built).is_none(), "{what}: a late answer was taken in");
                assert!(f.layer.checked(job).is_none(), "{what}: a late answer stands");
                assert!(f.layer.live_jobs().is_empty(), "{what}: the job goes on");
                if what != "a restart" {
                    assert_eq!(f.outcome(&asked), Status::Cancelled(CancelReason::ReplacedRevision), "{what}");
                }
            }
        }
    }
    // A record that the draft does not read changes nothing of it.
    let mut f = fixture(&[]);
    f.draft(&[1, 2]);
    let (job, _) = f.check();
    f.record("other", &[5], PROGRAM);
    assert!(f.layer.checked(job).is_some(), "a write beside the draft ended the check");
    // Neither a reopening nor another session has it.
    let store = f.layer.store().clone();
    let again = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(again.revision().digest, f.layer.revision().digest);
    assert!(again.checked(job).is_none(), "a reopened solve has the check");
}

// ----- never 4 -----

/// OV-5: the answer of a word that a program had a part in names the program, as the preview does.
#[test]
fn never_4_a_programs_word_has_its_label_in_the_answer() {
    let mut f = fixture(&[]);
    f.draft(&[1, 2]);
    assert_eq!(of(&f.check().1, "source"), &Value::Null, "the solver's own word");
    f.record("script", &[619], PROGRAM);
    f.phase("Prepare", reference("script"));
    let (_, answer) = f.check();
    assert_eq!(of(of(of(&answer, "source"), "program"), "entry"), &text("run"));
    f.preview();
    assert_eq!(of(&answer, "source"), of(&f.layer.preview().unwrap().summary(), "source"));
    // Whatever parts of the answer are asked for, and for the record itself too.
    let args = f.args(reference("script"), &[], 1);
    let job = running(&f.call(CHECK_ROW, args));
    f.layer.run_jobs();
    let answer = f.layer.checked(job).expect("the answer").clone();
    assert_eq!(of(of(of(&answer, "source"), "program"), "entry"), &text("run"));
    assert_eq!(answer.canonical().matches("619").count(), 0, "the answer spells the word out");
}

// ----- never 5 -----

#[test]
fn never_5_only_the_solver_asks_for_a_check() {
    let mut f = fixture(&[]);
    f.draft(&[1, 2]);
    assert!(matches!(f.call(TOOL, json::object([])).status, Status::Running(_)));
    let run = f.layer.take_program_job().expect("the tool's job").run();
    let args = f.args(draft_ref(), &EVERY, 100);
    let epoch = f.layer.revision().epoch;
    let invocation =
        Invocation { command: format!("{run}/1"), row: CHECK_ROW.into(), args, token: None, epoch, budget: None };
    let receipt = f.layer.invoke(&Caller::Runtime { run }, invocation);
    assert_eq!(refused(&receipt).0, code::NOT_GRANTED);
    assert!(f.layer.take_check_job().is_none(), "a run started a check");
    assert_eq!(f.layer.live_jobs().len(), 1, "the tool's own job");

    // A recording keeps none, so no playback asks for one either.
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.done(RECORDING_START_ROW, json::object([("name", text("r1"))]));
    f.check();
    f.done(RECORDING_STOP_ROW, json::object([("recording", text("r1"))]));
    assert_eq!(f.layer.recording("r1").expect("the recording").steps.len(), 0, "a recording kept a check");
}

// ----- never 6: the layer's half -----

/// The layer computes nothing of a check that a host takes, and a check that is let go stops at its next letter.
#[test]
fn never_6_a_long_check_is_the_workers_and_stops_at_its_next_letter() {
    let mut f = fixture(&[]);
    let long: Vec<i64> = (0..10_000).map(|i| (i * 37 % 600 + 1) * if i % 3 == 0 { -1 } else { 1 }).collect();
    f.draft(&long);
    let args = f.args(draft_ref(), &EVERY, 4_000);
    let asked = f.call(CHECK_ROW, args);
    let id = running(&asked);
    let job = f.layer.take_check_job().expect("the check's job");
    assert_eq!(f.layer.run_jobs(), 0, "the layer computed a check that a worker has");

    let mut last = 0;
    let built = job.run(&mut |letter| {
        last = letter;
        let progress = f.layer.live_jobs().iter().find(|job| job.id == id).map(|job| job.progress);
        match letter {
            3_999 => assert_eq!(progress, Some(Some((0, 10_000)))),
            4_000 | 7_999 => assert_eq!(progress, Some(Some((4_000, 10_000)))),
            8_500 => {
                let stop = f.shell.invoke(&mut f.layer, JOB_STOP_ROW, json::object([("job", Value::Int(id as i64))]));
                assert_eq!(stop.unwrap().status.code(), None);
            }
            _ => {}
        }
    });
    assert_eq!(last, 8_500, "a stopped check went on");
    assert!(f.layer.finish_check_job(built).is_none() && f.layer.checked(id).is_none());
    assert_eq!(f.outcome(&asked), Status::Cancelled(CancelReason::ByUser));

    // The solver's next one takes the place of the one that runs.
    let first = f.args(draft_ref(), &EVERY, 1);
    let first = f.call(CHECK_ROW, first);
    let old = f.layer.take_check_job().expect("the first check");
    let second = f.args(draft_ref(), &[], 1);
    let second = f.call(CHECK_ROW, second);
    let mut letters = 0;
    let built = old.run(&mut |_| letters += 1);
    assert!(letters <= 1 && f.layer.finish_check_job(built).is_none());
    let superseded = Status::Cancelled(CancelReason::Superseded(second.command.clone()));
    assert_eq!(f.outcome(&first), superseded);
    // The end of the session stops it, and so does nobody taking it.
    let job = f.layer.take_check_job().expect("the second check");
    drop(f);
    let mut letters = 0;
    job.run(&mut |_| letters += 1);
    assert!(letters <= 1, "a check outlived its session");
}

// ----- the row -----

#[test]
fn the_answer_has_what_was_asked_for() {
    let mut f = fixture(&[7]);
    f.draft(&[1, 2, -1]);
    let always = ["base", "conflicts", "letters", "literal", "mode", "primitive_count", "source", "verdict"];
    let ask = |f: &mut Fixture, fields: &[&str]| {
        let args = f.args(draft_ref(), fields, 2);
        let asked = f.call(CHECK_ROW, args);
        f.layer.run_jobs();
        let answer = f.layer.checked(running(&asked)).expect("the answer").clone();
        let Status::Completed(Completion { kind: CompletionKind::Query, result: Some(result), revision }) =
            f.outcome(&asked)
        else {
            panic!("a check ends as a query")
        };
        assert_eq!((result.digest, &revision), (c600_command::digest(&answer), f.layer.revision()));
        let keys: Vec<String> = answer.as_object().unwrap().keys().cloned().collect();
        (answer, keys)
    };
    assert_eq!(ask(&mut f, &[]).1, always);
    let parts: [(&str, &[&str]); 6] = [
        ("end", &["end"]),
        ("first_refused_prefix", &["first_refused_prefix"]),
        ("gains", &["gains"]),
        ("losses", &["losses"]),
        ("net", &["net_moved_pieces", "net_moved_stickers", "net_sha256"]),
        ("support", &["support"]),
    ];
    for (name, of) in parts {
        let mut expected: Vec<&str> = always.iter().chain(of).copied().collect();
        expected.sort_unstable();
        assert_eq!(ask(&mut f, &[name]).1, expected, "{name}");
    }
    let (answer, _) = ask(&mut f, &EVERY);
    assert_eq!((of(&answer, "verdict"), of(&answer, "letters")), (&text("moves"), &Value::Int(3)));
    assert_eq!(of(&answer, "conflicts").as_array().unwrap()[0].get("orbit"), Some(&Value::Int(7)));
    assert_eq!(of(&answer, "end"), &Value::Null);
    // From the solved state every piece that is carried away is a loss, and nothing is gained.
    let moved = of(&answer, "net_moved_pieces").as_i64().unwrap() as usize;
    assert_eq!(
        (of(&answer, "gains").as_array().unwrap().len(), of(&answer, "losses").as_array().unwrap().len()),
        (0, moved)
    );
}

#[test]
fn what_is_not_built_or_does_not_read_is_refused_in_words() {
    let mut f = fixture(&[]);
    assert_eq!(f.layer.availability(CHECK_ROW), Ok(()));
    let args = f.args(draft_ref(), &EVERY, 1);
    assert!(refused(&f.call(CHECK_ROW, args)).1.contains("empty"), "a draft without a turn");
    f.draft(&[1, 2]);
    f.record("notes", &[], PROGRAM);
    let good = f.args(draft_ref(), &EVERY, 1);
    assert_eq!(f.layer.availability_for(CHECK_ROW, &good), Ok(()));
    let with = |key: &str, value: Value| {
        let Value::Object(mut fields) = good.clone() else { unreachable!() };
        fields.insert(key.to_owned(), value);
        Value::Object(fields)
    };
    let mut old = f.layer.revision().to_json();
    if let Value::Object(fields) = &mut old {
        fields.insert("state".to_owned(), Value::Int(99));
    }
    let list = |names: &[&str]| Value::Array(names.iter().map(|name| text(name)).collect());
    let letters = json::object([("letters", Value::Array(vec![]))]);
    let cases = [
        (with("unit", Value::Array(vec![Value::Int(3)])), code::ROW_NOT_BUILT, "unit"),
        (with("cap", Value::Int(3)), code::ROW_NOT_BUILT, "cap"),
        (with("draft", letters), code::ROW_NOT_BUILT, "preview"),
        (with("draft", typed(&[1])), code::ROW_NOT_BUILT, "preview"),
        (with("draft", text("solving/draft")), code::ROW_NOT_BUILT, "preview"),
        (with("draft", reference("nowhere")), code::NAMED_OBJECT_INVALID, "record"),
        (with("fields", list(&["net", "gain"])), code::ARGUMENT_FORM, "gain"),
        (with("fields", list(&["net", "net"])), code::ARGUMENT_FORM, "net"),
        (with("fields", text("net")), code::ARGUMENT_FORM, "fields"),
        (with("max_chunk", Value::Int(0)), code::ARGUMENT_FORM, "max_chunk"),
        (with("snapshot", text("now")), code::ARGUMENT_FORM, "snapshot"),
        (with("snapshot", old), code::REVISION_CHANGED, "snapshot"),
        (with("more", Value::Null), code::ARGUMENT_FORM, CHECK_ROW),
    ];
    for (args, expected, named) in cases {
        let receipt = f.call(CHECK_ROW, args.clone());
        let (code, detail) = refused(&receipt);
        assert_eq!(code, expected, "{}: {detail}", args.canonical());
        assert!(detail.contains(named), "{named}: {detail}");
        assert!(f.layer.live_jobs().is_empty(), "{}: a job began", args.canonical());
    }

    // With Jumble on the poses are no labels, and the check says so.
    let context = Arc::new(Context::load(&root().join("assets")).expect("the model loads"));
    let fixture = std::fs::read(root().join("research/jumbling/fixtures/wj-I_a.json")).expect("the I_a fixture");
    let fixture = json::parse(&fixture).expect("JSON");
    let menu = Menu::from_record(&context, of(&fixture, "menu")).expect("the pinned menu");
    f.layer.pin_menu(context, menu).unwrap();
    let revision = f.layer.revision().to_json();
    assert!(matches!(f.call(JUMBLE_ON_ROW, json::object([("revision", revision)])).status, Status::Committed(_)));
    let args = f.args(draft_ref(), &EVERY, 1);
    let receipt = f.call(CHECK_ROW, args);
    assert_eq!(refused(&receipt).0, code::ROW_NOT_BUILT);
    assert!(refused(&receipt).1.contains("Jumble"), "{:?}", receipt.status);
    assert_eq!(f.layer.availability(CHECK_ROW).map_err(|error| error.code), Err(code::ROW_NOT_BUILT));
}
