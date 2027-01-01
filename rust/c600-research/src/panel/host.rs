//! The research host that serves the panel's rows: it takes each row's program job from the command layer, answers it
//! from its own data and reports the output, and it gives the panel a row's answer with charter D2's state.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use c600_archive::bindings::{
    Availability as Preflight, Binding, Bindings, CheckedAs, FilePin, Host as PreflightHost, InputState, Reason,
};
use c600_archive::bundle::export_check_bundle;
use c600_archive::import::{import_archive_until, GrantedFile, GrantedFiles, ImportReport};
use c600_archive::{Discriminator, ImportTable, ImportTableRef, Limits, LimitsRef};
use c600_checkers::engines::Loaded;
use c600_command::{
    code, CancelReason, CommandLayer, Error, JobOutput, Overlay, Profile, ProgramJob, Receipt, RecordValue, Revision,
    Status, Store,
};
use c600_evidence::obligation::{translate, SymbolTable};
use c600_evidence::{Statement, StatementId};
use c600_session::persist::codec::{canonical, Json};
use c600_session::persist::record::identity_json;
use c600_session::persist::run::{codes as run_codes, Record, Reproduction};

use super::files::saved::{self, Lost, Parts, Saved};
use super::files::{checkpoint, Grant};
use super::rows::{self, MODULE, ROWS};
use super::wire::{
    arg_map, arg_nat, arg_opt_text, arg_sha, arg_text, arg_texts, int, json_of, list, object, revision_json, sha,
    texts, utf8,
};
use crate::claims::{self, By, HeldRun, Started};
use crate::job::{codes as job_codes, Budget, Cancel, Check, CheckJob, CheckRun, Granted, Pinned};
use crate::record::{certificate_name, kind_from, provenance, sources};
use std::sync::{Arc, OnceLock};

/// The answers a host keeps; an older one is gone (`KN5:stale.result_gone`), and its row is asked again.
pub const ANSWERS: usize = 64;

/// The name of a run's workspace record before the run's SHA-256.
const RUN_RECORD: &str = "research.run/";

/// FP.17's block of a claim's record: as [`provenance`], but made by the rules of [`claims`] in the job of `row`.
fn claim_provenance(row: &str) -> Json {
    let source = c600_digest::sha256_hex(include_bytes!("../claims.rs"));
    let producer = object(vec![
        ("kind", Json::text("program")),
        ("module", object(vec![("role", Json::text("source")), ("sha256", Json::text(&source))])),
        ("entry", Json::text(row)),
    ]);
    let mut block = provenance();
    if let Json::Object(fields) = &mut block {
        fields.insert("producer".to_owned(), producer);
    }
    block
}

/// A published import: its report, which holds the granted members' bytes, and its files' names and digests.
pub(super) struct Import {
    pub(super) report: ImportReport,
    entry: Json,
}

/// A check run the host holds, with the claim group or the solver's own claim it was asked for.
pub(super) struct RunEntry {
    /// The SHA-256 of the run record's bytes, the run's name on the panel.
    pub(super) sha: String,
    pub(super) group: Option<String>,
    /// The claim of the solver's own that it was started from, with the text that the claim had then and who started it.
    pub(super) claim: Option<claims::Start>,
    /// The claim group it was recorded with, when a reopen could not confirm that claim. `group` is then none, and the
    /// record keeps the name, so a later reopen that has the files again confirms it.
    lost: Option<String>,
    order: i64,
    pub(super) run: Evidence,
}

/// What the host holds of a run.
pub(super) enum Evidence {
    /// The host ran it itself since it opened: its reports are the checker's own.
    Live(Box<CheckRun>),
    /// The session's records hold it from an earlier launch. A record is no evidence, so no verdict is read from it until
    /// the host has run it again (`research.run.reproduce`). `code` says what is not there: the run's result
    /// (`KN5:stale.result_gone`), or also an input it needs to run again (`LG4:input.repro_input_missing`).
    Recorded { record: Box<Record>, bytes: Vec<u8>, code: &'static str },
}

impl RunEntry {
    pub(super) fn live(&self) -> Option<&CheckRun> {
        match &self.run {
            Evidence::Live(run) => Some(run),
            Evidence::Recorded { .. } => None,
        }
    }

    pub(super) fn record(&self) -> &Record {
        match &self.run {
            Evidence::Live(run) => run.record(),
            Evidence::Recorded { record, .. } => record,
        }
    }

    /// What the session keeps of one start of the run: its number, and the claim group or the claim it was started for.
    fn started(&self) -> Json {
        let mut fields = vec![
            ("group", super::wire::opt_text(self.group.as_deref().or(self.lost.as_deref()))),
            ("order", Json::Int(self.order)),
        ];
        fields.extend(self.claim.as_ref().map(|start| ("claim", start.json())));
        object(fields)
    }
}

/// A reproduction of a run the host made.
pub(super) struct ReproEntry {
    pub(super) run: String,
    pub(super) answer: Reproduction,
}

/// An export the host wrote, or refused.
pub(super) struct ExportEntry {
    pub(super) row: &'static str,
    /// The exported statement's SHA-256, or the bundle's record names.
    pub(super) subject: Json,
    pub(super) destination: String,
    /// The SHA-256 of the bytes written, or the refusal's code.
    pub(super) result: Result<String, &'static str>,
}

/// A row's answer as a job reported it.
struct Stored {
    command: String,
    request: String,
    research: String,
    value: Json,
    digest: String,
}

/// What a row's job did: its answer, and the workspace records it writes (a workspace row's only).
pub(super) struct Done {
    pub(super) answer: Json,
    pub(super) records: Vec<(String, Json)>,
}

impl Done {
    pub(super) fn answer(answer: Json) -> Done {
        Done { answer, records: Vec::new() }
    }
}

/// Charter D2's state of a row's answer on the panel (RPI.13; ONE.12's stale and pending displays).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum D2 {
    /// The answer was computed at the head revision from the research data the host holds now.
    Current,
    /// As `Current`, with nothing to list.
    Empty,
    /// The row's job is queued or running.
    Loading { job: Option<u64> },
    /// The row was refused because its lane or the session was busy.
    Busy { code: &'static str },
    /// The answer was computed at revision `at`, which is no longer the head, or from research data the host has
    /// changed since (`research_moved`). A job a commit cancelled before it answered is stale with no answer.
    Stale { at: Option<Revision>, research_moved: bool },
    /// The row was refused or failed with `code`, or its answer is gone (`KN5:stale.result_gone`).
    Error { code: &'static str },
}

/// A row's answer as the panel reads it: the receipt's status name, its D2 state, and the answer the host reported,
/// `{row, revision, research, answer}`, when the row completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub status: &'static str,
    pub state: D2,
    pub answer: Option<Json>,
}

/// Borrowed or owned engines held by a [`Host`].
pub(super) enum EngineHold<'a> {
    Borrowed(&'a Loaded),
    Owned(Loaded),
}

impl EngineHold<'_> {
    pub(super) fn get(&self) -> &Loaded {
        match self {
            EngineHold::Borrowed(loaded) => loaded,
            EngineHold::Owned(loaded) => loaded,
        }
    }
}

/// The research host of the panel's rows.
pub struct Host<'a> {
    pub(super) loaded: EngineHold<'a>,
    pub(super) grant: Grant,
    pub(super) bindings: Bindings,
    pub(super) table: ImportTable,
    pub(super) imports: Vec<Import>,
    pub(super) runs: Vec<RunEntry>,
    pub(super) reproductions: Vec<ReproEntry>,
    pub(super) exports: Vec<ExportEntry>,
    /// The records of the solver's own claims as the command layer has them, so that a job reads them without it.
    pub(super) own: claims::Records,
    /// Of each of them, its version and the workspace revision at which the host saw it first, no earlier than its write.
    seen: BTreeMap<String, (u64, u64)>,
    /// The runs whose record did not read when the session was reopened.
    torn: BTreeSet<String>,
    answers: BTreeMap<u64, Stored>,
    pinned: BTreeMap<String, u64>,
    origin: OnceLock<(String, u64)>,
    owner: Arc<()>,
    cancel: Cancel,
    /// Where the imports and the runs' inputs are kept, once [`Host::restore`] named it, and what it restored.
    saved: Option<Saved>,
    restored: Json,
    /// The number the next run is recorded under, so that a reopen lists the runs in the order they ran.
    next_run: i64,
    pending: Pending,
}

