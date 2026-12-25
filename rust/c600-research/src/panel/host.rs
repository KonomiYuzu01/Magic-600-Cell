//! The research host that serves the panel's rows: it takes each row's program job from the command layer, answers it
//! from its own data and reports the output, and it gives the panel a row's answer with charter D2's state.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use c600_archive::bindings::{
    Availability as Preflight, Binding, Bindings, CheckedAs, FilePin, Host as PreflightHost, InputState, Reason,
};
use c600_archive::bundle::export_check_bundle;
use c600_archive::import::{import_archive, GrantedFile, GrantedFiles, ImportReport};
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

use super::files::saved::{self, Lost, Saved};
use super::files::Grant;
use super::rows::{self, MODULE, ROWS};
use super::wire::{
    arg_map, arg_opt_text, arg_sha, arg_text, arg_texts, int, json_of, list, object, revision_json, sha, texts, utf8,
};
use crate::job::{codes as job_codes, Budget, Cancel, Check, CheckJob, CheckRun, Granted, Pinned};
use crate::record::{certificate_name, kind_from, provenance, sources};

/// The answers a host keeps; an older one is gone (`KN5:stale.result_gone`), and its row is asked again.
pub const ANSWERS: usize = 64;

/// The name of a run's workspace record before the run's SHA-256.
const RUN_RECORD: &str = "research.run/";

/// A published import: its report, which holds the granted members' bytes, and its files' names and digests.
pub(super) struct Import {
    pub(super) report: ImportReport,
    entry: Json,
}

/// A check run the host holds, with the claim group it was asked for.
pub(super) struct RunEntry {
    /// The SHA-256 of the run record's bytes, the run's name on the panel.
    pub(super) sha: String,
    pub(super) group: Option<String>,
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
    answers: BTreeMap<u64, Stored>,
    cancel: Cancel,
    /// Where the imports and the runs' inputs are kept, once [`Host::restore`] named it, and what it restored.
    saved: Option<Saved>,
    restored: Json,
    /// The number the next run is recorded under, so that a reopen lists the runs in the order they ran.
    next_run: i64,
    /// The recorded run that the job not yet reported ran again, to put back when the job does not complete.
    revived: Option<(usize, Evidence)>,
}

/// The lengths of the host's lists before a job, to drop what a job that did not complete added. Exports are not
/// among them: a file written or refused is on record whatever the receipt.
struct Mark {
    imports: usize,
    runs: usize,
    reproductions: usize,
}

/// A job the host ran and has not reported yet ([`Host::finish`]).
pub struct Computed {
    job: u64,
    mark: Mark,
    research: String,
    output: Result<(JobOutput, Json), Error>,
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
            answers: BTreeMap::new(),
            cancel: Cancel::new(),
            saved: None,
            restored: Json::Null,
            next_run: 1,
            revived: None,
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
    /// profile than `research` is refused with `LG3:capability.grant_mismatch` (draft), and a table without one of
    /// the rows with `KN5:input.unknown_row`; either refusal serves nothing.
    pub fn serve<S: Store>(&self, layer: &mut CommandLayer<S>) -> Result<(), Error> {
        if layer.profile() != Profile::Research {
            let detail = "the research panel's rows are served only in a session of the research profile";
            return Err(Error::new(run_codes::GRANT_MISMATCH, detail));
        }
        if let Some(row) = ROWS.iter().find(|row| layer.table().row(row.id).is_none()) {
            return Err(Error::new(code::UNKNOWN_ROW, format!("the session's table has no row `{}`", row.id)));
        }
        for row in &ROWS {
            layer.serve_row(row.id, Overlay { module: MODULE.to_owned(), entry: row.id.to_owned() })?;
        }
        Ok(())
    }

