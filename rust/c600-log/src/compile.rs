//! Compiling a log (ADR-D01.81, revision 6's R-2): the format and the model identity (gate `model_match`), every move
//! replayed with its legal witness, the final full-state hash, the embedded macros' witnesses and the embedded scripts,
//! compiled by the editor services.
//!
//! Compile reads bytes and returns a result; it holds no live session and changes none, and it never runs a script:
//! scripts go to `c600_editor::diagnose`, which parses, checks and lowers and runs nothing, and this crate has no path
//! to `c600-run` (`tests/dependencies.rs`). The saved state is bound only when the format, `model_match`, `moves` and
//! `final_hash` gates all passed; otherwise the log is read-only with its problems and no state, and nothing is drawn
//! from a partial replay. The result names the SHA-256 of the bytes it compiled, so any edit makes it stale.
//!
//! The steps with Jumble on are turned again by the engine that the caller gives ([`compile_with`]), each with its exact
//! rotations. A log that has such steps fails `model_match` without an engine, or under another menu than its own.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use c600_editor::{diagnose, Document, Envelope, ModuleContext, Units, Verdict};
use c600_kernel::{Derivation, Error, Kernel, ProtectedSet, Refusal, Snapshot, Step};

use crate::jumble::{self, Jumble, JumbleAct, Jumbling, NoEngine, Off, On, Turn};
use crate::log::{self, Author, Commit, Log, MoveAction, MoveEntry, Start};
use crate::notebooks;
use crate::problem::{code, Gate, Problem};

/// What a gate did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateResult {
    Passed,
    Failed,
    /// An earlier gate failed, so this one could not run.
    NotRun,
}

/// The editor's answer for one embedded script.
#[derive(Clone, Debug)]
pub struct ScriptCheck {
    pub name: String,
    pub author: Author,
    /// `None` when the script's text differs from its recorded source digest, so it was not diagnosed.
    pub verdict: Option<Verdict>,
    pub diagnostics: Vec<Envelope>,
}

/// The result of compiling one log's bytes.
#[derive(Clone, Debug)]
pub struct Compiled {
    bytes_sha256: String,
    gates: Vec<(Gate, GateResult)>,
    problems: Vec<Problem>,
    log: Option<Log>,
    state: Option<Snapshot>,
    poses: Option<String>,
    scripts: Vec<ScriptCheck>,
}

impl Compiled {
    /// The SHA-256 of the bytes this result is for.
    pub fn bytes_sha256(&self) -> &str {
        &self.bytes_sha256
    }

    /// Whether this result is for exactly these bytes (revision 6, R-2): any edit makes it stale.
    pub fn binds(&self, bytes: &[u8]) -> bool {
        c600_digest::sha256_hex(bytes) == self.bytes_sha256
    }

    /// Every gate in order, with what it did.
    pub fn gates(&self) -> &[(Gate, GateResult)] {
        &self.gates
    }

    pub fn gate(&self, gate: Gate) -> GateResult {
        self.gates.iter().find(|(g, _)| *g == gate).map_or(GateResult::NotRun, |(_, r)| *r)
    }

    /// The problems, for the Problems tab, in gate order.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// The log as read, when the format gate passed. Reading it grants nothing: it is the recorded data.
    pub fn log(&self) -> Option<&Log> {
        self.log.as_ref()
    }

    /// The saved state, only when the format, `model_match`, `moves` and `final_hash` gates passed. A log that was saved
    /// with Jumble on has none: its solve stands at poses ([`Compiled::poses`]), and the labels from before the crossing are
    /// not where it stands.
    pub fn state(&self) -> Option<&Snapshot> {
        self.state.as_ref()
    }

    /// The digest of the poses where the solve stands, when it was saved with Jumble on and the same gates passed.
    pub fn poses(&self) -> Option<&str> {
        self.poses.as_deref()
    }

    /// Whether the log opens read-only with its diagnostics and no binding (revision 6, R-2).
    pub fn read_only(&self) -> bool {
        self.state.is_none() && self.poses.is_none()
    }

    /// Whether every gate passed.
    pub fn passed(&self) -> bool {
        self.gates.iter().all(|(_, r)| *r == GateResult::Passed)
    }

    pub fn scripts(&self) -> &[ScriptCheck] {
        &self.scripts
    }
}

/// Compiles a log's stored bytes against the loaded model. A log with steps with Jumble on binds no state:
/// [`compile_with`] turns them.
pub fn compile(kernel: &Kernel, bytes: &[u8]) -> Compiled {
    compile_with::<NoEngine>(kernel, None, bytes)
}

