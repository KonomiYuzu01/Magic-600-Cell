//! A job, and the in-process executor that the child runs and that tests compare it with.
//!
//! [`run_in_process`] parses, lowers, admits, loads and runs one job against a host. The child process calls exactly
//! this function with its proxy host, so the compile stage is the same code on both sides and the comparison tests
//! hold the process boundary itself to account: transfer, forwarding and fault handling.

use std::collections::BTreeSet;

use c600_check::{
    admit, admit_built_in, admit_fork_under, admit_on, Admission, AuthorClass, Grant, IrError, Policy, PolicyTable,
    Profile, Row,
};
use c600_ir::{Capability, Program, Puzzle};
use c600_run::interp::{code, load, Cancel, Host, Options, Run, SourceRanges};
use c600_run::menu::MenuAlphabet;
use c600_run::meter::{Amounts, DraftTariffs, Outcome, Position, SourceRange, Summary, Tariffs};
use c600_run::trace::Relation;
use c600_run::value::Value;
use c600_syntax::{lower, parse, Lowered};

use crate::message::{encode_done, encode_run};
use crate::wire::{Enc, MAX_FRAME};

/// Policy table version 1 as the host approved an entry under it in the solving profile (OV-5): what
/// `c600_check::admit_on` and `admit_fork_under` take beside the program. The child holds the same table and refuses
/// a job that names another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryPolicy {
    /// The policy identity: the digest of the table's bytes (BND.27, BND.28).
    pub identity: String,
    /// The class of the entry's author, which the host records (BND.18); a built-in or unknown one is refused here.
    pub class: AuthorClass,
    /// The closure's modules the host vouches for as shipped.
    pub shipped: BTreeSet<String>,
    /// A fork's recorded lineage, its parent first (BND.19); empty for another class.
    pub lineage: Vec<String>,
    /// The research tier's modules a fork's lineage is judged by (BND.64); empty for another class.
    pub research: BTreeSet<String>,
    /// The puzzle of the approval's identity, on which the table's exception for own tools rests (BND.39).
    pub puzzle: Option<Puzzle>,
}

/// How to run a job: the run options of `c600_run::interp::Options` that cross the boundary, and the admission
/// inputs of `c600_check::admit` or, for a built-in tool, `c600_check::admit_built_in`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobOptions {
    pub limits: Amounts,
    pub tariffs: Tariffs,
    pub draft: DraftTariffs,
    /// The generator's seed and stream path (DET.61).
    pub seed: Option<(Vec<u8>, Vec<String>)>,
    /// Whether the summary keeps one row per operation.
    pub record: bool,
    pub profile: Profile,
    pub grant: Vec<Capability>,
    /// The fixed declassifiers the boundary policy enables (BND.54); none under the interim policy.
    pub declassifiers: Vec<String>,
    /// Policy table version 1 for an entry of the solving profile (OV-5). `Some` admits the entry with
    /// `c600_check::admit_on`, or `admit_fork_under` for a fork, instead of `admit`; `None` is the interim reading. A
    /// job that names it in another profile or beside class rows is refused at the admission stage without a code.
    pub policy: Option<EntryPolicy>,
    /// Whether stops and rows carry source ranges (LG4.12, DET.56).
    pub source_ranges: bool,
    /// The built-in column of chapter 07 section 8 (LP2 draft; LP3's plan, section 2): the rows the built-in tool's
    /// reviewed class lists (BND.57). `Some` admits the entry with `c600_check::admit_built_in` instead of `admit`.
    /// The column is the solving profile's, so a job that names class rows in another profile is refused at the
    /// admission stage without a code. `None` admits the entry with `admit` in `profile`.
    pub built_in: Option<BTreeSet<Row>>,
    /// The menu alphabet the run pins for its menu words (LB1.8; LP2 draft): `c600_run::interp::Options::menu`.
    pub menu: Option<MenuAlphabet>,
    /// The independence relation the run pins for its trace keys (LB1.10; LP2 draft):
    /// `c600_run::interp::Options::relation`.
    pub relation: Option<Relation>,
    /// The shares of steps that the run takes without asking: `c600_run::interp::Options::shares` (OV-11).
    pub shares: u64,
}

impl JobOptions {
    /// Test tariffs, rows kept, no seed, the tool-authoring profile, no capability, the interim policy, source ranges
    /// on, no built-in column, no menu alphabet, no trace relation and no share.
    pub fn new(limits: Amounts) -> JobOptions {
        JobOptions {
            limits,
            tariffs: Tariffs::TEST,
            draft: DraftTariffs::TEST,
            seed: None,
            record: true,
            profile: Profile::ToolAuthoring,
            grant: Vec::new(),
            declassifiers: Vec::new(),
            policy: None,
            source_ranges: true,
            built_in: None,
            menu: None,
            relation: None,
            shares: 0,
        }
    }
}

/// One program run: the source bytes of its `.6cs` files, the entry and its arguments.
#[derive(Clone, Debug)]
pub struct Job {
    pub sources: Vec<Vec<u8>>,
    pub module: String,
    pub entry: String,
    pub args: Vec<Value>,
    pub options: JobOptions,
}