/// Nothing here is visible to a read until the invocation wins publication.
#[derive(Default)]
struct Pending {
    import: Option<Import>,
    run: Option<RunEntry>,
    reproduction: Option<ReproEntry>,
    revive: Option<(String, Box<CheckRun>)>,
    export: Option<ExportEntry>,
    bytes: Option<Vec<u8>>,
    files: Vec<Vec<u8>>,
    /// The files that the job has prepared already.
    parts: Parts,
    /// The version of the claim's record that the job read and is about to write over; 0 when there was none.
    over: u64,
}

/// A job the host ran and has not reported yet.
pub struct Computed {
    owner: Arc<()>,
    job: ProgramJob,
    grant: u64,
    pending: Pending,
    done: Result<Done, Error>,
}

// Match the layer's token-free, budgeted program envelope (CommandLayer::request).
// In particular, two equal commands with different arguments are different invocations.
fn request(job: &ProgramJob) -> Option<String> {
    let mut fields = vec![
        ("session", Json::text(&job.revision.session)),
        ("epoch", Json::Int(job.revision.epoch as i64)),
        ("caller", json_of(&job.caller.to_json().canonical())?),
        ("command", Json::text(&job.command)),
        ("row", Json::text(&job.row)),
        ("args", json_of(&job.args.canonical())?),
        ("token", Json::Null),
        ("budget", json_of(&job.budget.to_json().canonical())?),
    ];
    if !job.inputs.is_empty() {
        fields.push(("inputs", list(job.inputs.iter().map(|v| Json::text(&c600_digest::sha256_hex(v))))));
    }
    let value = kernel_value!(object(fields)).ok()?;
    Some(c600_digest::sha256_hex(value.canonical().as_bytes()))
}

impl Host<'static> {
    /// A host that owns its engines, suitable for moving off the frame thread.
    pub fn owned(loaded: Loaded, grant: Grant) -> Host<'static> {
        Host::with_engines(EngineHold::Owned(loaded), grant)
    }
}

