//! Attack tests on undo, the workspace and a reopen (classes F and B of the boundary attack): after the same actions,
//! a live layer and a reopen of its store must be one session. A session that differs after a reopen is a session
//! whose undo, records or protection the solver did not choose. Findings file: `kn5-boundary-attack-findings.md` in
//! the integrator's notes folder.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    draft_args, CommandLayer, Direction, Error, HeadlessFrames, JobOutput, Kind, MemoryStore, Overlay, Provenance,
    Receipt, RecordValue, Secret, Shell, Status, Table, POLICY_ROW, RECORD_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
/// A block that the test reader accepts, in the canonical form that a word's commit keeps.
const BLOCK: &str = "{}\n";
/// A language-defined workspace row: its job's record write is an undoable action of its own (LP2's reading 18).
const NOTE_ROW: &str = "tool.note";
/// A stored workspace row whose undo class is `none`: no undo reaches its job's record write, which takes the earlier
/// actions that wrote the record off both stacks (the layer's history cut).
/// (`recording.play` played this part until LP4-9 built it in the layer.)
const PLAY_ROW: &str = "grip.select";
const NAMES: [&str; 3] = ["a", "b", "c"];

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

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn letters(letters: &[i64]) -> Value {
    Value::Array(letters.iter().map(|&letter| Value::Int(letter)).collect())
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

/// One action of the solver, chosen by the seed alone, so the live layer and the reopened one get the same list.
#[derive(Clone, Debug)]
enum Op {
    Commit(i64),
    Undo,
    Redo,
    DeskUndo,
    DeskRedo,
    Write(usize, [i64; 2]),
    Protect(u8),
    Policy(bool),
    Job(usize, i64),
    Play(usize, i64),
    CommitRecord(usize),
}

struct Rng(u64);

impl Rng {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

fn ops(seed: u64, count: usize) -> Vec<Op> {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..count)
        .map(|_| match rng.next(20) {
            0..=2 => Op::Commit(1 + rng.next(6) as i64),
            3..=5 => Op::Undo,
            6..=7 => Op::Redo,
            8..=10 => Op::Write(rng.next(3) as usize, [1 + rng.next(6) as i64, 1 + rng.next(6) as i64]),
            11 => Op::Protect(rng.next(8) as u8),
            12 => Op::Policy(rng.next(2) == 0),
            13 => Op::Job(rng.next(3) as usize, 1 + rng.next(6) as i64),
            14 => Op::Play(rng.next(3) as usize, 1 + rng.next(6) as i64),
            15..=17 => Op::DeskUndo,
            18 => Op::DeskRedo,
            _ => Op::CommitRecord(rng.next(3) as usize),
        })
        .collect()
}

struct Session {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn equip(mut layer: CommandLayer, prefix: &str) -> Session {
    layer.set_provenance(Box::new(Reader));
    // ADR-D01.9's settle interval is tested in tests/settle.rs; these sessions commit on the first presented press.
    layer.set_settle(Duration::ZERO);
    layer.serve_row(PLAY_ROW, Overlay { module: "timers".into(), entry: "start".into() }).unwrap();
    let overlay = Overlay { module: "notes".into(), entry: "note".into() };
    layer.register_overlay(NOTE_ROW, Kind::Workspace, &[], overlay).unwrap();
    Session { layer, shell: Shell::new(Secret::fixed(SECRET), prefix), frames: HeadlessFrames::new() }
}

fn fresh() -> Session {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    equip(CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected), "live")
}

fn reopened(store: MemoryStore, prefix: &str) -> Session {
    let table = Table::h08().with_drafts();
    equip(CommandLayer::open(kernel(), table, Secret::fixed(SECRET), store).expect("the journal reopens"), prefix)
}

/// A receipt without the IDs a reopen renumbers: the status's name and its code.
fn answer(receipt: Result<Receipt, Error>) -> String {
    match receipt {
        Ok(receipt) => format!("{} {:?}", receipt.status.name(), receipt.status.code()),
        Err(error) => format!("shell {}", error.code),
    }
}

impl Session {
    fn execute(&mut self, args: Value) -> String {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", args);
        let Ok(Receipt { status: Status::Running(id), .. }) = receipt else { return answer(receipt) };
        self.layer.run_jobs();
        if self.frames.present(&mut self.shell, &mut self.layer, id).is_err() {
            return "not presented".into();
        }
        let args = json::object([("preview", Value::Int(id as i64))]);
        answer(self.shell.invoke(&mut self.layer, "operation.execute", args))
    }

    fn step(&mut self, direction: Direction) -> String {
        let Some(hint) = self.layer.undo_hint(direction) else { return "no target".into() };
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let args = json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]);
        answer(self.shell.invoke(&mut self.layer, row, args))
    }

    /// The undo or redo of the last change of a record, a lock or the policy (ADR-D01.14).
    fn desk_step(&mut self, direction: Direction) -> String {
        let Some(hint) = self.layer.desk_hint(direction) else { return "no target".into() };
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let args = json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]);
        answer(self.shell.invoke(&mut self.layer, row, args))
    }

    /// A press of workspace row `row` whose job's output writes `letter` to record `NAMES[name]`.
    fn job(&mut self, row: &str, args: Value, name: usize, letter: i64) -> String {
        let receipt = self.shell.invoke(&mut self.layer, row, args);
        let Ok(Receipt { status: Status::Running(job), .. }) = receipt else { return answer(receipt) };
        self.layer.take_program_job().expect("the job the press started");
        let value = RecordValue { payload: letters(&[letter]), provenance: BLOCK.into() };
        let output =
            JobOutput { value: Value::Null, views: Vec::new(), records: [(NAMES[name].to_owned(), value)].into() };
        answer(self.layer.finish_program_job_with(job, Ok(output)).ok_or_else(|| Error::new("none", "no receipt")))
    }

    fn apply(&mut self, op: &Op) -> String {
        match op {
            Op::Commit(letter) => self.execute(draft_args(&word(&[*letter]))),
            Op::Undo => self.step(Direction::Undo),
            Op::Redo => self.step(Direction::Redo),
            Op::DeskUndo => self.desk_step(Direction::Undo),
            Op::DeskRedo => self.desk_step(Direction::Redo),
            Op::Write(name, value) => {
                let args = json::object([
                    ("payload", letters(value)),
                    ("provenance", text(BLOCK)),
                    ("record", text(NAMES[*name])),
                ]);
                answer(self.shell.invoke(&mut self.layer, RECORD_ROW, args))
            }
            Op::Protect(mask) => {
                let orbits = (0..3).filter(|bit| mask >> bit & 1 == 1).map(Value::Int).collect();
                let args = json::object([("confirm", Value::Bool(true)), ("orbits", Value::Array(orbits))]);
                answer(self.shell.invoke(&mut self.layer, "protection.orbit.set", args))
            }
            Op::Policy(strict) => {
                let args = json::object([
                    ("confirm", Value::Bool(true)),
                    ("policy", text(if *strict { "strict" } else { "net" })),
                ]);
                answer(self.shell.invoke(&mut self.layer, POLICY_ROW, args))
            }
            Op::Job(name, letter) => self.job(NOTE_ROW, json::object([]), *name, *letter),
            Op::Play(name, letter) => {
                self.job(PLAY_ROW, json::object([("cap", Value::Int(1)), ("frame", Value::Int(0))]), *name, *letter)
            }
            Op::CommitRecord(name) => {
                self.execute(json::object([("draft", json::object([("record", text(NAMES[*name]))]))]))
            }
        }
    }

    /// What the solver's session is, without the epoch: the revision, the state, the protection, the records with
    /// their versions and the undo targets of both histories.
    fn view(&self) -> String {
        let r = self.layer.revision();
        format!(
            "{} {} {} {} state {} workspace {} protection {} {}\n  snapshot {}\n  protected {:?} {:?}\n  records {:?}\n  \
             undo {:?} redo {:?}\n  desk undo {:?} desk redo {:?}",
            r.session,
            r.identity,
            r.mode,
            r.head,
            r.state,
            r.workspace,
            r.protection,
            r.digest,
            self.layer.snapshot().digest(),
            self.layer.protected().orbits(),
            self.layer.policy(),
            self.layer.records(),
            self.layer.undo_hint(Direction::Undo),
            self.layer.undo_hint(Direction::Redo),
            self.layer.desk_hint(Direction::Undo),
            self.layer.desk_hint(Direction::Redo),
        )
    }
}