/// Where a job was refused before its first metered operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A source file has syntax diagnostics.
    Parse,
    /// The parsed files do not lower to one IR program.
    Lower,
    /// The checker or the admission of the entry refused the program.
    Admit,
    /// The interpreter refused the IR (`c600_run::interp::load`).
    Load,
    /// The interpreter refused the entry or its arguments (`Loaded::run`).
    Start,
}

/// A refusal before any operation is metered. `codes` are the stable codes of the diagnostics or of the refusal;
/// a lowering error has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub stage: Stage,
    pub codes: Vec<String>,
    pub detail: String,
}

/// How a job ended inside the runtime.
#[derive(Debug)]
pub enum Ended {
    /// The run's meter record, and the value and output bytes when it completed.
    Ran(Run),
    Refused(Refused),
}

struct Ranges<'a>(&'a Lowered);

impl SourceRanges for Ranges<'_> {
    fn range(&self, module: &str, function: &str, path: &str) -> Option<SourceRange> {
        let map = self.0.source(module)?;
        let span = map.span(function, path)?;
        Some(SourceRange { digest: map.digest.clone(), start: span.start, end: span.end })
    }
}

fn refused(stage: Stage, codes: Vec<String>, detail: String) -> Ended {
    Ended::Refused(Refused { stage, codes, detail })
}

/// Parses, lowers, admits, loads and runs a job against `host` in this process, with the frame bound of the run in
/// the runtime's own process at both ends (review finding FREEZE-08). A job that the parent could not send is refused
/// first, as [`crate::parent::Runtime::run`] refuses it: arguments without a canonical transfer form at the start
/// stage with `PS1:input.noncanonical_value`, and a job whose `run` frame would exceed [`MAX_FRAME`] at the start stage
/// with `KN7:resource_limit.host_exhausted` ([`job_frame`]). A result whose `done` frame would exceed the bound ends
/// as the child ends it ([`fit_done`]).
pub fn run_in_process(job: &Job, host: &mut dyn Host, cancel: Option<&dyn Cancel>) -> Ended {
    if let Err(r) = job_frame(1, job) {
        return Ended::Refused(r);
    }
    execute(job, host, cancel)
}

/// The `run` frame of `job` as run `run`, or the start refusal of a job that cannot be sent: an argument without a
/// canonical transfer form (`PS1:input.noncanonical_value`), or a frame above [`MAX_FRAME`]
/// (`KN7:resource_limit.host_exhausted`: the way to the runtime is part of the host, as for a call above the bound;
/// review finding FREEZE-08). The frame's size does not depend on `run`, a fixed-width field.
pub(crate) fn job_frame(run: u64, job: &Job) -> Result<Vec<u8>, Refused> {
    let mut e = Enc::new();
    if encode_run(run, job, &mut e).is_err() {
        return Err(Refused {
            stage: Stage::Start,
            codes: vec![code::NONCANONICAL_VALUE.to_string()],
            detail: "an argument has no canonical transfer form".into(),
        });
    }
    if e.bytes.len() > MAX_FRAME {
        return Err(Refused {
            stage: Stage::Start,
            codes: vec![code::HOST_EXHAUSTED.to_string()],
            detail: format!("the job takes {} bytes, above the frame bound of {MAX_FRAME}", e.bytes.len()),
        });
    }
    Ok(e.bytes)
}

/// The child's run of a job that reached it, and so fits its frame: [`run_in_process`] without the job's frame check.
pub(crate) fn execute(job: &Job, host: &mut dyn Host, cancel: Option<&dyn Cancel>) -> Ended {
    fit_done(compile_and_run(job, host, cancel))
}

/// A run whose `done` frame would exceed [`MAX_FRAME`] ends as an error with `KN7:resource_limit.host_exhausted` at
/// `entry#done`, after its last operation, without its value and output (review finding FREEZE-08): the way back from
/// the runtime is part of the host, as for an answer above the bound. Its counters stay, and so do its rows and child
/// records when they fit the frame without the value and output; otherwise those are dropped too. Both executors end
/// such a run here with the same summary, the child before it writes the frame. The frame's size does not depend on
/// the run and acknowledgement numbers, fixed-width fields. A refusal and a run that fits are kept as they are.
pub(crate) fn fit_done(ended: Ended) -> Ended {
    let fits = |ended: &Ended| {
        let mut e = Enc::new();
        // A result without a transfer encoding is left to the child's own check.
        encode_done(1, 0, ended, &mut e).map_or(true, |()| e.bytes.len() <= MAX_FRAME)
    };
    if fits(&ended) {
        return ended;
    }
    let Ended::Ran(run) = ended else { return ended };
    let position =
        Position { at: "entry#done".into(), phase: "effect", scope: "root".into(), source: None, failed_fact: None };
    let summary =
        Summary { outcome: Outcome::Error, code: Some(code::HOST_EXHAUSTED), stop: Some(position), ..run.summary };
    let kept = Ended::Ran(Run { summary: summary.clone(), value: None, output: None });
    if fits(&kept) {
        return kept;
    }
    Ended::Ran(Run {
        summary: Summary { rows: Vec::new(), children: Vec::new(), ..summary },
        value: None,
        output: None,
    })
}