impl<'a> Host<'a> {
    /// A host with the borrowed engines and the user's file grant, holding no import, run or export yet; its claim
    /// bindings are `c600-archive`'s edition 1.
    pub fn new(loaded: &'a Loaded, grant: Grant) -> Host<'a> {
        Host::with_engines(EngineHold::Borrowed(loaded), grant)
    }

    fn with_engines(loaded: EngineHold<'a>, grant: Grant) -> Host<'a> {
        Host {
            loaded,
            grant,
            bindings: Bindings::edition_1(),
            table: ImportTable::edition_1(),
            imports: Vec::new(),
            runs: Vec::new(),
            reproductions: Vec::new(),
            exports: Vec::new(),
            own: claims::Records::new(),
            seen: BTreeMap::new(),
            torn: BTreeSet::new(),
            answers: BTreeMap::new(),
            cancel: Cancel::new(),
            saved: None,
            restored: Json::Null,
            next_run: 1,
            pending: Pending::default(),
            pinned: BTreeMap::new(),
            origin: OnceLock::new(),
            owner: Arc::new(()),
        }
    }

    /// The host's file grant, to add files to it while the host is open. A changed grant is changed research data, so
    /// the answers made before are stale.
    pub fn grant_mut(&mut self) -> &mut Grant {
        &mut self.grant
    }

    /// The host's file grant.
    pub fn grant(&self) -> &Grant {
        &self.grant
    }

    /// Serves the rows of [`ROWS`] on `layer`, each with the entry of its own ID in [`MODULE`]. A session of another
    /// profile than `research` is refused with `LG3:capability.grant_mismatch` (draft), and a table without one of the
    /// rows with `KN5:input.unknown_row`; either refusal serves nothing.
    pub fn serve<S: Store>(&self, layer: &mut CommandLayer<S>) -> Result<(), Error> {
        if layer.profile() != Profile::Research {
            let detail = "the research panel's rows are served only in a session of the research profile";
            return Err(Error::new(run_codes::GRANT_MISMATCH, detail));
        }
        if let Some(row) = ROWS.iter().find(|row| layer.table().row(row.id).is_none()) {
            return Err(Error::new(code::UNKNOWN_ROW, format!("the session's table has no row `{}`", row.id)));
        }
        let origin = (layer.revision().session.clone(), layer.revision().epoch);
        if self.origin.get_or_init(|| origin.clone()) != &origin {
            return Err(Error::new(run_codes::GRANT_MISMATCH, "another research session"));
        }
        for row in &ROWS {
            layer.serve_row(row.id, Overlay { module: MODULE.to_owned(), entry: row.id.to_owned() })?;
        }
        Ok(())
    }

    /// Stops loading, a file operation or a check at its next cancellation point (KN7.6).
    /// After any job that ran while the handle was set, the host takes a fresh one: a stop set while a read ran stops
    /// nothing, and a handle taken before that is spent.
    pub fn stopper(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Makes `cancel` the handle of [`Host::stopper`], so that another thread holds it before the job starts.
    pub fn set_stopper(&mut self, cancel: Cancel) {
        if let Some(saved) = &mut self.saved {
            saved.set_stopper(&cancel);
        }
        self.cancel = cancel;
    }

    /// The SHA-256 of the host's research data: its grant, the imports it published, the runs and reproductions it
    /// made, the exports it wrote or refused and the solver's own claims. An answer made from other research data is
    /// stale.
    pub fn research(&self) -> String {
        let imports = self.imports.iter().map(|import| {
            let members = import.report.members.iter().filter(|m| m.present).map(|m| Json::text(&m.name));
            object(vec![("manifest", Json::text(&import.report.manifest_sha256)), ("members", list(members))])
        });
        let reproductions = self.reproductions.iter().map(|entry| {
            object(vec![("run", Json::text(&entry.run)), ("answer", super::answers::reproduction_json(&entry.answer))])
        });
        let exports = self.exports.iter().map(super::answers::export_json);
        // The version counts every write of a record, so it says as much as its bytes. Without a claim nothing is said of
        // them, and the digest is the one that a session had before there were claims.
        let own = self.own.iter().map(|(name, record)| {
            object(vec![("record", Json::text(name)), ("version", int(record.version as usize))])
        });
        let own: Vec<Json> = own.collect();
        let mut data = vec![
            ("grant", self.grant.json()),
            ("imports", list(imports)),
            (
                "runs",
                list(self.runs.iter().map(|entry| {
                    object(vec![
                        ("run", Json::text(&entry.sha)),
                        ("group", super::wire::opt_text(entry.group.as_deref())),
                    ])
                })),
            ),
            ("reproductions", list(reproductions)),
            ("exports", list(exports)),
        ];
        if !own.is_empty() {
            data.push(("own", list(own)));
        }
        sha(&object(data))
    }

    /// Takes every queued program job from `layer` and runs those of [`MODULE`]; the jobs of other entries are
    /// returned untouched, for their own host to run.
    pub fn run_pending<S: Store>(&mut self, layer: &mut CommandLayer<S>) -> Vec<ProgramJob> {
        let mut foreign = Vec::new();
        while let Some(job) = layer.take_program_job() {
            if let Err(job) = self.run(layer, job) {
                foreign.push(job);
            }
        }
        foreign
    }

    /// Runs one program job of [`MODULE`] and reports its output to `layer`: [`Host::compute`], then [`Host::finish`]. A
    /// job of another entry is given back.
    pub fn run<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        job: ProgramJob,
    ) -> Result<Option<Receipt>, ProgramJob> {
        self.compute(job).map(|computed| self.finish(layer, computed))
    }

    /// Runs one program job of [`MODULE`] without reporting it: [`Host::finish`] must follow before any other call. A job
    /// that the layer ended meanwhile (`job.stop`, KN7.6) then leaves nothing: no answer, no import, no run and no
    /// record, so the earlier results stay.
    pub fn compute(&mut self, job: ProgramJob) -> Result<Computed, ProgramJob> {
        if job.overlay.module != MODULE
            || job.overlay.entry != job.row
            || !ROWS.iter().any(|row| row.id == job.row && row.kind == job.kind)
            || !self.belongs(&job.revision)
        {
            return Err(job);
        }
        let args = json_of(&job.args.canonical()).unwrap_or(Json::Null);
        let done = checkpoint(&self.cancel).and_then(|()| self.dispatch(&job, &args));
        Ok(Computed {
            owner: self.owner.clone(),
            grant: self.grant.generation(),
            job,
            pending: std::mem::take(&mut self.pending),
            done,
        })
    }

    fn belongs(&self, rev: &Revision) -> bool {
        self.origin.get().is_some_and(|(session, epoch)| session == &rev.session && *epoch == rev.epoch)
    }

    pub fn finish<S: Store>(&mut self, layer: &mut CommandLayer<S>, computed: Computed) -> Option<Receipt> {
        self.finish_if(layer, computed, |_| true)
    }

    /// The worker arbitrates cancellation once, after all reversible preparation, before
    /// publishing a file, import index or workspace completion. `publish` is told whether there is anything to publish:
    /// not when the job failed. A losing job publishes nothing, and no job that did not complete leaves a file.
    pub fn finish_if<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        computed: Computed,
        publish: impl FnOnce(bool) -> bool,
    ) -> Option<Receipt> {
        let Computed { owner, job, grant, pending, mut done } = computed;
        if !Arc::ptr_eq(&owner, &self.owner)
            || layer.profile() != Profile::Research
            || !self.belongs(layer.revision())
            || layer.table().row(&job.row)?.overlay.as_ref() != Some(&job.overlay)
        {
            return None;
        }
        let live = layer
            .live_jobs()
            .into_iter()
            .find(|j| j.id == job.job && j.running && j.command == job.command && j.row == job.row);
        if self.cancel.is_cancelled() && live.is_none() {
            self.set_stopper(Cancel::new());
        }
        let live = live?;
        if request(&job).as_deref() != Some(&live.request) {
            return None;
        }

        if grant != self.grant.generation() {
            done = Err(Error::new(code::NOT_GRANTED, "research grant changed before publication"));
        }
        let mut staged = None;
        let mut parts = pending.parts;
        if let Ok(result) = &mut done {
            let prepare = (|| {
                checkpoint(&self.cancel)?;
                for (name, _) in result.records.iter().filter(|(name, _)| name.starts_with(claims::RECORD)) {
                    if layer.records().get(name).map_or(0, |record| record.version) != pending.over {
                        let detail = format!("`{name}` was written since the host read the claims; ask once more");
                        return Err(Error::new(code::REVISION_CHANGED, detail));
                    }
                }
                if let Some(saved) = &self.saved {
                    for bytes in &pending.files {
                        saved.input(&mut parts, bytes)?;
                    }
                    if let Some(entry) = &pending.run {
                        let same = self.runs.iter().filter(|other| other.sha == entry.sha);
                        let history = list(same.chain(std::iter::once(entry)).map(|entry| {
                            let mut start = entry.started();
                            if let Json::Object(fields) = &mut start {
                                fields.insert("run".into(), Json::text(&entry.sha));
                            }
                            start
                        }));
                        let key = saved.occurrences(&mut parts, &history)?;
                        if let Json::Object(fields) = &mut result.records[0].1 {
                            fields.insert("occurrences".into(), Json::text(&key));
                        }
                    }
                }
                if let (Some(export), Some(bytes)) = (&pending.export, &pending.bytes) {
                    staged = Some(self.grant.stage(&export.destination, bytes, &self.cancel, &mut parts.made)?);
                }
                Ok::<_, Error>(())
            })();
            if let Err(error) = prepare {
                done = Err(error);
            }
        }
        if !publish(done.is_ok()) {
            self.set_stopper(Cancel::new());
            return None;
        }
        if self.cancel.is_cancelled() {
            self.set_stopper(Cancel::new());
            let stopped = parts.made.fail(Error::new(code::BY_USER, "research job stopped"));
            return layer.finish_program_job_with(job.job, Err(stopped));
        }
        let marks = (self.runs.len(), self.reproductions.len(), self.exports.len());
        // Whether an import was added, and the same one from before that it took the place of, as in the saved list.
        let mut imported = None;
        if let Some(export) = pending.export {
            if done.is_ok() || export.result.is_err() {
                self.exports.push(export);
            }
        }
        let mut research = String::new();
        let mut kept = None;
        let output = done.and_then(|done| {
            if let Some(entry) = pending.run {
                self.runs.push(entry);
            }
            if let Some(entry) = pending.reproduction {
                self.reproductions.push(entry);
            }
            if let Some(entry) = pending.import {
                let same = self.imports.iter().position(|import| import.entry == entry.entry);
                imported = Some(same.map(|at| (at, self.imports.remove(at))));
                self.imports.push(entry);
            }
            let mut records = BTreeMap::new();
            let block = match job.row.as_str() {
                row @ (rows::CLAIM_MAKE | rows::CLAIM_EDIT) => claim_provenance(row),
                _ => provenance(),
            };
            let block = String::from_utf8(canonical(&block)).unwrap_or_default();
            for (name, payload) in done.records {
                let value = RecordValue { payload: kernel_value!(payload)?, provenance: block.clone() };
                if name.starts_with(claims::RECORD) {
                    // As the layer will have it; what it has in the end is read below.
                    let record = self.own.entry(name.clone()).or_default();
                    record.version += 1;
                    record.value = Some(value.clone().into());
                }
                records.insert(name, value);
            }
            research = self.research();
            let value = object(vec![
                ("row", Json::text(&job.row)),
                ("revision", revision_json(&job.revision)),
                ("research", Json::text(&research)),
                ("answer", done.answer),
            ]);
            let output = JobOutput { value: kernel_value!(value)?, views: Vec::new(), records };
            kept = Some((value, output.digest()));
            if let Some(file) = staged {
                file.publish(&mut parts.made)?;
            }
            if let Some(saved) = &self.saved {
                let import = self.imports.last().filter(|_| imported.is_some());
                saved.publish(&mut parts, import.map(|import| &import.entry))?;
            }
            Ok(output)
        });
        let output = output.map_err(|error| parts.made.fail(error));
        let mut receipt = layer.finish_program_job_with(job.job, output);
        self.see_own(layer);
        match receipt.as_mut().map(|r| &mut r.status) {
            // A record whose fate is unknown may be in the journal, and then it names these files.
            Some(Status::Completed(_) | Status::UnknownOutcome) => match &mut self.saved {
                Some(saved) => {
                    let import = self.imports.last().filter(|_| imported.is_some());
                    saved.keep(&mut parts, import.map(|import| &import.entry));
                }
                None => parts.made.keep(),
            },
            // The journal did not take the record.
            Some(Status::Failed(error) | Status::Refused(error)) => *error = parts.made.fail(error.clone()),
            _ => {}
        }
        if let (Some(Status::Completed(_)), Some((value, digest))) = (receipt.as_ref().map(|r| &r.status), kept) {
            if self.runs.len() > marks.0 {
                self.next_run = self.next_run.saturating_add(1);
            }
            if let Some((sha, live)) = pending.revive {
                for entry in self
                    .runs
                    .iter_mut()
                    .filter(|e| e.sha == sha && matches!(e.run, Evidence::Recorded { code: code::RESULT_GONE, .. }))
                {
                    entry.run = Evidence::Live(live.clone());
                }
            }
            self.pinned.insert(job.row, job.job);
            self.answers
                .insert(job.job, Stored { research, value, digest, command: job.command, request: live.request });
            while self.answers.len() > ANSWERS {
                let id = self.answers.keys().find(|id| !self.pinned.values().any(|v| v == *id)).copied()?;
                self.answers.remove(&id);
            }
        } else {
            if let Some(same) = imported {
                self.imports.pop();
                if let Some((at, import)) = same {
                    self.imports.insert(at, import);
                }
            }
            self.runs.truncate(marks.0);
            self.reproductions.truncate(marks.1);
            if self.exports.last().is_some_and(|e| e.result.is_ok()) {
                self.exports.truncate(marks.2);
            }
        }
        receipt
    }

    fn dispatch(&mut self, job: &ProgramJob, args: &Json) -> Result<Done, Error> {
        match job.row.as_str() {
            rows::INVENTORY => self.inventory(args).map(Done::answer),
            rows::CLAIMS => self.claims(args).map(Done::answer),
            rows::REPORT => self.report(args).map(Done::answer),
            rows::WORD => self.word(args).map(Done::answer),
            rows::RUNS => self.runs_answer(args).map(Done::answer),
            rows::OBLIGATIONS => self.obligations(args).map(Done::answer),
            rows::IMPORT => self.import(args),
            rows::CHECK => self.check(args, job),
            rows::REPRODUCE => self.reproduce(args),
            rows::BUNDLE => self.bundle(args),
            rows::OBLIGATION => self.obligation(args),
            rows::CLAIM_MAKE => self.make_claim(args, job),
            rows::CLAIM_EDIT => self.edit_claim(args),
            other => Err(Error::new(code::ROW_NOT_BUILT, format!("the research host has no entry for `{other}`"))),
        }
    }

    /// A row's answer as the panel reads it: `receipt`'s current outcome in `layer` (the shell's outcome lookup),
    /// with the answer the host reported for it. A completed answer is current while its revision is the head and the
    /// research data is unchanged; a result reference whose digest is not the host's answer is gone.
    pub fn read<S: Store>(&self, layer: &CommandLayer<S>, receipt: &Receipt) -> Read {
        let (status, state, stored) = self.find(layer, receipt);
        Read { status, state, answer: stored.map(|stored| stored.value.clone()) }
    }

    /// [`Host::read`]'s status name and state alone.
    pub fn state<S: Store>(&self, layer: &CommandLayer<S>, receipt: &Receipt) -> (&'static str, D2) {
        let (status, state, _) = self.find(layer, receipt);
        (status, state)
    }

    fn find<S: Store>(&self, layer: &CommandLayer<S>, receipt: &Receipt) -> (&'static str, D2, Option<&Stored>) {
        let gone = ("unknown_outcome", D2::Error { code: code::RESULT_GONE }, None);
        if layer.profile() != Profile::Research || !self.belongs(layer.revision()) {
            return gone;
        }
        let Some(now) = layer.outcome(&receipt.command, &receipt.request) else {
            return gone;
        };
        let status = now.status.name();
        let (state, stored) = match &now.status {
            Status::Accepted | Status::Running(_) => (D2::Loading { job: now.job }, None),
            Status::Completed(completion) => {
                let stored = completion
                    .result
                    .as_ref()
                    .and_then(|result| Some((result, self.answers.get(&result.job?)?)))
                    .filter(|(result, stored)| {
                        stored.digest == result.digest
                            && stored.command == receipt.command
                            && stored.request == receipt.request
                    });
                match stored {
                    None => (D2::Error { code: code::RESULT_GONE }, None),
                    Some((_, stored)) => {
                        let research_moved = stored.research != self.research();
                        let state = if completion.revision != *layer.revision() || research_moved {
                            D2::Stale { at: Some(completion.revision.clone()), research_moved }
                        } else if empty(stored.value.get("answer")) {
                            D2::Empty
                        } else {
                            D2::Current
                        };
                        (state, Some(stored))
                    }
                }
            }
            Status::Refused(error) | Status::Failed(error) if error.code.contains(":busy.") => {
                (D2::Busy { code: error.code }, None)
            }
            Status::Refused(error) | Status::Failed(error) => (D2::Error { code: error.code }, None),
            Status::Cancelled(CancelReason::ReplacedRevision | CancelReason::Superseded(_)) => {
                (D2::Stale { at: None, research_moved: false }, None)
            }
            Status::Cancelled(CancelReason::ByUser) => (D2::Error { code: code::BY_USER }, None),
            Status::Cancelled(CancelReason::Budget) => (D2::Error { code: code::BUDGET_CEILING }, None),
            Status::Committed(_) | Status::UnknownOutcome => (D2::Error { code: code::RESULT_GONE }, None),
        };
        (status, state, stored)
    }

    // ------------------------------------------------------------------------------------------------ a reopen

    /// Keeps the session's imports and its runs' inputs in `folder` from now on, and takes back what it holds of an earlier
    /// launch: each listed import is read and validated again as a new one is, and each run record of `layer` that this
    /// host wrote is listed as recorded, which is no evidence until the run is reproduced. An import whose files are gone
    /// or changed, and a record that is not this host's or does not read, is not restored; [`Host::restored`] names it.
    /// A host is restored once, before its first job.
    pub fn restore<S: Store>(&mut self, layer: &CommandLayer<S>, folder: &Path) {
        if layer.profile() != Profile::Research || !self.belongs(layer.revision()) || self.saved.is_some() {
            return;
        }
        self.see_own(layer);
        let (saved, error) = Saved::open(folder, &self.cancel);
        let import = |manifest: Json, lost: Option<Lost>| {
            let Lost { code, missing } = match lost {
                None => return object(vec![("manifest", manifest), ("state", Json::text("restored"))]),
                Some(lost) => lost,
            };
            object(vec![
                ("manifest", manifest),
                ("state", Json::text("not_available")),
                ("code", Json::text(code)),
                ("missing", texts(&missing)),
            ])
        };
        let mut imports = Vec::new();
        if let Some(error) = error {
            imports.push(import(Json::Null, Some(Lost { code: error.code, missing: Vec::new() })));
        }
        for entry in saved.imports().to_vec() {
            if self.cancel.is_cancelled() {
                return;
            }
            let manifest = entry.get("manifest").cloned().unwrap_or(Json::Null);
            let read = saved
                .files(&entry)
                .and_then(|files| self.archive(files).map_err(|error| Lost { code: error.code, missing: Vec::new() }));
            match read {
                Ok(report) => {
                    self.imports.push(Import { report, entry });
                    imports.push(import(manifest, None));
                }
                Err(lost) => imports.push(import(manifest, Some(lost))),
            }
        }
        let mut runs = Vec::new();
        let mut recorded = Vec::new();
        for (name, held) in layer.records() {
            if self.cancel.is_cancelled() {
                return;
            }
            let (Some(sha), Some(value)) = (name.strip_prefix(RUN_RECORD), &held.value) else { continue };
            match self.recorded(&saved, sha, value) {
                Ok(entries) => recorded.extend(entries),
                Err(code) => {
                    self.torn.insert(sha.to_owned());
                    runs.push(object(vec![
                        ("run", Json::text(sha)),
                        ("state", Json::text("not_available")),
                        ("code", Json::text(code)),
                    ]));
                }
            }
        }
        recorded.sort_by_key(|entry| entry.order);
        self.next_run = recorded.last().map_or(1, |entry| entry.order.saturating_add(1));
        for entry in recorded {
            let Evidence::Recorded { code, .. } = &entry.run else { unreachable!() };
            let state = if *code == code::RESULT_GONE { "recorded" } else { "not_available" };
            let mut run =
                vec![("run", Json::text(&entry.sha)), ("state", Json::text(state)), ("code", Json::text(code))];
            run.extend(entry.lost.as_deref().map(|group| ("lost_claim", Json::text(group))));
            runs.push(object(run));
            self.runs.push(entry);
        }
        self.saved = Some(saved);
        self.restored = object(vec![("imports", list(imports)), ("runs", list(runs))]);
    }

    /// Reads the solver's own claims from `layer` again: those whose record it wrote since.
    fn see_own<S: Store>(&mut self, layer: &CommandLayer<S>) {
        let records = layer.records();
        self.own.retain(|name, held| records.get(name).is_some_and(|record| record.version == held.version));
        let own = records.range(claims::RECORD.to_owned()..).take_while(|(name, _)| name.starts_with(claims::RECORD));
        for (name, record) in own {
            self.own.entry(name.clone()).or_insert_with(|| record.clone());
            if self.seen.get(name).is_none_or(|(version, _)| *version != record.version) {
                self.seen.insert(name.clone(), (record.version, layer.revision().workspace));
            }
        }
    }

    /// What [`Host::restore`] found: `{imports, runs}`, each import `{manifest, state}` with `restored`, or
    /// `not_available` with `code` and the `missing` files, and each run `{run, state, code}` with `recorded` or
    /// `not_available`, and with `lost_claim`, a group, when the run stays but no longer counts for that group's claim.
    /// Null before it.
    pub fn restored(&self) -> &Json {
        &self.restored
    }

    /// The run that a workspace record of an earlier launch holds, with the number it was recorded under and what is not
    /// there ([`Evidence::Recorded`]). The record must be this host's (its provenance block) and its bytes the ones its
    /// name and its outputs state. An occurrence whose claim group does not stand ([`Host::claim_stands`]), or whose
    /// run lacks a captured input, loses that claim and nothing else. The claim of the solver's own that it was started
    /// from is what the record says, for that text and no other.
    fn recorded(&self, saved: &Saved, sha: &str, value: &RecordValue) -> Result<Vec<RunEntry>, &'static str> {
        if value.provenance.as_bytes() != canonical(&provenance()) {
            return Err(code::PROVENANCE_INCOMPATIBLE);
        }
        let payload = json_of(&value.payload.canonical()).ok_or(code::PERSISTENCE_FORMAT)?;
        let field = |name: &str| payload.get(name).unwrap_or(&Json::Null);
        let bytes = field("record").as_text().ok_or(code::PERSISTENCE_FORMAT)?.as_bytes().to_vec();
        let Json::List(reports) = field("reports") else { return Err(code::PERSISTENCE_FORMAT) };
        let digest = |report: &Json| report.as_text().map(|text| c600_digest::sha256_hex(text.as_bytes()));
        let reports = reports.iter().map(digest).collect::<Option<Vec<String>>>().ok_or(code::PERSISTENCE_FORMAT)?;
        let record = Record::read(&bytes).map_err(|refusal| refusal.code)?;
        if record.provenance != provenance() {
            return Err(code::PROVENANCE_INCOMPATIBLE);
        }
        if c600_digest::sha256_hex(&bytes) != sha || reports != record.outputs() {
            return Err(c600_archive::DIGEST_MISMATCH);
        }
        let Json::Int(order) = field("order") else { return Err(code::PERSISTENCE_FORMAT) };
        let history = match field("occurrences") {
            Json::Text(key) => saved.history(key).ok_or(code::PERSISTENCE_FORMAT)?,
            Json::Null => vec![object(vec![
                ("run", Json::text(sha)),
                ("group", field("group").clone()),
                ("claim", field("claim").clone()),
                ("order", Json::Int(*order)),
            ])],
            _ => return Err(code::PERSISTENCE_FORMAT),
        };
        let claim = |item: &Json| match item.get("claim") {
            None | Some(Json::Null) => Ok(None),
            Some(start) => claims::Start::read(start).map(Some).ok_or(code::PERSISTENCE_FORMAT),
        };
        let whole = record.key.parameters.captured.iter().all(|captured| saved.bytes(&captured.sha256).is_some());
        let code = if whole { code::RESULT_GONE } else { run_codes::INPUT_MISSING };
        let mut entries = Vec::new();
        let mut previous = 0;
        for item in &history {
            checkpoint(&self.cancel).map_err(|e| e.code)?;
            let Some(Json::Int(n)) = item.get("order") else { return Err(code::PERSISTENCE_FORMAT) };
            if *n <= previous || item.get("run").and_then(Json::as_text) != Some(sha) {
                return Err(code::PERSISTENCE_FORMAT);
            }
            previous = *n;
            let (group, lost) = match item.get("group") {
                Some(Json::Null) => (None, None),
                Some(Json::Text(group)) if whole && self.claim_stands(saved, group, &record) => {
                    (Some(group.clone()), None)
                }
                Some(Json::Text(group)) => (None, Some(group.clone())),
                _ => return Err(code::PERSISTENCE_FORMAT),
            };
            let run = Evidence::Recorded { record: Box::new(record.clone()), bytes: bytes.clone(), code };
            entries.push(RunEntry { sha: sha.to_owned(), group, claim: claim(item)?, lost, run, order: *n });
        }
        // The record tells of the last start itself, and so does the history.
        let last = history.last().ok_or(code::PERSISTENCE_FORMAT)?;
        if previous != *order || last.get("group") != Some(field("group")) || claim(last)? != claim(&payload)? {
            return Err(code::PERSISTENCE_FORMAT);
        }
        Ok(entries)
    }

