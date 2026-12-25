//! LX-2's session-level conditions for the fault trials (RTE.42 conditions 1 and 2, RTE.43): each trial runs the
//! same command sequence with a session open, and the fault trials are compared with the control.
//!
//! The session is KN5's command layer over M6's journal (`JournalStore`) on a file-system disk in a fresh folder the
//! caller names (`FsDisk`: the product's disk, with the session lock), with the shell and the headless display. The
//! sequence:
//!
//! 1. the solver previews, presents and commits the word [`BEFORE`] from the shell;
//! 2. the solver invokes the tool's row from the shell (`c600_tools::process::invoke_tool`), and the trial's job, the
//!    process host's job for the tool in the solving profile with the tool's class rows ([`job`]), runs as that
//!    command's program job, `job-<id>`, in the runtime child given by the caller, through the product's own bridge
//!    (`c600_tools::bridge::Bridge`, caller `Runtime`) and boundary onto the layer: a run prepares a preview only
//!    inside a command the solver invoked (finding B2 of the KN5 boundary attack, ONE.34). Its proposal of
//!    SCENARIO.json's runtime word becomes the layer's pending preview before the fault. For `forced_kill` the child's
//!    process is killed inside that perform, the barrier; a native fault fires from the device's hook after the
//!    proposal's answers, and the native loop meets the run's watchdog ([`Trial::deadline`]);
//! 3. the layer builds the run's preview while the host still holds the job; the host then reports the job: the
//!    program's fixed acknowledgement when the run completed, the cut-off's or the fault's code otherwise. The solver
//!    presents and commits the preview from the shell;
//! 4. the solver previews, presents and commits the word [`AFTER`].
//!
//! A trial agrees when the job ends with its expected typed outcome, the solver's command that ran it ends as that
//! outcome says ([`expected_command`]), every solver command of steps 3 and 4 is accepted (the session stays open), the
//! journal's records and the state hash equal the control's, and a reopen of the disk replays the same state hash.
//! RTE.43: "unchanged" concerns the fault's effect, so the control runs the same commands without the fault.
//!
//! A native trial ([`Trial::native`]) runs on the injection device of option (a), `c600-lx2-child`, which the caller
//! passes as the child binary (built with the feature `device` for the native recursion and loop); every other trial
//! runs on the product's child, and each row names its child.
//!
//! Not here: conditions 3 and 4 (the renderer gate, LX-4's echo bar and charter E2 during fault windows), which need
//! the shell's frame loop on the owner's machine.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use c600_command::{CommandLayer, Error as LayerError, HeadlessFrames, Receipt, Secret, Shell, Status, Table};
use c600_digest::sha256_hex;
use c600_kernel::json;
use c600_kernel::{Kernel, ProtectedSet};
use c600_run::boundary::{Boundary, Store as Shown};
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::value::Value;
use c600_runtime::{Job, Killer};
use c600_session::command_store::SessionDisk;
use c600_session::{admission, journal, Fresh, JournalStore};
use c600_tools::bridge::{base, word_args, Bridge};
use c600_tools::process::{self, invoke_tool, ToolCommand};
use c600_tools::tool::{BoundaryClass, Manifest, Tool};

use crate::{observe_trial, Observed, Trial};

/// The word the solver commits before the job.
pub const BEFORE: [i32; 2] = [1, -2];
/// The word the solver commits after the job.
pub const AFTER: [i32; 1] = [3];
/// The name of M6's journal file on the disk.
const JOURNAL: &str = "journal";
/// The per-launch secret of the layer and the shell (a fixed test value).
const SECRET: [u8; 32] = [6; 32];
/// The commit chord.
const COMMIT: &str = "Ctrl+Enter";

/// One trial's session-level record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub trial: Trial,
    pub observed: Observed,
    /// How the solver's command that ran the job ended, in [`expected_command`]'s form.
    pub command: String,
    /// Every solver command after the job was accepted.
    pub open: bool,
    /// The journal's records after the sequence, as canonical JSON.
    pub journal: Vec<String>,
    /// The state hash (`Digest<labels>`) after the sequence.
    pub state: String,
    /// The state hash a reopen of the disk replays.
    pub replayed: Option<String>,
    /// Child processes started over the trial.
    pub spawns: u64,
}