/// Compiles a log's stored bytes against the loaded model and, for its steps with Jumble on, against the jumbled puzzle under
/// the engine's pinned menu.
pub fn compile_with<E: Jumbling>(kernel: &Kernel, engine: Option<&E>, bytes: &[u8]) -> Compiled {
    let mut compiled = Compiled {
        bytes_sha256: c600_digest::sha256_hex(bytes),
        gates: Vec::new(),
        problems: Vec::new(),
        log: None,
        state: None,
        poses: None,
        scripts: Vec::new(),
    };
    // The reader keeps the notebooks as an extension that it does not look into.
    let log = match log::read(bytes).and_then(|log| notebooks::read(&log).map(|_| log)) {
        Ok(log) => log,
        Err(problem) => {
            compiled.problems.push(problem);
            compiled.gates = Gate::COMPILE
                .into_iter()
                .map(|g| (g, if g == Gate::Format { GateResult::Failed } else { GateResult::NotRun }))
                .collect();
            return compiled;
        }
    };
    compiled.gates.push((Gate::Format, GateResult::Passed));

    let model = kernel
        .check_identity(&log.identity)
        .map_err(|refusal| Problem::new(refusal.code, Gate::ModelMatch, "identity", refusal.message))
        .and_then(|()| menu_match(engine, &log));
    let model_ok = record(&mut compiled, Gate::ModelMatch, model);

    let head = if model_ok {
        let replayed = replay(kernel, engine, &log);
        let ok = record(&mut compiled, Gate::Moves, replayed.as_ref().map(|_| ()).map_err(Clone::clone));
        ok.then(|| replayed.ok()).flatten()
    } else {
        compiled.gates.push((Gate::Moves, GateResult::NotRun));
        None
    };
    match head {
        Some(Standing { labels, poses }) => {
            let differs = |at: &str, message: &str| Problem::new(code::CHECKPOINT_REPLAY, Gate::FinalHash, at, message);
            let result = if labels.digest() != log.saved.state {
                let message = "the replayed state at the saved cursor differs from the saved full-state hash";
                Err(differs("payload.log.saved.state", message))
            } else if poses.as_deref() != log.solve.jumble.as_ref().and_then(|jumble| jumble.saved.as_deref()) {
                let message = "the replayed poses at the saved cursor differ from the saved ones";
                Err(differs(&format!("extensions.{}.saved", jumble::NAME), message))
            } else {
                Ok(())
            };
            if record(&mut compiled, Gate::FinalHash, result) {
                (compiled.state, compiled.poses) = (poses.is_none().then_some(labels), poses);
            }
        }
        None => compiled.gates.push((Gate::FinalHash, GateResult::NotRun)),
    }

    if model_ok {
        let problems = macros(kernel, &log);
        record_all(&mut compiled, Gate::Macros, problems);
    } else {
        compiled.gates.push((Gate::Macros, GateResult::NotRun));
    }

    let (checks, problems) = scripts(&log);
    compiled.scripts = checks;
    record_all(&mut compiled, Gate::Scripts, problems);
    compiled.log = Some(log);
    compiled
}

fn record(compiled: &mut Compiled, gate: Gate, result: Result<(), Problem>) -> bool {
    match result {
        Ok(()) => {
            compiled.gates.push((gate, GateResult::Passed));
            true
        }
        Err(problem) => {
            compiled.problems.push(problem);
            compiled.gates.push((gate, GateResult::Failed));
            false
        }
    }
}

fn record_all(compiled: &mut Compiled, gate: Gate, problems: Vec<Problem>) {
    let result = if problems.is_empty() { GateResult::Passed } else { GateResult::Failed };
    compiled.problems.extend(problems);
    compiled.gates.push((gate, result));
}

/// The start state of a log.
pub(crate) fn start_state(kernel: &Kernel, log: &Log) -> Result<Snapshot, Problem> {
    match &log.start {
        Start::Solved => Ok(kernel.solved()),
        Start::Labels(labels) => kernel.state_from_labels(labels.clone()).ok_or_else(|| {
            Problem::new(code::CHECKPOINT_REPLAY, Gate::Moves, "payload.log.start", "the start labels are not a state")
        }),
    }
}

fn moves_problem(code: &'static str, at: impl Into<String>, message: impl Into<String>) -> Problem {
    Problem::new(code, Gate::Moves, at, message)
}