    /// LB5.14 for a recorded run: its checker and certificate are `group`'s, and the group's preflight is ready from the
    /// files the session kept.
    fn claim_stands(&self, saved: &Saved, group: &str, record: &Record) -> bool {
        let parameters = &record.key.parameters;
        let (Some(row), [arg]) = (self.bindings.find(group), parameters.args.as_slice()) else { return false };
        let text = |key: &str| arg.get(key).and_then(Json::as_text);
        let checker = text("archive").or_else(|| text("kind")).unwrap_or_default();
        let certificate = parameters.captured.iter().find(|v| v.name == certificate_name(0));
        if !certificate.is_some_and(|certificate| self.names_claim(row, checker, &certificate.sha256).is_ok()) {
            return false;
        }
        let mut verified = BTreeSet::new();
        for (id, _) in self.bindings.stored(row) {
            let pin = self.bindings.file(id);
            if saved.bytes(&pin.sha256).is_some() {
                verified.insert(pin.sha256.clone());
            }
        }
        matches!(self.bindings.availability(row, &RestoredInputs { host: self, verified }), Preflight::Ready { .. })
    }

    /// Every occurrence retains its original place and claim association.
    pub(super) fn shown(&self) -> impl DoubleEndedIterator<Item = &RunEntry> {
        self.runs.iter()
    }