impl SessionRecord {
    /// Whether the record meets RTE.42 conditions 1 and 2 against `control`, the control trial's record.
    pub fn agrees(&self, control: &SessionRecord) -> bool {
        self.observed == self.trial.expected()
            && self.command == expected_command(self.trial)
            && self.open
            && self.replayed.as_deref() == Some(self.state.as_str())
            && self.journal == control.journal
            && self.state == control.state
            && !self.journal.is_empty()
    }
}

/// How the solver's command that runs `trial`'s job must end: `completed` (the program's fixed acknowledgement) when
/// the run completes, `failed <code>` with the cut-off's or the fault's code otherwise.
pub fn expected_command(trial: Trial) -> String {
    match trial.expected() {
        Observed::Completed => "completed".into(),
        Observed::CutOff(code) | Observed::Fault(_, code) => format!("failed {code}"),
        Observed::Other(what) => format!("other: {what}"),
    }
}

/// The solver's command as its receipt ended, in [`expected_command`]'s form; `not reported` when the host did not
/// report the job or the layer no longer held it.
fn command_status(receipt: Option<Receipt>) -> String {
    match receipt.map(|receipt| receipt.status) {
        Some(Status::Completed(_)) => "completed".into(),
        Some(Status::Failed(error)) => format!("failed {}", error.code),
        Some(other) => format!("{other:?}"),
        None => "not reported".into(),
    }
}

/// Reports the job of the solver's command with the run's outcome, as a host does once the run's preview is built: the
/// program's fixed acknowledgement for a run that completed, the cut-off's or the fault's code for one that did not.
/// A run that ended otherwise is not reported, and the solver's commit cancels its job.
fn report(layer: &mut CommandLayer<JournalStore>, command: ToolCommand, observed: &Observed) -> Option<Receipt> {
    match observed {
        Observed::Completed => command.acknowledge(layer),
        Observed::CutOff(code) | Observed::Fault(_, code) => {
            command.finish(layer, Err(LayerError::new(code, observed.describe())))
        }
        Observed::Other(_) => None,
    }
}

/// The trial's program as a tool the built-in column admits, with the 600-cell-Full tool's classes and row.
pub fn tool(trial: Trial) -> Result<(Tool, String), String> {
    let source = trial.source();
    let manifest = Manifest {
        tool: "LX-2 fault program",
        candidate: "LX-2 measurement (never shipped)",
        module: "lx2",
        entry: "work",
        classes: &[BoundaryClass::Analysis, BoundaryClass::Checking],
        rows: &["operation.preview"],
        source_sha256: sha256_hex(source.as_bytes()),
        principle_record: false,
    };
    Ok((Tool::new(&source, manifest)?, source))
}

/// The trial's job as the process host sends a run of `tool` on SCENARIO.json's runtime word
/// (`c600_tools::process::job`): the solving profile and the tool's class rows, so that the child admits the entry in
/// the built-in column as [`tool`] did in this process, with the trial's limits in place of the host's and no summary
/// rows, as in [`Trial::job`]. `source` is the source `tool` was admitted from.
pub fn job(trial: Trial, tool: &Tool, source: &str) -> Job {
    let mut job = process::job(tool, source, &crate::RUNTIME_WORD);
    job.options.limits = trial.limits();
    job.options.record = false;
    job
}

/// The boundary as the run's host, with the forced kill at the barrier: the child is killed right after the first
/// perform has reached the layer.
struct KillAtBarrier<'h> {
    inner: &'h mut dyn Host,
    killer: Option<Killer>,
}

impl Host for KillAtBarrier<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        self.inner.tariff(request)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        let answer = self.inner.perform(request);
        if let Some(killer) = self.killer.take() {
            killer.kill();
        }
        answer
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], site: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        self.inner.sink(sink, value, bytes, site)
    }
}

/// Presents and commits the built preview `id` from the shell; whether the commit was accepted.
fn present_and_commit(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, id: u64) -> bool {
    if HeadlessFrames::after(layer).present(shell, layer, id).is_err() {
        return false;
    }
    matches!(shell.press(layer, COMMIT, false), Ok(Some(receipt)) if matches!(receipt.status, Status::Committed(_)))
}