fn kernel_error(error: Error, at: String) -> Problem {
    match error {
        Error::Refusal(refusal) => moves_problem(refusal.code, at, refusal.message),
        Error::Certificate(error) => moves_problem(code::CHECKPOINT_REPLAY, at, error.0),
    }
}

/// The derived state of a derivation; a refusal names its code.
fn derived(derivation: Derivation, at: String) -> Result<Snapshot, Problem> {
    match derivation {
        Derivation::Derived(derived) => Ok(derived.state),
        Derivation::Refused(refused) => Err(moves_problem(refused.refusal.code, at, refused.refusal.message)),
    }
}

/// Checks a commit's witness: the recipe normalizes under 0.4's checks and its counts are the recorded ones.
pub(crate) fn witness(kernel: &Kernel, commit: &Commit, at: &str) -> Result<c600_kernel::Recipe, Problem> {
    let recipe = kernel
        .recipe(&commit.recipe)
        .map_err(|refusal| moves_problem(refusal.code, format!("{at}.recipe"), refusal.message))?;
    let stars = recipe.steps().iter().filter(|step| matches!(step, Step::Star(_))).count() as u64;
    if recipe.primitive_count() as u64 != commit.primitive_count || stars != commit.stars {
        return Err(moves_problem(
            code::CHECKPOINT_REPLAY,
            format!("{at}.primitive_count"),
            "the recorded counts differ from the legal witness",
        ));
    }
    Ok(recipe)
}

/// The steps with Jumble on need an engine under the log's own menu.
fn menu_match<E: Jumbling>(engine: Option<&E>, log: &Log) -> Result<(), Problem> {
    let Some(jumble) = &log.solve.jumble else { return Ok(()) };
    let at = format!("extensions.{}.identity", jumble::NAME);
    let problem = |code, message: &str| Err(Problem::new(code, Gate::ModelMatch, at, message));
    match engine {
        None => problem(code::ROW_NOT_BUILT, "the steps with Jumble on need the twist menu, and none is pinned here"),
        Some(engine) if engine.identity() != jumble.identity => {
            problem(code::IDENTITY_MISMATCH, "the steps with Jumble on were made under another twist menu")
        }
        Some(_) => Ok(()),
    }
}

/// Where a solve stands at a node: the labels and, while Jumble is on, the poses. The labels are then those from before the
/// crossing, as the session keeps them.
struct Standing<P> {
    labels: Snapshot,
    poses: Option<P>,
}

impl<P: Clone> Clone for Standing<P> {
    fn clone(&self) -> Standing<P> {
        Standing { labels: self.labels.clone(), poses: self.poses.clone() }
    }
}

/// The steps with Jumble on, turned again by the engine.
struct Steps<'a, E: Jumbling> {
    kernel: &'a Kernel,
    engine: &'a E,
    entries: HashMap<&'a str, &'a MoveEntry>,
    /// Each step of the extension by its node.
    acts: HashMap<&'a str, (usize, &'a JumbleAct)>,
    /// The log's rotations as turns of the engine's menu.
    twists: Vec<E::Twist>,
    /// The poses of each exit, while a later crossing starts from it, and that crossing's place in the history.
    exits: HashMap<&'a str, Rc<E::Poses>>,
    wanted: HashMap<&'a str, usize>,
}