/// Runs `count` actions of `seed` on a live layer, reopens its store after `fork` of them, runs the rest on the reopen
/// too, and then steps both histories all the way back and forward again. Returns the first difference.
fn difference(seed: u64, count: usize, fork: usize) -> Option<String> {
    let list = ops(seed, count);
    let mut live = fresh();
    let mut other = None;
    for (index, op) in list.iter().enumerate() {
        if index == fork {
            other = Some(reopened(live.layer.store().clone(), "after-reopen"));
            let other = other.as_ref().unwrap();
            if other.view() != live.view() {
                return Some(format!(
                    "seed {seed}: at the reopen after {fork} actions\nlive:   {}\nreopen: {}",
                    live.view(),
                    other.view()
                ));
            }
        }
        let answered = live.apply(op);
        if let Some(other) = &mut other {
            let theirs = other.apply(op);
            if theirs != answered || other.view() != live.view() {
                return Some(format!(
                    "seed {seed}: action {index} {op:?} of {list:?}, reopened after {fork}\nlive:   {answered}\n{}\nreopen: \
                     {theirs}\n{}",
                    live.view(),
                    other.view()
                ));
            }
        }
    }
    let mut other = other.unwrap_or_else(|| reopened(live.layer.store().clone(), "after-reopen"));
    // A second reopen, of the whole history, joins the walk back and forward.
    let mut last = reopened(live.layer.store().clone(), "at-the-end");
    // The desk's walk goes back first, so that no lock is in the way of the moves, and forward last.
    type Step = fn(&mut Session, Direction) -> String;
    let walks: [(Step, Direction); 4] = [
        (Session::desk_step, Direction::Undo),
        (Session::step, Direction::Undo),
        (Session::step, Direction::Redo),
        (Session::desk_step, Direction::Redo),
    ];
    for (step, direction) in walks {
        for walked in 0..=count * 2 {
            let (a, b, c) = (step(&mut live, direction), step(&mut other, direction), step(&mut last, direction));
            if a != b || a != c || live.view() != other.view() || live.view() != last.view() {
                return Some(format!(
                    "seed {seed}: step {walked} of the walk {direction:?} after {list:?}\nlive:   {a}\n{}\nreopen after \
                     {fork}: {b}\n{}\nreopen at the end: {c}\n{}",
                    live.view(),
                    other.view(),
                    last.view()
                ));
            }
            if a == "no target" {
                break;
            }
        }
    }
    None
}