    // ------------------------------------------------------------------------------------------------ resolution

    /// A certificate's or input's bytes by name, with the digest they are stated to have: a granted member of the
    /// newest published import that holds it, stated by its corpus manifest, or else a granted file, stated by its
    /// own bytes.
    fn resolve(&self, name: &str) -> Result<(Vec<u8>, String), Error> {
        for import in self.imports.iter().rev() {
            let report = &import.report;
            let Some(i) = report.member(name) else { continue };
            if let Some(bytes) = report.stored_bytes(i) {
                return Ok((bytes.to_vec(), report.members[i].listed.stored_sha256.clone()));
            }
        }
        let bytes = self.grant.bytes(name)?;
        Ok((bytes.to_vec(), c600_digest::sha256_hex(bytes)))
    }

    /// The bytes of a stored file the claim bindings pin, when the host holds them with the pinned SHA-256: a granted
    /// file or a granted member of a published import.
    pub(super) fn held(&self, pin: &FilePin) -> Option<&[u8]> {
        if self.grant.digest(&pin.path) == Some(pin.sha256.as_str()) {
            return self.grant.bytes(&pin.path).ok();
        }
        self.imports.iter().rev().find_map(|import| {
            let report = &import.report;
            let i = report.member(&pin.path)?;
            (report.members[i].stored_sha256.as_deref() == Some(pin.sha256.as_str()))
                .then(|| report.stored_bytes(i))
                .flatten()
        })
    }

    /// LB5.14 before a group's check: the group's preflight must be `ready`, the checker one of its claim checkers,
    /// and the certificate the group's record (its `via` record when the record is the check's input or table).
    fn resolve_claim(&self, group: &str, checker: &str, certificate: &str) -> Result<(), Error> {
        let row = self.bindings.find(group).ok_or_else(|| {
            Error::new(code::ARGUMENT_FORM, format!("`{group}` is no claim group of the claim bindings"))
        })?;
        if let Preflight::Unavailable { reasons, .. } = self.bindings.availability(row, self) {
            let words: Vec<&str> = reasons.iter().map(Reason::word).collect();
            let code = match reasons.first() {
                Some(Reason::DependencyMissing) => code::NOT_GRANTED,
                Some(Reason::DependencyMismatch) => c600_archive::DIGEST_MISMATCH,
                _ => job_codes::NO_CHECKER,
            };
            return Err(Error::new(code, format!("`{group}`'s preflight is unavailable: {}", words.join(", "))));
        }
        self.names_claim(row, checker, certificate)
    }