impl<'a, E: Jumbling> Steps<'a, E> {
    fn new(kernel: &'a Kernel, engine: &'a E, log: &'a Log, jumble: &'a Jumble) -> Result<Steps<'a, E>, Problem> {
        let twists = jumble.rotations.iter().enumerate().map(|(i, rotation)| {
            let at = format!("extensions.{}.rotations[{i}]", jumble::NAME);
            engine.twist(rotation).map_err(|refusal| moves_problem(refusal.code, at, refusal.message))
        });
        let twists = twists.collect::<Result<_, _>>()?;
        let acts: HashMap<_, _> =
            jumble.steps.iter().enumerate().map(|(i, step)| (step.entry.as_str(), (i, &step.act))).collect();
        let entries = log.moves.iter().map(|entry| (entry.id.as_str(), entry)).collect();
        let mut wanted = HashMap::new();
        for (i, entry) in log.moves.iter().enumerate() {
            if let Some((_, JumbleAct::On(On { from: Some(exit), .. }))) = acts.get(entry.id.as_str()) {
                wanted.insert(exit.as_str(), i);
            }
        }
        Ok(Steps { kernel, engine, entries, acts, twists, exits: HashMap::new(), wanted })
    }

    /// Where the solve stands after the node `entry`, the `i`th of the history, which follows `base`.
    fn take(
        &mut self,
        i: usize,
        entry: &'a MoveEntry,
        base: Standing<Rc<E::Poses>>,
    ) -> Result<Standing<Rc<E::Poses>>, Problem> {
        let Some(&(n, act)) = self.acts.get(entry.id.as_str()) else { return Ok(base) };
        let at = |field: &str| format!("extensions.{}.steps[{n}]{field}", jumble::NAME);
        let same = |field: &str, said: &str, made: &str| {
            let message = "the step differs from what its turns come to";
            let problem = || moves_problem(code::CHECKPOINT_REPLAY, at(field), message);
            (said == made).then_some(()).ok_or_else(problem)
        };
        let refused = |refusal: Refusal| moves_problem(refusal.code, at(""), refusal.message);
        // The reader of the extension saw that each step can stand where it stands.
        let no_poses = || moves_problem(code::CHECKPOINT_REPLAY, at(""), "the poses before this step are not known");
        let Standing { labels, poses } = base;
        match act {
            JumbleAct::On(On { from, letters, word, pre, post }) => {
                same(".pre", pre, labels.digest())?;
                let way = self.way(entry.action.parent().flatten(), from.as_deref(), &at(""))?;
                same(".letters", &letters.to_string(), &way.len().to_string())?;
                let bytes: Vec<u8> = way.iter().flat_map(|letter| letter.to_le_bytes()).collect();
                same(".word", word, &c600_digest::sha256_hex(&bytes))?;
                let root = match from {
                    None => None,
                    Some(exit) => Some(self.exits.get(exit.as_str()).cloned().ok_or_else(no_poses)?),
                };
                let poses = self.engine.enter(root.as_deref(), &way, labels.digest()).map_err(refused)?;
                same(".post", post, self.engine.digest(&poses))?;
                if let Some(exit) = from.as_deref().filter(|exit| self.wanted.get(exit) == Some(&i)) {
                    self.exits.remove(exit);
                }
                Ok(Standing { labels, poses: Some(Rc::new(poses)) })
            }
            JumbleAct::Turn(Turn { rotations, literal, pre, post, .. }) => {
                let poses = poses.ok_or_else(no_poses)?;
                same(".pre", pre, self.engine.digest(&poses))?;
                let word: Vec<_> = rotations.iter().map(|&at| self.twists[at as usize].clone()).collect();
                let (poses, turned) = self.engine.turn(&poses, &word).map_err(refused)?;
                same(".literal", literal, &turned)?;
                same(".post", post, self.engine.digest(&poses))?;
                Ok(Standing { labels, poses: Some(Rc::new(poses)) })
            }
            JumbleAct::Off(Off { letters, word, certificate, pre, post, .. }) => {
                let poses = poses.ok_or_else(no_poses)?;
                same(".pre", pre, self.engine.digest(&poses))?;
                let left = self.engine.leave(self.kernel, &poses).map_err(refused)?;
                same(".letters", &letters.to_string(), &left.letters.to_string())?;
                same(".word", word, &left.word)?;
                if !jumble::same_certificate(certificate, &left.certificate) {
                    let message = "the certificate is not this exit's";
                    return Err(moves_problem(code::CHECKPOINT_REPLAY, at(".certificate"), message));
                }
                same(".post", post, left.state.digest())?;
                if self.wanted.contains_key(entry.id.as_str()) {
                    self.exits.insert(entry.id.as_str(), poses);
                }
                Ok(Standing { labels: left.state, poses: None })
            }
        }
    }

    /// The signed primitives of the turns from the exit `from`, or from the start, to the node `to`, all with Jumble off.
    fn way(&self, to: Option<&str>, from: Option<&str>, at: &str) -> Result<Vec<i32>, Problem> {
        let mut turns = Vec::new();
        let mut node = to;
        while node != from {
            let Some(entry) = node.and_then(|id| self.entries.get(id)) else {
                return Err(moves_problem(code::CHECKPOINT_REPLAY, at, "no way leads to this crossing"));
            };
            if matches!(entry.action, MoveAction::Commit(_) | MoveAction::PartialUndo(_)) {
                turns.push(entry);
            }
            node = entry.action.parent().flatten();
        }
        let mut letters = Vec::new();
        for entry in turns.iter().rev() {
            let (commit, keep) = match &entry.action {
                MoveAction::PartialUndo(undo) => (self.entries.get(undo.entry.as_str()), undo.keep),
                _ => (Some(*entry), u64::MAX),
            };
            let Some(MoveAction::Commit(commit)) = commit.map(|entry| &entry.action) else {
                return Err(moves_problem(code::CHECKPOINT_REPLAY, at, "no commit has this id"));
            };
            let recipe = witness(self.kernel, commit, at)?;
            let word = self.kernel.letters(&recipe).map_err(|r| moves_problem(r.code, at, r.message))?;
            letters.extend_from_slice(&word[..usize::try_from(keep).unwrap_or(usize::MAX).min(word.len())]);
        }
        Ok(letters)
    }
}