/// Builds, presents and commits preview `id` from the shell; whether the commit was accepted.
fn commit_preview(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, id: u64) -> bool {
    layer.run_jobs() == 1 && present_and_commit(layer, shell, id)
}

/// Previews, presents and commits `word` from the shell; whether every step was accepted.
fn commit_word(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, word: &[i32]) -> bool {
    match shell.invoke(layer, "operation.preview", word_args(word)) {
        Ok(receipt) => match receipt.status {
            Status::Running(id) => commit_preview(layer, shell, id),
            _ => false,
        },
        Err(_) => false,
    }
}

/// The journal's records in the session folder `folder`, as canonical JSON. Every opening draws its epoch at random, so
/// each record names an epoch by its place in the journal instead, in the IDs of commands too, and leaves out the digest
/// of the command's request, which the epoch goes into. What the command did is in the record itself.
fn journal_rows(folder: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(folder.join(JOURNAL)) else { return Vec::new() };
    let mut epochs = Vec::new();
    let row = |payload: &Vec<u8>| match json::parse(payload) {
        Ok(mut record) => {
            if record.get("record").and_then(json::Value::as_str) == Some("command_epoch") {
                epochs.extend(record.get("epoch").map(json::Value::canonical));
            }
            if let json::Value::Object(fields) = &mut record {
                if let Some(json::Value::Object(transaction)) = fields.get_mut("transaction") {
                    transaction.remove("request");
                }
            }
            record.canonical()
        }
        Err(_) => format!("unparsed {}", sha256_hex(payload)),
    };
    let rows: Vec<String> = journal::scan(&bytes).payloads.iter().map(row).collect();
    let named =
        |row: String| epochs.iter().enumerate().fold(row, |row, (n, epoch)| row.replace(epoch, &format!("<{n}>")));
    rows.into_iter().map(named).collect()
}

/// A new session in `folder`, which must be new or empty: built beside it, published, and opened as every other one.
fn new_session(kernel: &Arc<Kernel>, folder: &Path) -> Result<CommandLayer<JournalStore>, String> {
    let fresh = Fresh::start(folder, admission::SOLVE).map_err(|e| e.to_string())?;
    let begun = JournalStore::fresh(&fresh).and_then(|store| {
        let (table, secret) = (Table::h08(), Secret::fixed(SECRET));
        let layer =
            CommandLayer::new(kernel.clone(), table, secret, store, "lx2", kernel.solved(), ProtectedSet::none());
        layer.recovery().map_or(Ok(()), |error| Err(error.clone()))
    });
    if let Err(error) = begun {
        return Err(fresh.fail(format!("{error:?}")));
    }
    let built = fresh.publish(|| Ok(())).map_err(|e| e.to_string())?;
    let disk = built.open().map_err(|e| e.to_string())?;
    reopened(kernel, disk).map_err(|error| built.not_open(error).to_string())
}

/// The session on `disk`, unless it opens for reading only: then it is not the one that was written.
fn reopened(kernel: &Arc<Kernel>, disk: SessionDisk) -> Result<CommandLayer<JournalStore>, String> {
    let layer = JournalStore::open(Box::new(disk))
        .and_then(|store| CommandLayer::open(kernel.clone(), Table::h08(), Secret::fixed(SECRET), store))
        .map_err(|error| format!("{error:?}"))?;
    match layer.recovery() {
        Some(error) => Err(format!("{error:?}")),
        None => Ok(layer),
    }
}