    /// The part of [`Host::resolve_claim`] that reads no file: `checker` is one of the group's claim checkers and
    /// `certificate` the SHA-256 of its record.
    fn names_claim(&self, row: &Binding, checker: &str, certificate: &str) -> Result<(), Error> {
        let group = &row.group;
        if !row.claim_checkers().iter().any(|id| id == checker) {
            return Err(Error::new(job_codes::NO_CHECKER, format!("`{checker}` checks no claim of `{group}`")));
        }
        let record = match row.checked_as {
            Some(CheckedAs::Certificate) | None => row.source,
            Some(_) => row.via.unwrap_or(row.source),
        };
        if self.bindings.file(record).sha256 != certificate {
            return Err(Error::new(code::ARGUMENT_FORM, format!("the certificate is not `{group}`'s record")));
        }
        Ok(())
    }

    // ------------------------------------------------------------------------------------------------ job rows

    /// `research.archive.import`: the granted manifest and members through `c600-archive`'s import; an import with a
    /// failed integrity check publishes nothing.
    fn import(&mut self, args: &Json) -> Result<Done, Error> {
        let manifest = arg_text(args, "manifest")?;
        let copy = |name: &str| {
            let mut bytes = Vec::new();
            for block in self.grant.bytes(name)?.chunks(65536) {
                checkpoint(&self.cancel)?;
                bytes.extend_from_slice(block);
            }
            Ok::<_, Error>(bytes)
        };
        let manifest = GrantedFile { name: manifest.to_owned(), bytes: copy(manifest)? };
        let mut members = Vec::new();
        for name in arg_texts(args, "members")? {
            checkpoint(&self.cancel)?;
            let bytes = copy(&name)?;
            members.push(GrantedFile { name, bytes });
        }
        let files = GrantedFiles { manifest, members };
        let entry = saved::entry(&files, &self.cancel)?;
        if self.saved.is_some() {
            for file in std::iter::once(&files.manifest).chain(&files.members) {
                checkpoint(&self.cancel)?;
                self.pending.files.push(file.bytes.clone());
            }
        }
        let report = self.archive(files)?;
        let totals = report.totals().into_iter().map(|(name, n)| (name.to_owned(), int(n))).collect();
        let answer = object(vec![
            (
                "manifest",
                object(vec![
                    ("name", Json::text(&report.manifest_name)),
                    ("sha256", Json::text(&report.manifest_sha256)),
                ]),
            ),
            (
                "table",
                object(vec![
                    ("edition", Json::text(&report.table_edition)),
                    ("sha256", Json::text(&report.table_sha256)),
                ]),
            ),
            ("totals", Json::Object(totals)),
        ]);
        self.pending.import = Some(Import { report, entry });
        Ok(Done::answer(answer))
    }

    /// The report of the granted `files` through `c600-archive`'s import; one with a failed integrity check is refused.
    fn archive(&self, files: GrantedFiles) -> Result<ImportReport, Error> {
        checkpoint(&self.cancel)?;
        let discriminator = Discriminator::edition_1();
        let report = import_archive_until(
            files,
            ImportTableRef { table: &self.table, discriminator: &discriminator },
            LimitsRef(&Limits::research_archive()),
            &|| self.cancel.is_cancelled(),
        )
        .map_err(|error| Error::new(error.code, error.detail))?;
        checkpoint(&self.cancel)?;
        if let Some(code) = report.refusal() {
            let mut failed = Vec::new();
            for i in 0..report.members.len() {
                checkpoint(&self.cancel)?;
                failed.extend(report.failed_checks(i));
            }
            return Err(Error::new(code, format!("the import failed integrity and publishes nothing: {failed:?}")));
        }
        Ok(report)
    }

    /// What a run of `job` is started for when it names the solver's own claim `id`: the text that the claim has, with
    /// who asked, as the command layer says it and never the arguments. The solver saw that text when they asked, or the
    /// claim was written since, and then the run does not begin.
    fn start(&self, id: &str, job: &ProgramJob) -> Result<claims::Start, Error> {
        let start = claims::start(&self.own, id, By::of(&job.caller))?;
        if self.seen.get(&start.record).is_none_or(|(_, workspace)| *workspace > job.revision.workspace) {
            let detail = format!("{id} was written since this check was asked for; ask once more");
            return Err(Error::new(code::REVISION_CHANGED, detail));
        }
        Ok(start)
    }

    /// `research.check.run`: one KN6 check through the job adapter at the stated input; its run record is the row's
    /// workspace record. `group` names the claim group it is for, or a claim of the solver's own as `research.claims`
    /// takes it, `claim/<id>`: the run is then started for the text which that claim has, and for no other.
    fn check(&mut self, args: &Json, job: &ProgramJob) -> Result<Done, Error> {
        let checker = arg_text(args, "checker")?;
        let kind = kind_from(checker, None)
            .or_else(|| kind_from("archive", Some(checker)))
            .ok_or_else(|| Error::new(job_codes::NO_CHECKER, format!("no checker `{checker}` is registered")))?;
        let (certificate, stated) = self.resolve(arg_text(args, "certificate")?)?;
        let mut inputs = Vec::new();
        for (role, name) in arg_map(args, "inputs")? {
            inputs.push(Granted { role, bytes: self.resolve(&name)?.0 });
        }
        let named = arg_opt_text(args, "group")?;
        let claim =
            named.and_then(|name| name.strip_prefix(claims::RECORD)).map(|id| self.start(id, job)).transpose()?;
        let group = named.filter(|_| claim.is_none()).map(str::to_owned);
        if let Some(group) = &group {
            self.resolve_claim(group, checker, &c600_digest::sha256_hex(&certificate))?;
        }
        let identity = match arg_text(args, "puzzle")? {
            "full" => self.loaded.get().full_identity(),
            "jumbling" => {
                let menu = inputs.iter().find(|input| input.role == "menu").ok_or_else(|| {
                    Error::new(code::ARGUMENT_FORM, "a check of the jumbling puzzle names its `menu` input")
                })?;
                self.loaded
                    .get()
                    .jumbling_identity(&menu.bytes)
                    .map_err(|refusal| Error::new(refusal.code, refusal.message))?
            }
            other => {
                return Err(Error::new(code::ARGUMENT_FORM, format!("`puzzle` is `{other}`, not full or jumbling")))
            }
        };
        let pinned = Pinned::stated(arg_text(args, "level")?, arg_sha(args, "digest")?, identity_json(&identity));
        let b = job.budget;
        let check = CheckJob {
            checks: vec![Check { kind, certificate, stated, inputs, cap: None }],
            input: pinned,
            budget: Budget::new(b.steps, b.kernel_cost, b.memory, b.output),
        };
        // Keep the entire claim preflight, including dependencies outside the check payload.
        if self.saved.is_some() {
            if let Some(row) = group.as_deref().and_then(|g| self.bindings.find(g)) {
                for (id, _) in self.bindings.stored(row) {
                    checkpoint(&self.cancel)?;
                    let bytes = self
                        .held(self.bindings.file(id))
                        .ok_or_else(|| Error::new(code::NOT_GRANTED, "a preflight input is missing"))?
                        .to_vec();
                    self.pending.files.push(bytes);
                }
            }
            for check in &check.checks {
                self.pending.files.push(check.certificate.clone());
                self.pending.files.extend(check.inputs.iter().map(|i| i.bytes.clone()));
            }
        }
        let refusal = |refusal: c600_checkers::Refusal| Error::new(refusal.code, refusal.message);
        let run = check.admit().map_err(refusal)?.run(&self.loaded.get().engines(), &self.cancel).map_err(refusal)?;
        if run.code() == Some(job_codes::CANCELLED) && self.cancel.is_cancelled() {
            return Err(Error::new(code::BY_USER, "the check was stopped"));
        }
        let sha = c600_digest::sha256_hex(run.bytes());
        let record = format!("{RUN_RECORD}{sha}");
        let (record_text, reports) = (utf8(run.bytes()), list(run.outputs().iter().map(|bytes| utf8(bytes))));
        let run = Evidence::Live(Box::new(run));
        let entry = RunEntry { order: self.next_run, sha, group, claim, lost: None, run };
        let mut payload = entry.started();
        if let Json::Object(fields) = &mut payload {
            fields.extend([("record".to_owned(), record_text), ("reports".to_owned(), reports)]);
        }
        let answer = super::answers::run_json(self, &entry);
        self.pending.run = Some(entry);
        Ok(Done { answer, records: vec![(record, payload)] })
    }