    /// A handle that stops the check or reproduction the host runs next or is running, at its next charge (KN7.6).
    /// After any job that ran while the handle was set, the host takes a fresh one: a stop set while a read ran stops
    /// nothing, and a handle taken before that is spent.
    pub fn stopper(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Makes `cancel` the handle of [`Host::stopper`], so that another thread holds it before the job starts.
    pub fn set_stopper(&mut self, cancel: Cancel) {
        self.cancel = cancel;
    }

    /// The SHA-256 of the host's research data: its grant, the imports it published, the runs and reproductions it
    /// made and the exports it wrote or refused. An answer made from other research data is stale.
    pub fn research(&self) -> String {
        let imports = self.imports.iter().map(|import| {
            let members = import.report.members.iter().filter(|m| m.present).map(|m| Json::text(&m.name));
            object(vec![("manifest", Json::text(&import.report.manifest_sha256)), ("members", list(members))])
        });
        let reproductions = self.reproductions.iter().map(|entry| {
            object(vec![("run", Json::text(&entry.run)), ("answer", super::answers::reproduction_json(&entry.answer))])
        });
        let exports = self.exports.iter().map(super::answers::export_json);
        sha(&object(vec![
            ("grant", self.grant.json()),
            ("imports", list(imports)),
            ("runs", list(self.runs.iter().map(|entry| Json::text(&entry.sha)))),
            ("reproductions", list(reproductions)),
            ("exports", list(exports)),
        ]))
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
        if job.overlay.module != MODULE {
            return Err(job);
        }
        let mark = Mark { imports: self.imports.len(), runs: self.runs.len(), reproductions: self.reproductions.len() };
        let args = json_of(&job.args.canonical()).unwrap_or(Json::Null);
        let done = self.dispatch(&job, &args);
        let research = self.research();
        let output = done.and_then(|done| {
            let value = object(vec![
                ("row", Json::text(&job.row)),
                ("revision", revision_json(&job.revision)),
                ("research", Json::text(&research)),
                ("answer", done.answer),
            ]);
            let mut records = BTreeMap::new();
            let block = String::from_utf8(canonical(&provenance())).unwrap_or_default();
            for (name, payload) in done.records {
                records.insert(name, RecordValue { payload: kernel_value!(payload)?, provenance: block.clone() });
            }
            Ok((JobOutput { value: kernel_value!(value)?, views: Vec::new(), records }, value))
        });
        Ok(Computed { job: job.job, mark, research, output })
    }

    /// Reports a job that [`Host::compute`] ran. The answer is `{row, revision, research, answer}`, and a workspace row's
    /// records are written in its completion. An import, run or reproduction a job added to the host's research data is
    /// kept only when the layer completed the job; an export stays on record as written or refused whatever the receipt,
    /// since its file was written or not.
    pub fn finish<S: Store>(&mut self, layer: &mut CommandLayer<S>, computed: Computed) -> Option<Receipt> {
        let Computed { job, mark, research, mut output } = computed;
        // A job that ended already is not listed for the next launch either.
        if output.is_ok() && layer.live_jobs().iter().any(|live| live.id == job) {
            if let Err(error) = self.list_imports(mark.imports) {
                output = Err(error);
            }
        }
        let (output, kept) = match output {
            Ok((output, value)) => {
                let digest = output.digest();
                (Ok(output), Some((value, digest)))
            }
            Err(error) => (Err(error), None),
        };
        let receipt = layer.finish_program_job_with(job, output);
        let revived = self.revived.take();
        match (receipt.as_ref().map(|receipt| &receipt.status), kept) {
            (Some(Status::Completed(_)), Some((value, digest))) => {
                self.answers.insert(job, Stored { research, value, digest });
                while self.answers.len() > ANSWERS {
                    self.answers.pop_first();
                }
            }
            _ => {
                if let Some((index, recorded)) = revived {
                    self.runs[index].run = recorded;
                }
                self.imports.truncate(mark.imports);
                self.runs.truncate(mark.runs);
                self.reproductions.truncate(mark.reproductions);
            }
        }
        if self.cancel.is_cancelled() {
            self.cancel = Cancel::new();
        }
        receipt
    }

    /// Lists the imports from `first` on for the next launch, when the session keeps its files.
    fn list_imports(&mut self, first: usize) -> Result<(), Error> {
        let Some(saved) = &mut self.saved else { return Ok(()) };
        self.imports[first..].iter().try_for_each(|import| saved.list(&import.entry))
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
        let now = layer.outcome(&receipt.command, &receipt.request).unwrap_or_else(|| receipt.clone());
        let status = now.status.name();
        let (state, stored) = match &now.status {
            Status::Accepted | Status::Running(_) => (D2::Loading { job: now.job }, None),
            Status::Completed(completion) => {
                let stored = completion
                    .result
                    .as_ref()
                    .and_then(|result| Some((result, self.answers.get(&result.job?)?)))
                    .filter(|(result, stored)| stored.digest == result.digest);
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
        let (mut saved, error) = Saved::open(folder);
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
            let (Some(sha), Some(value)) = (name.strip_prefix(RUN_RECORD), &held.value) else { continue };
            let (state, code) = match self.recorded(&mut saved, sha, value) {
                Ok((order, entry, code)) => {
                    recorded.push((order, entry));
                    ("recorded", code)
                }
                Err(code) => ("not_available", code),
            };
            runs.push(object(vec![("run", Json::text(sha)), ("state", Json::text(state)), ("code", Json::text(code))]));
        }
        recorded.sort_by_key(|(order, _)| *order);
        self.next_run = recorded.last().map_or(1, |(order, _)| order.saturating_add(1));
        self.runs.extend(recorded.into_iter().map(|(_, entry)| entry));
        self.saved = Some(saved);
        self.restored = object(vec![("imports", list(imports)), ("runs", list(runs))]);
    }

    /// What [`Host::restore`] found: `{imports, runs}`, each import `{manifest, state}` with `restored`, or
    /// `not_available` with `code` and the `missing` files, and each run `{run, state, code}` with `recorded` or
    /// `not_available`. Null before it.
    pub fn restored(&self) -> &Json {
        &self.restored
    }

    /// The run that a workspace record of an earlier launch holds, with the number it was recorded under and what is not
    /// there ([`Evidence::Recorded`]). The record must be this host's (its provenance block), its bytes the ones its name
    /// and its outputs state, and its claim group one that its checker and certificate are for (LB5.14).
    fn recorded(
        &self,
        saved: &mut Saved,
        sha: &str,
        value: &RecordValue,
    ) -> Result<(i64, RunEntry, &'static str), &'static str> {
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
        if c600_digest::sha256_hex(&bytes) != sha || reports != record.outputs() {
            return Err(c600_archive::DIGEST_MISMATCH);
        }
        let parameters = &record.key.parameters;
        let group = match field("group") {
            Json::Null => None,
            Json::Text(text) => Some(text.clone()),
            _ => return Err(code::PERSISTENCE_FORMAT),
        };
        if let Some(group) = &group {
            let [arg] = parameters.args.as_slice() else { return Err(code::PERSISTENCE_FORMAT) };
            let text = |name: &str| arg.get(name).and_then(Json::as_text);
            let checker = text("archive").or_else(|| text("kind")).unwrap_or_default();
            let certificate = certificate_name(0);
            let certificate = parameters.captured.iter().find(|captured| captured.name == certificate);
            let certificate = certificate.map(|captured| captured.sha256.as_str()).unwrap_or_default();
            let row = self.bindings.find(group).ok_or(code::PERSISTENCE_FORMAT)?;
            self.names_claim(row, checker, certificate).map_err(|error| error.code)?;
        }
        let whole = parameters.captured.iter().all(|captured| saved.bytes(&captured.sha256).is_some());
        let code = if whole { code::RESULT_GONE } else { run_codes::INPUT_MISSING };
        let order = if let Json::Int(order) = field("order") { *order } else { 0 };
        let run = Evidence::Recorded { record: Box::new(record), bytes, code };
        Ok((order, RunEntry { sha: sha.to_owned(), group, run }, code))
    }

    /// The runs the rows show: every run the host holds, a recorded one only until the host has run the same job itself.
    pub(super) fn shown(&self) -> impl DoubleEndedIterator<Item = &RunEntry> {
        let again = |sha: &str| self.runs.iter().any(|entry| entry.sha == sha && entry.live().is_some());
        self.runs.iter().filter(move |entry| entry.live().is_some() || !again(&entry.sha))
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
        let manifest = GrantedFile { name: manifest.to_owned(), bytes: self.grant.bytes(manifest)?.to_vec() };
        let mut members = Vec::new();
        for name in arg_texts(args, "members")? {
            let bytes = self.grant.bytes(&name)?.to_vec();
            members.push(GrantedFile { name, bytes });
        }
        let files = GrantedFiles { manifest, members };
        let entry = saved::entry(&files);
        let kept = self.saved.is_some().then(|| files.clone());
        let report = self.archive(files)?;
        if let (Some(saved), Some(files)) = (&mut self.saved, kept) {
            for file in std::iter::once(&files.manifest).chain(&files.members) {
                saved.keep(&file.bytes)?;
            }
        }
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
        self.imports.push(Import { report, entry });
        Ok(Done::answer(answer))
    }

    /// The report of the granted `files` through `c600-archive`'s import; one with a failed integrity check is refused.
    fn archive(&self, files: GrantedFiles) -> Result<ImportReport, Error> {
        let discriminator = Discriminator::edition_1();
        let report = import_archive(
            files,
            ImportTableRef { table: &self.table, discriminator: &discriminator },
            LimitsRef(&Limits::research_archive()),
        )
        .map_err(|error| Error::new(error.code, error.detail))?;
        if let Some(code) = report.refusal() {
            let failed: Vec<String> = (0..report.members.len()).flat_map(|i| report.failed_checks(i)).collect();
            return Err(Error::new(code, format!("the import failed integrity and publishes nothing: {failed:?}")));
        }
        Ok(report)
    }

    /// `research.check.run`: one KN6 check through the job adapter at the stated input; its run record is the row's
    /// workspace record.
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
        let group = arg_opt_text(args, "group")?.map(str::to_owned);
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
        // The bytes a reproduction needs are kept before the check runs, so a run that is recorded has them.
        if let Some(saved) = &mut self.saved {
            for check in &check.checks {
                saved.keep(&check.certificate)?;
                check.inputs.iter().try_for_each(|input| saved.keep(&input.bytes))?;
            }
        }
        let refusal = |refusal: c600_checkers::Refusal| Error::new(refusal.code, refusal.message);
        let run = check.admit().map_err(refusal)?.run(&self.loaded.get().engines(), &self.cancel).map_err(refusal)?;
        if run.code() == Some(job_codes::CANCELLED) && self.cancel.is_cancelled() {
            return Err(Error::new(code::BY_USER, "the check was stopped"));
        }
        let sha = c600_digest::sha256_hex(run.bytes());
        let record = format!("{RUN_RECORD}{sha}");
        let payload = object(vec![
            ("record", utf8(run.bytes())),
            ("reports", list(run.outputs().iter().map(|bytes| utf8(bytes)))),
            ("group", super::wire::opt_text(group.as_deref())),
            ("order", Json::Int(self.next_run)),
        ]);
        self.next_run = self.next_run.saturating_add(1);
        let entry = RunEntry { sha, group, run: Evidence::Live(Box::new(run)) };
        let answer = super::answers::run_json(self, &entry);
        self.runs.push(entry);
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
            Evidence::Recorded { record, bytes, .. } => {
                let mut available = sources();
                for captured in &record.key.parameters.captured {
                    if let Some(bytes) = self.saved.as_mut().and_then(|saved| saved.bytes(&captured.sha256)) {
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
        if let (Some(live), None) = (again.run, self.runs[index].live()) {
            let live = Evidence::Live(Box::new(live));
            self.revived = Some((index, std::mem::replace(&mut self.runs[index].run, live)));
        }
        let answer =
            object(vec![("run", Json::text(run)), ("answer", super::answers::reproduction_json(&again.answer))]);
        self.reproductions.push(ReproEntry { run: run.to_owned(), answer: again.answer });
        Ok(Done { answer: answer.clone(), records: vec![(format!("research.reproduction/{run}"), answer)] })
    }

    /// `research.bundle.export`: PS3.17's check bundle of records of published imports, written to a granted file.
    fn bundle(&mut self, args: &Json) -> Result<Done, Error> {
        let destination = arg_text(args, "destination")?;
        self.grant.writable(destination)?;
        let names = arg_texts(args, "records")?;
        let mut envelopes = Vec::new();
        for name in &names {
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
        self.grant.put(destination, &bundle.zip)?;
        let subject = list(names.iter().map(|name| Json::text(name)));
        self.exports.push(ExportEntry {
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
                self.exports.push(entry);
                return Err(Error::new(error.code, error.detail));
            }
        };
        self.grant.put(destination, obligation.source.as_bytes())?;
        entry.result = Ok(obligation.sha256.clone());
        self.exports.push(entry);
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

/// LB5.14's host questions, answered from the KN6 registry and the files the host holds.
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
/// fields are all empty (`research.runs`' `rows` and `archived`, `research.obligations`' `rows` and `exports`).
fn empty(answer: Option<&Json>) -> bool {
    match answer {
        None | Some(Json::Null) => true,
        Some(Json::List(items)) => items.is_empty(),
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