/// Admits the job's entry under the policy table that its approval names, as `c600_module::admit_program_under` approved
/// it (OV-5).
fn admit_v1(program: &Program, job: &Job, v1: &EntryPolicy, grant: &Grant) -> Result<Admission, IrError> {
    let refuse = |detail: &str| Err(IrError(detail.to_string()));
    if job.options.profile != Profile::Solving {
        return refuse("policy table version 1's author classes are the solving profile's (OV-5)");
    }
    let Some(table) = PolicyTable::named(&v1.identity).map_err(|e| IrError(e.to_string()))? else {
        return refuse("the job names another policy table than those that the runtime knows (BND.27, BND.28)");
    };
    let (module, entry) = (job.module.as_str(), job.entry.as_str());
    match v1.class {
        AuthorClass::BuiltIn => refuse("a built-in entry is admitted by its class rows, never as an author's (BND.57)"),
        AuthorClass::Unknown => refuse("author `unknown` is never approved: no row admits it (BND.21)"),
        AuthorClass::ForkedBuiltIn => {
            let lineage: Vec<&str> = v1.lineage.iter().map(String::as_str).collect();
            admit_fork_under(&table, program, module, entry, &lineage, &v1.research, grant, &v1.shipped)
        }
        class => admit_on(v1.puzzle, &table, program, module, entry, class, grant, &v1.shipped),
    }
}

fn compile_and_run(job: &Job, host: &mut dyn Host, cancel: Option<&dyn Cancel>) -> Ended {
    let mut files = Vec::with_capacity(job.sources.len());
    for source in &job.sources {
        let file = parse(source);
        if !file.diagnostics.is_empty() {
            let codes = file.diagnostics.iter().map(|d| d.code.to_string()).collect();
            let detail = file.diagnostics.iter().map(|d| format!("{}: {}", d.code, d.message)).collect::<Vec<_>>();
            return refused(Stage::Parse, codes, detail.join("\n"));
        }
        files.push(file);
    }
    let lowered = match lower(&files) {
        Ok(lowered) => lowered,
        Err(e) => return refused(Stage::Lower, Vec::new(), e.to_string()),
    };
    let o = &job.options;
    let declassifiers: Vec<&str> = o.declassifiers.iter().map(String::as_str).collect();
    let policy = Policy::enabling(&declassifiers);
    let grant = Grant::of(&o.grant);
    let admission = match (&o.built_in, &o.policy) {
        (None, None) => admit(&lowered.program, &job.module, &job.entry, o.profile, &grant, &policy),
        (None, Some(v1)) => admit_v1(&lowered.program, job, v1, &grant),
        (Some(_), Some(_)) => {
            let detail = "a job names class rows or policy table version 1, never both (OV-5, BND.57)";
            return refused(Stage::Admit, Vec::new(), detail.into());
        }
        (Some(_), None) if o.profile != Profile::Solving => {
            let detail = "the built-in column is the solving profile's: a job that names class rows runs in the \
                          solving profile (chapter 07 section 8)";
            return refused(Stage::Admit, Vec::new(), detail.into());
        }
        (Some(rows), None) => admit_built_in(&lowered.program, &job.module, &job.entry, rows, &grant, &policy),
    };
    let admission = match admission {
        Ok(admission) => admission,
        Err(e) => return refused(Stage::Admit, Vec::new(), e.to_string()),
    };
    if !admission.is_admitted() {
        let codes = admission.diagnostics.iter().map(|d| d.code.to_string()).collect();
        let detail = admission
            .diagnostics
            .iter()
            .map(|d| format!("{}: {}.{} at {}: {}", d.code, d.module, d.function, d.path, d.note))
            .collect::<Vec<_>>();
        return refused(Stage::Admit, codes, detail.join("\n"));
    }
    let loaded = match load(&lowered.program) {
        Ok(loaded) => loaded,
        Err(r) => return refused(Stage::Load, vec![r.code.to_string()], r.detail),
    };
    let ranges = Ranges(&lowered);
    let path: Vec<&str> = o.seed.as_ref().map(|(_, p)| p.iter().map(String::as_str).collect()).unwrap_or_default();
    let options = Options {
        limits: o.limits,
        tariffs: o.tariffs,
        draft: o.draft,
        seed: o.seed.as_ref().map(|(seed, _)| (seed.as_slice(), path.as_slice())),
        record: o.record,
        cancel,
        sources: if o.source_ranges { Some(&ranges) } else { None },
        menu: o.menu.as_ref(),
        relation: o.relation.as_ref(),
        shares: o.shares,
    };
    match loaded.run(&job.module, &job.entry, job.args.clone(), host, &options) {
        Ok(run) => Ended::Ran(run),
        Err(r) => refused(Stage::Start, vec![r.code.to_string()], r.detail),
    }
}