/// Guard (classes F and B, attacker 3: a reopen in the middle). KN5.19 [B], ONE.50 [B], ONE.53 [D], KN4's replay: for
/// seeded lists of the solver's actions (word commits, record-draft commits, undo and redo of the moves and of the
/// desk, record writes, protection
/// and policy changes, and the record writes of a language-defined row's job and of a job of a stored row whose undo
/// class is `none`), a reopen in the middle and a reopen at the end are the same session
/// as the live layer: the same answers to the same later actions, the same revision counters, state, protected set,
/// policy, records and record versions, and the same undo and redo targets all the way back and forward.
#[test]
fn a_reopen_in_the_middle_is_the_same_session() {
    let mut differences = Vec::new();
    for seed in 1..=10 {
        if let Some(found) = difference(seed, 36, 12 + (seed as usize % 3) * 6) {
            differences.push(found);
        }
    }
    assert!(differences.is_empty(), "{} of 10 seeds differ; the first:\n{}", differences.len(), differences[0]);
}

/// The seeded lists are not vacuous: over the ten seeds every kind of action is answered `committed` or `completed`
/// at least once; every completed job of the language-defined row becomes the desk's undo target; and a job of the
/// stored row whose undo class is `none` lands while an earlier write of the same record is that target, which takes
/// it off (the layer's history cut), at least once.
#[test]
fn the_seeded_lists_reach_every_action() {
    let mut reached = std::collections::BTreeMap::new();
    let mut cuts = 0;
    let top = |live: &Session| live.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
    for seed in 1..=10 {
        let mut live = fresh();
        for op in ops(seed, 36) {
            let before = top(&live);
            let answered = live.apply(&op);
            if answered.starts_with("committed") || answered.starts_with("completed") {
                let kind = format!("{op:?}");
                *reached.entry(kind.split('(').next().unwrap().to_owned()).or_insert(0) += 1;
                let after = top(&live);
                match op {
                    Op::Job(..) => {
                        assert!(after.is_some() && after != before, "seed {seed}: {op:?} took no undo entry")
                    }
                    Op::Play(..) if before.is_some() && after != before => cuts += 1,
                    _ => {}
                }
            }
        }
    }
    let kinds: Vec<&str> = reached.keys().map(String::as_str).collect();
    let all =
        ["Commit", "CommitRecord", "DeskRedo", "DeskUndo", "Job", "Play", "Policy", "Protect", "Redo", "Undo", "Write"];
    assert_eq!(kinds, all, "{reached:?}");
    assert!(cuts > 0, "no job of a row whose undo class is `none` cut an undo target: {reached:?}");
    eprintln!("reached {reached:?}, history cuts {cuts}");
}