/// Replays every node of the move history from the start with its legal witness and returns where the solve stands at the
/// saved cursor: its state and, with Jumble on there, the digest of its poses. A state is kept only while a later node or the
/// saved cursor still needs it.
fn replay<E: Jumbling>(kernel: &Kernel, engine: Option<&E>, log: &Log) -> Result<Standing<String>, Problem> {
    let none = ProtectedSet::none();
    let commits: HashMap<&str, (usize, &Commit)> = log
        .moves
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.action {
            MoveAction::Commit(c) => Some((e.id.as_str(), (i, c))),
            _ => None,
        })
        .collect();
    // The last entry that reads each state; the saved cursor reads its state after the last entry.
    let mut last_use: HashMap<Option<&str>, usize> = HashMap::new();
    for (i, entry) in log.moves.iter().enumerate() {
        if let Some(parent) = entry.action.parent() {
            last_use.insert(parent, i);
        }
    }
    last_use.insert(log.saved.moves.as_deref(), usize::MAX);
    let mut steps = match engine.zip(log.solve.jumble.as_ref()) {
        Some((engine, jumble)) => Some(Steps::new(kernel, engine, log, jumble)?),
        None => None,
    };
    let mut states: HashMap<Option<&str>, Standing<Rc<E::Poses>>> = HashMap::new();
    states.insert(None, Standing { labels: start_state(kernel, log)?, poses: None });

    for (i, entry) in log.moves.iter().enumerate() {
        let at = format!("payload.log.history.moves[{i}]");
        let Some(parent) = entry.action.parent() else { continue };
        let standing = states.get(&parent).cloned().ok_or_else(|| {
            moves_problem(code::CHECKPOINT_REPLAY, at.clone(), "the node's parent state is not known")
        })?;
        let base = &standing.labels;
        let turned = |labels| Standing { labels, poses: None };
        let state = match &entry.action {
            MoveAction::Commit(commit) => {
                if base.digest() != commit.pre {
                    return Err(moves_problem(
                        code::CHECKPOINT_REPLAY,
                        format!("{at}.pre"),
                        "the pre state differs from the replayed state",
                    ));
                }
                let recipe = witness(kernel, commit, &at)?;
                let derivation = kernel.derive(base, &recipe, &none).map_err(|e| kernel_error(e, at.clone()))?;
                let state = derived(derivation, at.clone())?;
                if state.digest() != commit.post {
                    return Err(moves_problem(
                        code::CHECKPOINT_REPLAY,
                        format!("{at}.post"),
                        "the post state differs from the replay of the legal witness",
                    ));
                }
                turned(state)
            }
            MoveAction::PartialUndo(undo) => {
                let Some(&(_, commit)) = commits.get(undo.entry.as_str()) else {
                    return Err(moves_problem(code::CHECKPOINT_REPLAY, format!("{at}.entry"), "no commit has this id"));
                };
                let recipe = witness(kernel, commit, &at)?;
                let letters = kernel.letters(&recipe).map_err(|r| moves_problem(r.code, at.clone(), r.message))?;
                let keep = usize::try_from(undo.keep).unwrap_or(usize::MAX).min(letters.len());
                let mut replay =
                    kernel.replay(base, &none).map_err(|r| moves_problem(r.code, at.clone(), r.message))?;
                for chunk in letters[..keep].chunks(65_536) {
                    let chunk: Vec<i64> = chunk.iter().map(|&m| i64::from(m)).collect();
                    replay.push(&chunk).map_err(|r| moves_problem(r.code, at.clone(), r.message))?;
                }
                let state = derived(replay.finish(), at.clone())?;
                if state.digest() != undo.post {
                    return Err(moves_problem(
                        code::CHECKPOINT_REPLAY,
                        format!("{at}.post"),
                        "the post state differs from the replay of the kept letters",
                    ));
                }
                turned(state)
            }
            MoveAction::Workspace(_) => match &mut steps {
                Some(steps) => steps.take(i, entry, standing)?,
                None => standing,
            },
            MoveAction::Cursor(_) => unreachable!("a cursor action has no parent"),
        };
        if last_use.get(&parent) == Some(&i) {
            states.remove(&parent);
        }
        let id = Some(entry.id.as_str());
        if last_use.contains_key(&id) {
            states.insert(id, state);
        }
    }
    let Standing { labels, poses } = states.remove(&log.saved.moves.as_deref()).ok_or_else(|| {
        Problem::new(code::CHECKPOINT_REPLAY, Gate::Moves, "payload.log.saved.moves", "the saved cursor names no state")
    })?;
    let poses = poses.zip(engine).map(|(poses, engine)| engine.digest(&poses).to_owned());
    Ok(Standing { labels, poses })
}