/// Runs one trial's command sequence against the child binary `runtime`, with the session in `folder`, which must be
/// new or empty.
pub fn run_session_trial(runtime: &Path, kernel: &Arc<Kernel>, folder: &Path, trial: Trial) -> SessionRecord {
    let failed = |observed: Observed, spawns: u64| SessionRecord {
        trial,
        observed,
        command: "not run".into(),
        open: false,
        journal: Vec::new(),
        state: String::new(),
        replayed: None,
        spawns,
    };
    let (tool, source) = match tool(trial) {
        Ok(admitted) => admitted,
        Err(reason) => return failed(Observed::Other(format!("not admitted: {reason}")), 0),
    };
    let mut layer = match new_session(kernel, folder) {
        Ok(layer) => layer,
        Err(error) => return failed(Observed::Other(format!("no session: {error}")), 0),
    };
    // The solver presses commit on the frame that presents the run's preview; ADR-D01.9's settle interval, which holds
    // that press, is c600-command's `tests/settle.rs` concern and not a fault trial's.
    layer.set_settle(Duration::ZERO);
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let (mut rt, started) = crate::start(runtime, trial);
    if let Err(fault) = started {
        return failed(Observed::Fault(fault.kind, fault.code()), rt.spawns());
    }
    let mut open = commit_word(&mut layer, &mut shell, &BEFORE);
    let command = match invoke_tool(&mut shell, &mut layer, &tool, &crate::RUNTIME_WORD) {
        Ok(command) => command,
        Err(reason) => {
            let spawns = rt.spawns();
            rt.stop();
            return failed(Observed::Other(format!("the tool's command: {reason}")), spawns);
        }
    };
    let (run, read) = (command.run(), base(&command.job.revision));
    let killer = if trial == Trial::ForcedKill { rt.killer() } else { None };
    let job = job(trial, &tool, &source);
    let (result, preview) = {
        let mut bridge = Bridge::new(&mut layer, &run);
        let mut shown = Shown::default();
        let result = {
            let mut boundary = Boundary::new(&mut bridge, &mut shown, tool.context(&run, &read));
            let mut host = KillAtBarrier { inner: &mut boundary, killer };
            rt.run(&job, &mut host, Some(trial.deadline()))
        };
        let preview = bridge.sent.iter().find_map(|sent| match sent.receipt.status {
            Status::Running(id) => Some(id),
            _ => None,
        });
        (result, preview)
    };
    let observed = observe_trial(trial, result);
    // The run's preview is built only while the host holds the job, and a commit cancels the job, so the host reports
    // the job between the two.
    let built = preview.is_some() && layer.run_jobs() == 1;
    let command = command_status(report(&mut layer, command, &observed));
    open &= built && preview.is_some_and(|id| present_and_commit(&mut layer, &mut shell, id));
    open &= commit_word(&mut layer, &mut shell, &AFTER);
    let spawns = rt.spawns();
    rt.stop();
    let state = layer.snapshot().digest().to_owned();
    drop(layer);
    // The journal as the sequence left it: a reopen journals its own fresh epoch.
    let journal = journal_rows(folder);
    let replayed = std::path::absolute(folder)
        .ok()
        .and_then(|folder| SessionDisk::existing(&folder).ok())
        .and_then(|disk| reopened(kernel, disk).ok())
        .map(|layer| layer.snapshot().digest().to_owned());
    SessionRecord { trial, observed, command, open, journal, state, replayed, spawns }
}

/// The session-level records as a JSON array for the trial record, each row against `records[0]`, the control. The
/// journal is named by its row count and the SHA-256 of its rows joined by newlines; the folder is never named.
pub fn sessions_json(records: &[SessionRecord]) -> String {
    let Some(control) = records.iter().find(|r| r.trial == Trial::Control) else { return "[]".into() };
    let rows: Vec<String> = records
        .iter()
        .map(|r| {
            format!(
                "    {{\"trial\": \"{}\", \"child\": \"{}\", \"observed\": \"{}\", \"command\": \"{}\", \"open\": {}, \"journal_rows\": {}, \"journal_sha256\": \"{}\", \"state\": \"{}\", \"replayed_equal\": {}, \"agrees_with_control\": {}}}",
                r.trial.name(),
                if r.trial.native() { "injection device" } else { "product" },
                r.observed.describe().replace(['"', '\\'], "_"),
                r.command.replace(['"', '\\'], "_"),
                r.open,
                r.journal.len(),
                sha256_hex(r.journal.join("\n").as_bytes()),
                r.state,
                r.replayed.as_deref() == Some(r.state.as_str()),
                r.agrees(control)
            )
        })
        .collect();
    format!("[\n{}\n  ]", rows.join(",\n"))
}

/// Whether every session-level record agrees with the control among them; true when none ran, false when records ran
/// without a control.
pub fn all_agree(records: &[SessionRecord]) -> bool {
    match records.iter().find(|r| r.trial == Trial::Control) {
        Some(control) => records.iter().all(|r| r.agrees(control)),
        None => records.is_empty(),
    }
}