    /// The place of the run `run` in the host's list: the host's own run before a recorded one.
    pub(super) fn held_run(&self, run: &str) -> Result<usize, Error> {
        let named = |live: bool| self.runs.iter().position(|entry| entry.sha == run && entry.live().is_some() == live);
        named(true)
            .or_else(|| named(false))
            .ok_or_else(|| Error::new(code::NAMED_OBJECT_INVALID, format!("the research host holds no run `{run}`")))
    }

    /// `research.run.reproduce`: DET.7's reproduce of a run the host holds; its answer is the row's workspace record. A
    /// recorded run runs again from the bytes the session kept, and one with an equal payload is the host's own run from
    /// then on.
    fn reproduce(&mut self, args: &Json) -> Result<Done, Error> {
        let run = arg_sha(args, "run")?;
        let index = self.held_run(run)?;
        let (bytes, available) = match &self.runs[index].run {
            Evidence::Live(run) => (run.bytes(), run.available()),
            Evidence::Recorded { bytes, code: run_codes::INPUT_MISSING, .. } => (bytes.as_slice(), sources()),
            Evidence::Recorded { record, bytes, .. } => {
                let mut available = sources();
                for captured in &record.key.parameters.captured {
                    checkpoint(&self.cancel)?;
                    if let Some(bytes) = self.saved.as_ref().and_then(|saved| saved.bytes(&captured.sha256)) {
                        available.insert(captured.sha256.clone(), bytes);
                    }
                }
                (bytes.as_slice(), available)
            }
        };
        let again = crate::record::reproduce(&self.loaded.get().engines(), bytes, &available, &self.cancel);
        if self.cancel.is_cancelled()
            && matches!(&again.answer, Reproduction::NotRun(reason) if reason == job_codes::CANCELLED)
        {
            return Err(Error::new(code::BY_USER, "the reproduction was stopped"));
        }
        // An equal payload under an equal key is the same record. A run is held under the digest of its own bytes only.
        let same = |live: &CheckRun| c600_digest::sha256_hex(live.bytes()) == run;
        if let (Some(live), Reproduction::Same(_)) = (again.run.filter(same), &again.answer) {
            self.pending.revive = Some((run.to_owned(), Box::new(live)));
        }
        let answer =
            object(vec![("run", Json::text(run)), ("answer", super::answers::reproduction_json(&again.answer))]);
        self.pending.reproduction = Some(ReproEntry { run: run.to_owned(), answer: again.answer });
        Ok(Done { answer: answer.clone(), records: vec![(format!("research.reproduction/{run}"), answer)] })
    }

    /// `research.claim.make`: a new claim of the solver's own, by the rules of [`claims`]; its record is the row's. A
    /// script of theirs makes one too, and says only of what it had that the claim comes from it.
    fn make_claim(&mut self, args: &Json, job: &ProgramJob) -> Result<Done, Error> {
        let given = |name: &str| args.get(name).unwrap_or(&Json::Null);
        let (name, record) = claims::make(&self.own, self, given("claim"), given("origin"))?;
        if By::of(&job.caller) == By::Script {
            self.had(given("origin"))?;
        }
        self.pending.parts = self.claim_pictures(&record, &[])?;
        Ok(self.claim_written(name, record))
    }

    /// Whether a script of a research session had what `origin`, a form that [`claims`] took, says that a claim comes from.
    /// It has no solve, so it took no value from one, and the files it reads are the granted ones.
    fn had(&self, origin: &Json) -> Result<(), Error> {
        let of = |name: &str| origin.get(name).and_then(Json::as_text).unwrap_or_default();
        let detail = match of("from") {
            "solve" => "a script of research has no solve: it cannot say that a value comes from one",
            "file" if !self.grant.has(of("name"), of("digest")) => {
                "a script says only of a file it was granted that a claim comes from it"
            }
            _ => return Ok(()),
        };
        Err(Error::new(code::NOT_GRANTED, detail))
    }

    /// `research.claim.edit`: the claim at the revision that the solver read, with the members the edit names. The
    /// pictures are looked at only when it names them.
    fn edit_claim(&mut self, args: &Json) -> Result<Done, Error> {
        let given = |name: &str| args.get(name).unwrap_or(&Json::Null);
        let (claim, change) = (given("claim"), given("edit"));
        let id = arg_text(claim, "record")?.strip_prefix(claims::RECORD).unwrap_or_default();
        let (name, record) = claims::edit(&self.own, self, id, arg_nat(claim, "version")?, change)?;
        if change.get("pictures").is_some() {
            let present = self.own.get(&name).and_then(|record| json_of(&record.value.as_ref()?.payload.canonical()));
            self.pending.parts =
                self.claim_pictures(&record, &present.as_ref().map(claims::pictures).unwrap_or_default())?;
        }
        Ok(self.claim_written(name, record))
    }

    /// What a row of a claim did: its record, over the one that the job read, and the reference that the next edit takes.
    fn claim_written(&mut self, name: String, record: Json) -> Done {
        self.pending.over = self.own.get(&name).map_or(0, |record| record.version);
        let version = record.get("revision").cloned().unwrap_or(Json::Null);
        let claim = object(vec![("record", Json::text(&name)), ("version", version)]);
        Done { answer: object(vec![("claim", claim)]), records: vec![(name, record)] }
    }

    /// The files of the pictures that a claim's `record` names, ready to be published with it. A new picture is granted,
    /// or another claim has it. One of `present`, which the claim had, is only put back: when its file is gone and it is
    /// granted again.
    fn claim_pictures(&self, record: &Json, present: &[&str]) -> Result<Parts, Error> {
        let mut parts = Parts::default();
        for digest in claims::pictures(record) {
            checkpoint(&self.cancel)?;
            let granted = self.grant.has_picture(digest);
            let gone = || self.saved.as_ref().is_some_and(|saved| saved.has_picture(digest) == Some(false));
            if present.contains(&digest) && !(granted && gone()) {
                continue;
            }
            let Some(saved) = &self.saved else {
                return Err(Error::new(code::PERSISTENCE_FORMAT, "this session keeps no files, so no picture either"));
            };
            if granted {
                saved.picture(&mut parts, self.grant.picture(digest)?)?;
            } else if !saved.known_picture(&mut parts, digest)? {
                // Nobody has it: the grant's own refusal says under which name it is missing.
                self.grant.picture(digest)?;
            }
        }
        Ok(parts)
    }