/// Every embedded macro's witness: it normalizes, its count is the expansion's, and its expansion digest is the
/// signed int32-LE letters' (FP.8).
fn macros(kernel: &Kernel, log: &Log) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (i, m) in log.macros.iter().enumerate() {
        let at = format!("payload.log.macros[{i}]");
        let recipe = match kernel.recipe(&m.steps) {
            Ok(recipe) => recipe,
            Err(refusal) => {
                problems.push(Problem::new(refusal.code, Gate::Macros, format!("{at}.steps"), refusal.message));
                continue;
            }
        };
        let letters = match kernel.letters(&recipe) {
            Ok(letters) => letters,
            Err(refusal) => {
                problems.push(Problem::new(refusal.code, Gate::Macros, format!("{at}.steps"), refusal.message));
                continue;
            }
        };
        let bytes: Vec<u8> = letters.iter().flat_map(|m| m.to_le_bytes()).collect();
        if letters.len() as u64 != m.primitive_count || c600_digest::sha256_hex(&bytes) != m.expansion {
            problems.push(Problem::new(
                code::DIGEST_MISMATCH,
                Gate::Macros,
                format!("{at}.expansion"),
                "the macro's count or expansion digest differs from its witness",
            ));
        }
    }
    problems
}

/// Every embedded script, diagnosed by the editor services and never run. The scripts of the log are each other's
/// digest-pinned dependencies.
fn scripts(log: &Log) -> (Vec<ScriptCheck>, Vec<Problem>) {
    let mut context = ModuleContext::new();
    let mut added = HashSet::new();
    for script in &log.scripts {
        if added.insert(script.source.as_str()) && c600_digest::sha256_hex(script.text.as_bytes()) == script.source {
            context.add_dependency(script.text.as_bytes(), None);
        }
    }
    let mut checks = Vec::new();
    let mut problems = Vec::new();
    for (i, script) in log.scripts.iter().enumerate() {
        let at = format!("payload.log.scripts[{i}]");
        let mut check =
            ScriptCheck { name: script.name.clone(), author: script.author, verdict: None, diagnostics: Vec::new() };
        if c600_digest::sha256_hex(script.text.as_bytes()) != script.source {
            problems.push(Problem::new(
                code::DIGEST_MISMATCH,
                Gate::Scripts,
                format!("{at}.source"),
                "the script's text differs from its source digest",
            ));
            checks.push(check);
            continue;
        }
        let document = Document::open(script.text.as_bytes(), Units::Utf8);
        match diagnose(&document, document.digest(), &context) {
            Ok(diagnosis) => {
                for envelope in &diagnosis.diagnostics {
                    problems.push(Problem::new(
                        envelope.code,
                        Gate::Scripts,
                        format!("{at} {}", script.name),
                        &envelope.summary,
                    ));
                }
                if diagnosis.diagnostics.is_empty() && !matches!(diagnosis.verdict, Verdict::Checked(_)) {
                    problems.push(Problem::new(
                        code::PERSISTENCE_FORMAT,
                        Gate::Scripts,
                        format!("{at} {}", script.name),
                        "the editor gave no verdict for the script",
                    ));
                }
                check.diagnostics = diagnosis.diagnostics;
                check.verdict = Some(diagnosis.verdict);
            }
            Err(envelope) => {
                problems.push(Problem::new(
                    envelope.code,
                    Gate::Scripts,
                    format!("{at} {}", script.name),
                    &envelope.summary,
                ));
                check.diagnostics = vec![envelope];
            }
        }
        checks.push(check);
    }
    (checks, problems)
}