    /// `research.bundle.export`: PS3.17's check bundle of records of published imports, written to a granted file.
    fn bundle(&mut self, args: &Json) -> Result<Done, Error> {
        let destination = arg_text(args, "destination")?;
        self.grant.writable(destination)?;
        let names = arg_texts(args, "records")?;
        let mut envelopes = Vec::new();
        for name in &names {
            checkpoint(&self.cancel)?;
            let report = self
                .imports
                .iter()
                .rev()
                .map(|import| &import.report)
                .find(|report| report.member(name).and_then(|i| report.stored_bytes(i)).is_some())
                .ok_or_else(|| {
                    Error::new(
                        code::NAMED_OBJECT_INVALID,
                        format!("`{name}` is no granted record of a published import"),
                    )
                })?;
            let mut envelope = report.envelope(name).ok_or_else(|| {
                Error::new(code::PERSISTENCE_FORMAT, format!("`{name}` is not a record with a format or none"))
            })?;
            let mut seen: BTreeSet<String> = BTreeSet::from([name.clone()]);
            for row in self.bindings.rows().iter().filter(|row| self.bindings.file(row.source).path == *name) {
                for (file, role) in self.bindings.stored(row) {
                    let pin = self.bindings.file(file);
                    if seen.insert(pin.path.clone()) {
                        let bytes = self.held(pin).map(<[u8]>::to_vec);
                        envelope = envelope.with_dependency(&pin.path, Some(&pin.sha256), bytes, role);
                    }
                }
                for missing in &row.missing {
                    if seen.insert(missing.name.clone()) {
                        envelope = envelope.with_dependency(&missing.name, None, None, &missing.name);
                    }
                }
            }
            envelopes.push(envelope);
        }
        let identity = kernel_value!(json_of(&self.bindings.identity).unwrap_or(Json::Null))?;
        let bundle = export_check_bundle(&envelopes, &identity, LimitsRef(&Limits::research_archive()))
            .map_err(|error| Error::new(error.code, error.detail))?;
        checkpoint(&self.cancel)?;
        let subject = list(names.iter().map(|name| Json::text(name)));
        self.pending.export = Some(ExportEntry {
            row: rows::BUNDLE,
            subject: subject.clone(),
            destination: destination.to_owned(),
            result: Ok(bundle.sha256.clone()),
        });
        let answer = object(vec![
            ("destination", Json::text(destination)),
            ("sha256", Json::text(&bundle.sha256)),
            ("bytes", int(bundle.zip.len())),
            ("records", subject),
            ("manifest", json_of(&bundle.manifest.canonical()).unwrap_or(Json::Null)),
        ]);
        self.pending.bytes = Some(bundle.zip);
        Ok(Done::answer(answer))
    }

    /// `research.obligation.export`: LB5.18's export of a typed statement through `c600-evidence`'s translator,
    /// written to a granted file; a refusal writes nothing and stays on record.
    fn obligation(&mut self, args: &Json) -> Result<Done, Error> {
        let destination = arg_text(args, "destination")?;
        self.grant.writable(destination)?;
        let statement = arg_text(args, "statement")?;
        let id = statement_id(statement)?;
        // A typed ID's body is a granted file with its SHA-256. A claim group's statement content names a record's
        // claim by its pointers and is no body in the obligation vocabulary, so it is never passed as one. A named ID
        // has no body (PS1.46): the translator refuses it with `LB5:input.obligation_untranslatable` and writes nothing.
        let body = match &id {
            StatementId::Typed { content } => self.grant.by_digest(content),
            StatementId::Named { .. } => None,
        };
        let translated = SymbolTable::draft_1().and_then(|table| translate(&Statement::new(id.clone()), body, &table));
        let mut entry = ExportEntry {
            row: rows::OBLIGATION,
            subject: Json::text(statement),
            destination: destination.to_owned(),
            result: Err(code::NOT_GRANTED),
        };
        let obligation = match translated {
            Ok(obligation) => obligation,
            Err(error) => {
                entry.result = Err(error.code);
                self.pending.export = Some(entry);
                return Err(Error::new(error.code, error.detail));
            }
        };
        self.pending.bytes = Some(obligation.source.into_bytes());
        entry.result = Ok(obligation.sha256.clone());
        self.pending.export = Some(entry);
        let pins = object(vec![
            ("statement", Json::text(&obligation.pins.statement)),
            ("symbols", Json::text(&obligation.pins.symbols)),
            ("prelude", super::wire::opt_text(obligation.pins.prelude.as_deref())),
        ]);
        Ok(Done::answer(object(vec![
            ("statement", Json::text(statement)),
            ("destination", Json::text(destination)),
            ("sha256", Json::text(&obligation.sha256)),
            ("format", Json::text(obligation.format)),
            ("vocabulary", Json::text(obligation.vocabulary)),
            ("pins", pins),
        ])))
    }
}

/// What a claim's page asks: the host's own runs before the recorded ones, the claim groups that ship with the program,
/// and the pictures that the session keeps.
impl claims::Held for Host<'_> {
    fn run(&self, sha: &str) -> Option<HeldRun<'_>> {
        match self.held_run(sha) {
            Ok(at) => Some(self.runs[at].live().map_or(HeldRun::Recorded, HeldRun::Ran)),
            Err(_) => self.torn.contains(sha).then_some(HeldRun::Damaged),
        }
    }

    fn started(&self, sha: &str, record: &str, claims: &str) -> Started {
        let starts = self.runs.iter().filter(|entry| entry.sha == sha).filter_map(|entry| entry.claim.as_ref());
        Started::of(starts, record, claims)
    }

    fn obligation(&self, group: &str) -> bool {
        self.bindings.find(group).is_some()
    }

    fn picture(&self, digest: &str) -> bool {
        self.saved.as_ref().and_then(|saved| saved.has_picture(digest)) == Some(true)
    }
}

/// LB5.14's host questions, answered from the KN6 registry and the files the host holds.
struct RestoredInputs<'a, 'b> {
    host: &'a Host<'b>,
    verified: BTreeSet<String>,
}
impl PreflightHost for RestoredInputs<'_, '_> {
    fn checker(&self, id: &str) -> Option<String> {
        self.host.checker(id)
    }
    fn input(&self, pin: &FilePin) -> InputState {
        if self.verified.contains(&pin.sha256) {
            InputState::Present
        } else {
            InputState::Missing
        }
    }
}

impl PreflightHost for Host<'_> {
    fn checker(&self, id: &str) -> Option<String> {
        c600_checkers::archive::find(id).map(|sub| sub.checker.sources.identity().source)
    }

    fn input(&self, file: &FilePin) -> InputState {
        if self.held(file).is_some() {
            return InputState::Present;
        }
        let other = self.grant.digest(&file.path).is_some()
            || self.imports.iter().any(|import| {
                import.report.member(&file.path).is_some_and(|i| import.report.stored_bytes(i).is_some())
            });
        if other {
            InputState::Mismatch
        } else {
            InputState::Missing
        }
    }
}

/// `research.obligation.export`'s `statement` argument (PS1.46): a typed StatementId, given as its content's SHA-256,
/// or a named StatementId, given as the text of its FP.19 form, an object of exactly `kind` (`named`), `stage`,
/// `commit` and `name`. A named ID is accepted here only so that the translator refuses it with
/// `LB5:input.obligation_untranslatable`, as PS1.46 requires; anything else is an argument-form refusal.
fn statement_id(text: &str) -> Result<StatementId, Error> {
    if c600_archive::is_sha256(text) {
        return Ok(StatementId::typed(text));
    }
    let named = c600_evidence::obligation::json::parse(text.as_bytes()).ok().and_then(|value| {
        let fields = value.as_object()?;
        let field = |key: &str| fields.get(key).and_then(|v| v.as_text());
        if fields.len() != 4 || field("kind") != Some("named") {
            return None;
        }
        Some(StatementId::named(field("stage")?, field("commit")?, field("name")?))
    });
    named.ok_or_else(|| {
        Error::new(
            code::ARGUMENT_FORM,
            "`statement` is neither a typed StatementId's 64 lowercase hex digits nor a named StatementId's FP.19 form",
        )
    })
}

/// Whether an answer has nothing to list: null, an empty list, or an object with at least one list field whose list
/// fields are all empty (`research.runs`' `rows` and `archived`, `research.obligations`' `rows` and `exports`). An
/// answer with an `id` is about that one thing, a claim's page, and says something whatever its lists have.
pub fn empty(answer: Option<&Json>) -> bool {
    match answer {
        None | Some(Json::Null) => true,
        Some(Json::List(items)) => items.is_empty(),
        Some(Json::Object(fields)) if fields.contains_key("id") => false,
        Some(Json::Object(fields)) => {
            let mut lists = fields.values().filter_map(|value| match value {
                Json::List(items) => Some(items),
                _ => None,
            });
            let first = lists.next();
            first.is_some_and(|items| items.is_empty()) && lists.all(|items| items.is_empty())
        }
        Some(_) => false,
    }
}
