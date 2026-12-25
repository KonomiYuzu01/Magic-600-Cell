//! The representations tool's rows through the command and source routes (LP3 plan, C6: its rows meet C5's item 1).
//! A test host serves the six rows `rows::NEEDS` marks served with the entries it names (`CommandLayer::serve_row`),
//! installs C5's provenance reader, and runs the tool's own entry for each job the layer admits: on the job's
//! arguments, at the job's revision, under the run limits of the job's budget (KN7.7, `c600_tools::tool::limits`), in
//! process on `c600-run` through the run-time boundary, in the solving context that C5's
//! `c600_tools::tool::Tool::context` gives the 600-cell-Full tool's runs. It reports what the run's sinks gave
//! (`CommandLayer::finish_program_job_with`).
//!
//! The command route is the shell's invocation of a row: the layer checks the arguments' forms and admits a program
//! job, the host runs the entry, and the layer completes the job as the row's kind says. The source route is the same
//! entry run through the runtime on the same arguments and state, with no command layer.
//!
//! Drafts of this host, which settle nothing for the layer, the runtime or the chapters:
//!
//! - The engine side answers the entries' two snapshot reads, `filter.preview` and `structure.compare`, with the kernel
//!   rows that C5's host bridge serves them with (`c600_tools::kernel_rows::filter_preview` and `structure_compare`)
//!   on the session's command layer, and grants nothing else. The rows are LP2's `CommandLayer::layer_counts` and
//!   `compare_cells`, which read no state, so they answer the same at every revision.
//! - A job's arguments map to the entry's parameters by name: a cell, a layer and each member to a natural, the
//!   choice words and the name to text, a `FilterPreviewRef` to a record of its epoch and job, and the cells of a
//!   `CellIdPair` to two naturals. `filter_counts` takes the layer predicate that `filter.preview`'s `FilterRef` names,
//!   as a record of its cell and layer, which the host reads from the record `structure.layer` the layer holds: the
//!   layer resolved the reference when it admitted the job, so the record is the one the predicate's job wrote, and no
//!   write has replaced it since. The entry does not take `revision`, which only the layer checks. A member outside 0
//!   to 177,119 and a malformed `FilterPreviewRef` never reach the host: the layer refuses them at admission with its
//!   argument-form code.
//! - What a run published and wrote is read back from its canonical bytes as the layer's JSON, where an integer is
//!   `{"int": "n"}`, and a record's provenance is the text of its block.
//! - A job's run takes the blocks the job holds (`ProgramJob::inputs`) as its inputs. A shell invocation carries none:
//!   its arguments are what the solver entered, so the host gives the run a manual record under C5's draft contract
//!   (`named_word_block`). A running program's invocation carries one block, which its host builds from the run's
//!   context and passes with `invoke_with_inputs` (LP2's pull request 264): the block of what the run produces
//!   (`Boundary::block`), which covers every argument the run passes. A run that read a record it stored before it
//!   invoked would also have that record's block among its parts, which only the run's boundary knows, so these blocks
//!   stand for a run that has read none. A running program's job without blocks fails with
//!   `LG3:capability.not_granted`, and the host runs nothing.

mod common;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use c600_command::{
    code, saved_set_record, ActionHint, Caller, CommandLayer, Completion, Direction, Error, Invocation, JobOutput,
    Kind, Overlay, ProgramJob, Receipt, RecordValue, RecordWrite, ResultRef, Revision, SavedSet, Secret, Status,
    StoredFilter, Table, Transaction, TransactionKind, UndoClass,
};
use c600_digest::sha256;
use c600_display::plan::ObjectId;
use c600_kernel::json::{self, Value as Json};
use c600_repr::applied::{Applied, Members, Unavailable};
use c600_repr::layout::Representation;
use c600_repr::rows::NEEDS;
use c600_repr::tool::{self, MODULE, SOURCE};
use c600_run::boundary::{Boundary, Context, Place, Store};
use c600_run::interp::{load, Host, Loaded, Options, Request, RowTariff, Sink};
use c600_run::provenance::{self, field, Author, Producer, Profile};
use c600_run::value::Value;
use c600_tools::bridge::base;
use c600_tools::kernel_rows;
use c600_tools::tool::{checker, contract, limits, lower_source, named_word_block, pins};
use c600_tools::workspace;

use common::*;

/// The engine side of one run on a session's command layer: the entries' two snapshot reads, answered by the kernel
/// rows C5's host bridge serves them with (`kernel_rows::filter_preview` and `kernel_rows::structure_compare`), and the
/// views the run publishes, in order. It grants nothing else.
struct Engine<'l> {
    layer: &'l CommandLayer,
    views: Vec<Vec<u8>>,
}

impl Host for Engine<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match request {
            Request::SnapshotWith { query, arg, ty } if *query == kernel_rows::FILTER_PREVIEW => {
                kernel_rows::filter_preview_read_tariff(arg, ty)
            }
            Request::SnapshotWith { query, arg, ty } if *query == kernel_rows::STRUCTURE_COMPARE => {
                kernel_rows::structure_compare_read_tariff(arg, ty)
            }
            _ => Err(code::NOT_GRANTED),
        }
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::SnapshotWith { query, arg, ty } if *query == kernel_rows::FILTER_PREVIEW => {
                kernel_rows::filter_preview(self.layer, arg, ty)
            }
            Request::SnapshotWith { query, arg, ty } if *query == kernel_rows::STRUCTURE_COMPARE => {
                kernel_rows::structure_compare(self.layer, arg, ty)
            }
            _ => Err(code::NOT_GRANTED),
        }
    }

    fn sink(&mut self, sink: &Sink, _: &Value, bytes: &[u8]) -> Result<(), &'static str> {
        match sink {
            Sink::View => {
                self.views.push(bytes.to_vec());
                Ok(())
            }
            _ => Err(code::NOT_GRANTED),
        }
    }
}

/// A host of the representations tool: the shipped source, lowered, admitted and loaded once.
struct ToolHost {
    loaded: Loaded,
    /// Whether each served row's entry holds a state read: its admission's capability separation (BND.22).
    reads_state: BTreeMap<&'static str, bool>,
    /// The inputs of each run this host made, in order: the blocks the context its boundary took holds.
    runs: RefCell<Vec<Vec<Vec<u8>>>>,
}

impl ToolHost {
    /// The shipped source, lowered and loaded, with each served row's entry admitted under the built-in column.
    fn new() -> ToolHost {
        let program = lower_source(SOURCE).expect("the shipped source lowers");
        let mut reads_state = BTreeMap::new();
        for entry in NEEDS.iter().filter(|need| need.served).map(|need| need.entry.expect("an entry")) {
            let admission = tool::admit(&program, MODULE, entry).expect("checked");
            assert!(admission.is_admitted(), "{entry}: {:?}", admission.codes());
            reads_state.insert(entry, admission.separation.reads_state);
        }
        ToolHost { loaded: load(&program).expect("the shipped source loads"), reads_state, runs: RefCell::default() }
    }

    /// The context of one run of `entry` at `revision` in the solving profile (BND.17, BND.22): the tool as a built-in
    /// producer, with `inputs` as the blocks of its arguments.
    fn context(&self, entry: &str, run: &str, revision: &Revision, inputs: Vec<Vec<u8>>) -> Context {
        let producer = Producer {
            contract: contract(),
            checker: Some(checker()),
            author: Author::BuiltIn,
            module: sha256(SOURCE.as_bytes()),
            entry: entry.to_owned(),
            profile: Profile::Solving,
        };
        Context {
            run: run.to_owned(),
            base: base(revision),
            producer,
            reads_state: self.reads_state[entry],
            inputs,
            pins: pins(),
        }
    }

    /// The provenance blocks a host gives a running program's invocation (BND.22), built from the context of the run
    /// `run` of `entry` at `revision` on `layer`, which took the solver's word as its input: one block, that of what
    /// the run produces (`Boundary::block`, BND.24), for every argument the run passes.
    fn blocks(&self, layer: &CommandLayer, entry: &str, run: &str, revision: &Revision) -> Vec<Vec<u8>> {
        let (mut engine, mut store) = (Engine { layer, views: Vec::new() }, Store::default());
        let context = self.context(entry, run, revision, vec![named_word_block()]);
        vec![Boundary::new(&mut engine, &mut store, context).block()]
    }

    /// Runs the entry of `job` on `args` at the job's revision, under the run limits of the job's budget (KN7.7), with
    /// `inputs` as the blocks of its arguments, through the run-time boundary onto the engine side on `layer` and gives
    /// what the run's sinks gave, as the layer takes it. A refusal before the run and a stopped run are errors with
    /// their codes.
    fn run(
        &self,
        layer: &CommandLayer,
        job: &ProgramJob,
        args: Vec<Value>,
        run: &str,
        inputs: Vec<Vec<u8>>,
    ) -> Result<JobOutput, Error> {
        let entry = job.overlay.entry.as_str();
        let mut engine = Engine { layer, views: Vec::new() };
        let mut store = Store::default();
        let context = self.context(entry, run, &job.revision, inputs);
        self.runs.borrow_mut().push(context.inputs.clone());
        let ran = {
            let mut boundary = Boundary::new(&mut engine, &mut store, context);
            self.loaded.run(MODULE, entry, args, &mut boundary, &Options::new(limits(job.budget)))
        };
        let ran = ran.map_err(|refusal| Error::new(refusal.code, refusal.detail))?;
        let Some(output) = ran.output else {
            let stop = ran.summary.code.unwrap_or(code::NOT_GRANTED);
            return Err(Error::new(stop, format!("the run of `{entry}` stopped")));
        };
        let mut records = BTreeMap::new();
        for (place, stored) in store.records {
            let Place::Workspace(name) = place else {
                return Err(Error::new(code::NOT_GRANTED, "the tool writes no file"));
            };
            let provenance = String::from_utf8(stored.block).expect("a canonical block is text");
            records.insert(name, RecordValue { payload: read(&stored.bytes), provenance });
        }
        let views = engine.views.iter().map(|bytes| read(bytes)).collect();
        Ok(JobOutput { value: read(&output), views, records })
    }

    /// The host's side of the command route: takes the layer's next program job, runs the job's entry on its
    /// arguments at its revision, with the job's blocks as the run's inputs, and reports the output. A shell job
    /// without blocks runs on the manual record of a word the solver named; a running program's job without blocks
    /// fails without a run.
    fn serve_next(&self, layer: &mut CommandLayer) -> Option<(ProgramJob, Result<JobOutput, Error>, Receipt)> {
        let job = layer.take_program_job()?;
        let inputs = match (&job.caller, job.inputs.is_empty()) {
            (_, false) => Ok(job.inputs.clone()),
            (Caller::Shell, true) => Ok(vec![named_word_block()]),
            (Caller::Runtime { .. }, true) => {
                Err(Error::new(code::NOT_GRANTED, "a running program's job carries no block for its arguments"))
            }
        };
        let output = inputs.and_then(|inputs| {
            let args = entry_args(layer, &job.row, &job.args)?;
            self.run(layer, &job, args, &format!("job/{}", job.job), inputs)
        });
        let receipt = layer.finish_program_job_with(job.job, output.clone()).expect("the job was running");
        Some((job, output, receipt))
    }
}

/// What a host does at every open: serves each row the list marks served with its entry, and installs C5's provenance
/// reader, which checks every record's block (PS1.16).
fn serve(layer: &mut CommandLayer) {
    for need in NEEDS.iter().filter(|need| need.served) {
        let overlay = Overlay { module: MODULE.to_owned(), entry: need.entry.expect("an entry").to_owned() };
        layer.serve_row(need.row, overlay).unwrap_or_else(|error| panic!("{}: {error:?}", need.row));
    }
    workspace::install(layer);
}

/// Canonical bytes (c600-json-1) read as the layer's JSON.
fn read(bytes: &[u8]) -> Json {
    json::parse(bytes).expect("canonical bytes read as JSON")
}

/// An integer as the canonical form writes it.
fn int(n: u64) -> Json {
    json::object([("int", Json::String(n.to_string()))])
}

fn text(s: &str) -> Json {
    Json::String(s.to_owned())
}

fn ints(items: &[i64]) -> Json {
    Json::Array(items.iter().map(|&n| Json::Int(n)).collect())
}

fn form(name: &str) -> Error {
    Error::new(code::ARGUMENT_FORM, format!("`{name}` is no argument the entry takes"))
}

/// A natural as the canonical form writes it, `{"int": "n"}`, read back.
fn read_nat(value: &Json) -> Option<u64> {
    value.get("int")?.as_str()?.parse().ok()
}

/// The entry's arguments for a job's arguments on `layer`, by name (a draft of this host). `filter.preview`'s entry
/// takes the layer predicate its `FilterRef` names: the record `structure.layer` that the predicate's job wrote, the
/// one record the tool's `layer_predicate` entry writes. The layer resolved the reference when it admitted the job, so
/// the record it holds is still that write.
fn entry_args(layer: &CommandLayer, row: &str, args: &Json) -> Result<Vec<Value>, Error> {
    let arg = |name: &str| args.get(name).ok_or_else(|| form(name));
    let nat = |value: &Json, name: &str| value.as_i64().filter(|n| *n >= 0).map(Value::int).ok_or_else(|| form(name));
    let string = |name: &str| arg(name)?.as_str().map(Value::text).ok_or_else(|| form(name));
    Ok(match row {
        "filter.preview" => {
            let predicate = &layer.record("structure.layer").ok_or_else(|| form("predicate"))?.payload;
            let field = |key: &str| predicate.get(key).and_then(read_nat).ok_or_else(|| form("predicate"));
            vec![Value::record(vec![("cell", Value::int(field("cell")?)), ("layer", Value::int(field("layer")?))])]
        }
        "filter.apply" => {
            let preview = arg("preview")?;
            let field = |key: &str| preview.get(key).ok_or_else(|| form("preview")).and_then(|n| nat(n, "preview"));
            vec![Value::record(vec![("epoch", field("epoch")?), ("job", field("job")?)])]
        }
        "view.effect.scope" => vec![string("scope")?],
        "set.save" => {
            let members = arg("members")?.as_array().ok_or_else(|| form("members"))?;
            let members = members.iter().map(|member| nat(member, "members")).collect::<Result<_, _>>()?;
            vec![string("kind")?, Value::list(members), string("name")?]
        }
        "structure.compare" => match arg("cells")?.as_array() {
            Some([first, second]) => vec![nat(first, "cells")?, nat(second, "cells")?],
            _ => return Err(form("cells")),
        },
        "structure.layer" => vec![nat(arg("cell")?, "cell")?, nat(arg("layer")?, "layer")?],
        _ => return Err(Error::new(code::ROW_NOT_BUILT, format!("this host serves no `{row}`"))),
    })
}

/// The arguments of each invocation in [`command_route`] as the entry takes them, for the source route. `preview` is
/// the job and epoch of the `filter.preview` invocation ([`preview_parts`]), whose filter preview `filter.apply` names.
fn typed(row: &str, preview: (u64, u64)) -> Vec<Value> {
    match row {
        "structure.layer" => vec![Value::int(7), Value::int(2)],
        "filter.preview" => vec![Value::record(vec![("cell", Value::int(7)), ("layer", Value::int(2))])],
        "filter.apply" => {
            let (job, epoch) = preview;
            vec![Value::record(vec![("epoch", Value::int(epoch)), ("job", Value::int(job))])]
        }
        "view.effect.scope" => vec![Value::text("complete")],
        "set.save" => {
            vec![Value::text("identity"), Value::list(vec![Value::int(3), Value::int(5)]), Value::text("pair")]
        }
        "structure.compare" => vec![Value::int(1), Value::int(2)],
        _ => unreachable!("{row} is not served"),
    }
}

/// What the entry of each invocation in [`command_route`] publishes and writes, `preview` as in [`typed`]. The two
/// queries publish the kernel's answers for the predicate's cell 7 and layer 2 and for cells 1 and 2, which read no
/// state.
fn expected(row: &str, preview: (u64, u64)) -> (Vec<Json>, Option<Json>) {
    let size = |n: usize| int(n as u64);
    match row {
        "filter.preview" => {
            let counts = kernel().layer_counts(7, 2).expect("a layer of cell 7");
            let fields = [("cell", 7), ("layer", 2), ("pieces", counts.pieces), ("slots", counts.slots)];
            (vec![json::object(fields.map(|(name, n)| (name, size(n))))], None)
        }
        "structure.compare" => {
            let compared = kernel().compare_cells(1, 2).expect("two cells");
            (vec![json::object([("first", int(1)), ("second", int(2)), ("steps", size(compared.steps))])], None)
        }
        "filter.apply" => {
            let (job, epoch) = preview;
            (Vec::new(), Some(json::object([("epoch", int(epoch)), ("job", int(job))])))
        }
        "view.effect.scope" => (vec![text("complete")], None),
        "set.save" => {
            let members = Json::Array(vec![int(3), int(5)]);
            (Vec::new(), Some(json::object([("kind", text("identity")), ("members", members), ("name", text("pair"))])))
        }
        "structure.layer" => (Vec::new(), Some(json::object([("cell", int(7)), ("layer", int(2))]))),
        _ => unreachable!("{row} is not served"),
    }
}

/// What the layer writes for a row's output at the job's revision and the digest its result reference carries: the
/// output's records and digest, except that `set.save` writes the saved set's own record `set/<name>` and carries the
/// exact set's digest (`c600_command::sets`), and `filter.apply` publishes the durable versioned `filter-1` definition
/// under `filter.apply` and carries its durable digest (`c600_command::filter`).
fn written(row: &str, output: &JobOutput, revision: &Revision) -> (String, Vec<RecordWrite>) {
    if row == "filter.apply" {
        let entry = &output.records["filter.apply"];
        let def = StoredFilter::from_legacy_layer(&revision.identity, 7, 2);
        let value = RecordValue { payload: def.to_payload(), provenance: entry.provenance.clone() };
        return (def.digest(), vec![RecordWrite { name: "filter.apply".to_owned(), value: Some(value) }]);
    }
    if row != "set.save" {
        let write =
            |(name, value): (&String, &RecordValue)| RecordWrite { name: name.clone(), value: Some(value.clone()) };
        return (output.digest(), output.records.iter().map(write).collect());
    }
    let entry = &output.records["set.save"];
    let set = SavedSet::from_entry(&entry.payload).expect("the entry's record");
    let model = &revision.identity;
    let value = RecordValue { payload: set.payload(model, revision), provenance: entry.provenance.clone() };
    (set.digest(model), vec![RecordWrite { name: saved_set_record(&set.name), value: Some(value) }])
}

/// One served row's invocation from the shell, and what the host and the layer made of it.
struct Served {
    row: &'static str,
    /// The revision, the durable log's length and the undo hint before the invocation and after its completion.
    before: (Revision, usize, Option<ActionHint>),
    after: (Revision, usize, Option<ActionHint>),
    /// The durable log's last action after the completion.
    last: Option<Transaction>,
    job: ProgramJob,
    output: JobOutput,
    receipt: Receipt,
}

/// The job and epoch of the `filter.preview` invocation among `served`: the parts of the `FilterPreviewRef` that names
/// the filter preview the layer keeps for it.
fn preview_parts(served: &[Served]) -> (u64, u64) {
    let one = served.iter().find(|one| one.row == "filter.preview").expect("invoked before `filter.apply`");
    (one.job.job, one.job.revision.epoch)
}

/// Invokes the six served rows from the shell, the host running each job as the layer admits it. `filter.preview`
/// takes the result reference of the `structure.layer` invocation before it as its predicate, which the layer resolves
/// at admission to the record that invocation wrote, and the current revision, which that invocation moved.
/// `filter.apply` names the filter preview the layer keeps for that `filter.preview` job, by the reference the layer
/// gives for it; the preview is still fresh, since no state moved and no record its filter read was written since.
fn command_route(host: &ToolHost, session: &mut Session) -> Vec<Served> {
    let mut served: Vec<Served> = Vec::new();
    let rows =
        ["structure.layer", "filter.preview", "filter.apply", "view.effect.scope", "set.save", "structure.compare"];
    for row in rows {
        let args = match row {
            "structure.layer" => json::object([("cell", Json::Int(7)), ("layer", Json::Int(2))]),
            "filter.preview" => {
                let prepared = served.iter().find(|s| s.row == "structure.layer").expect("invoked first");
                let job = i64::try_from(prepared.job.job).expect("a small job ID");
                let predicate = json::object([("digest", text(&prepared.output.digest())), ("job", Json::Int(job))]);
                json::object([("predicate", predicate), ("revision", session.layer.revision().to_json())])
            }
            "filter.apply" => {
                let (job, _) = preview_parts(&served);
                let kept = session.layer.filter_preview(job).expect("the layer keeps the filter preview");
                json::object([("preview", kept.reference())])
            }
            "view.effect.scope" => json::object([("scope", text("complete"))]),
            "set.save" => {
                json::object([("kind", text("identity")), ("members", ints(&[3, 5])), ("name", text("pair"))])
            }
            _ => json::object([("cells", ints(&[1, 2]))]),
        };
        let before = session.fixed();
        let started = session.shell.invoke(&mut session.layer, row, args).expect("prepared");
        let Status::Running(id) = started.status else { panic!("{row}: {:?}", started.status) };
        let (job, output, receipt) = host.serve_next(&mut session.layer).expect("the row's job");
        assert_eq!(job.job, id, "{row}");
        let output = output.unwrap_or_else(|error| panic!("{row}: {error:?}"));
        let (after, last) = (session.fixed(), session.layer.store().log.last().cloned());
        served.push(Served { row, before, after, last, job, output, receipt });
    }
    served
}

/// Each of the six served rows, invoked from the shell, runs the entry `rows::NEEDS` names on the job's arguments and
/// state and completes as its kind says. The two queries (`filter.preview`, `structure.compare`) and the view
/// (`view.effect.scope`) complete transiently at the job's revision with the output's digest as the result reference:
/// no revision moves, the durable log keeps its length and nothing is written; the two queries' views are the
/// kernel's layer counts and cell comparison, and the view's is the scope. The three workspace rows
/// (`filter.apply`, `set.save`, `structure.layer`) each complete as one durable workspace action at a revision whose
/// workspace number is one higher. `filter.apply`'s and `structure.layer`'s write the entry's record through C5's
/// reader, with the output's digest as the result reference; `set.save`'s writes the saved set's own record `set/pair`
/// with the exact set's digest. `filter.apply`'s record is the `FilterPreviewRef` it applied. H-08 gives the three
/// rows the undo class `workspace` (LB7.2; `set.save` and `structure.layer` since the command table's freeze), so the
/// next undo targets each one's action as it completes. Undo then inverts them in the reverse order (`set.save`,
/// `filter.apply`, `structure.layer`): each undo removes that action's record, keeps the records of the actions beneath
/// it and moves no state. The undo after them inverts the commit. Covers no conformance ID: it is C6's evidence for the
/// command route.
#[test]
fn each_served_row_runs_its_entry_and_completes_as_its_kind_says() {
    let host = ToolHost::new();
    let mut session = session();
    session.commit(&[1]);
    serve(&mut session.layer);
    let commit = session.layer.undo_hint(Direction::Undo).expect("the commit").target;
    let served = command_route(&host, &mut session);
    let rows: BTreeSet<&str> = served.iter().map(|one| one.row).collect();
    assert_eq!(rows, NEEDS.iter().filter(|need| need.served).map(|need| need.row).collect());

    let (preview, mut target) = (preview_parts(&served), commit);
    for one in &served {
        let (row, job, output) = (one.row, &one.job, &one.output);
        let need = NEEDS.iter().find(|need| need.row == row).expect("a listed row");
        assert_eq!((job.kind, &job.caller, &job.revision), (need.kind, &Caller::Shell, &one.before.0), "{row}");
        assert_eq!((job.overlay.module.as_str(), Some(job.overlay.entry.as_str())), (MODULE, need.entry), "{row}");
        let (views, record) = expected(row, preview);
        assert_eq!((&output.value, &output.views), (&Json::Null, &views), "{row}");
        let records: Vec<(&str, &Json)> =
            output.records.iter().map(|(name, value)| (name.as_str(), &value.payload)).collect();
        assert_eq!(records, record.iter().map(|payload| (row, payload)).collect::<Vec<_>>(), "{row}");

        let mut revision = one.before.0.clone();
        if need.kind == Kind::Workspace {
            revision.workspace += 1;
        }
        let (digest, writes) = written(row, output, &job.revision);
        let result = Some(ResultRef { job: Some(job.job), digest: digest.clone() });
        let completion = Completion { kind: need.completion, revision: revision.clone(), result };
        assert_eq!(one.receipt.status, Status::Completed(completion), "{row}");
        if need.kind == Kind::Workspace {
            let last = one.last.as_ref().expect("a durable action");
            assert_eq!((last.kind, last.job, &last.records), (TransactionKind::Workspace, Some(job.job), &writes));
            assert_eq!(last.result, Some(digest), "{row}");
            assert_eq!((&one.after.0, one.after.1), (&revision, one.before.1 + 1), "{row}");
            if need.undo == UndoClass::Workspace {
                target = last.order;
            }
            assert_eq!(one.after.2.map(|hint| hint.target), Some(target), "{row}: the undo target");
        } else {
            assert_eq!(one.after, one.before, "{row}: nothing moves or is written");
        }
    }
    let writes: Vec<RecordWrite> =
        served.iter().flat_map(|one| written(one.row, &one.output, &one.job.revision).1).collect();
    for write in &writes {
        assert_eq!(session.layer.record(&write.name), write.value.as_ref(), "{}", write.name);
    }

    // The undo class `workspace` of the three workspace rows: each undo inverts the last workspace action left,
    // removing its record and keeping those beneath it, and the undo after them inverts the commit.
    let mut actions: Vec<(u64, Vec<RecordWrite>)> = served
        .iter()
        .filter(|one| NEEDS.iter().any(|need| need.row == one.row && need.kind == Kind::Workspace))
        .map(|one| {
            let order = one.last.as_ref().expect("a durable action").order;
            (order, written(one.row, &one.output, &one.job.revision).1)
        })
        .collect();
    assert_eq!(actions.len(), 3);
    assert_eq!(actions.last().map(|(order, _)| *order), Some(target), "the last workspace action is on top");
    let committed = session.layer.snapshot().digest().to_owned();
    let undo = |session: &mut Session, undone: u64, digest: &str| {
        let hint = session.layer.undo_hint(Direction::Undo).expect("an undo target");
        assert_eq!(hint.target, undone);
        let undo = session.shell.invoke(&mut session.layer, "session.undo", json::object([("hint", hint.to_json())]));
        let undo = undo.expect("prepared");
        assert!(matches!(undo.status, Status::Committed(_)), "{:?}", undo.status);
        assert_eq!(session.layer.snapshot().digest(), digest);
    };
    while let Some((order, writes)) = actions.pop() {
        undo(&mut session, order, &committed);
        for write in &writes {
            assert_eq!(session.layer.record(&write.name), None, "{} is undone", write.name);
        }
        for write in actions.iter().flat_map(|(_, writes)| writes) {
            assert_eq!(session.layer.record(&write.name), write.value.as_ref(), "{} stays", write.name);
        }
    }
    undo(&mut session, commit, kernel().solved().digest());
}

/// The same entry on the source route, this host's own run of it in process through `c600-run`'s boundary (not C5's
/// runner `c600-lp3-source` or the runtime's own process) on the same arguments at the job's revision, under the job's
/// budget and with no command layer, gives what the command route gave; the engine side answers both routes' reads from
/// the session's layer. For `filter.preview` the run takes the layer predicate that the `FilterRef` names, as a record
/// of its cell and layer; only the layer checks the reference and the revision. For `filter.apply` the run takes the
/// `FilterPreviewRef` as a record of its epoch and job. The two routes give the same returned value, the same published
/// views and the same records, payload and provenance block, so the applied filter, the saved set and the prepared
/// predicate the layer holds are the ones the run stored (for `set.save`, the saved set its record names), and the
/// completion's result reference is the source run's digest (for `set.save`, the exact set's). What differs is by
/// design: only the command route has a receipt (command ID, request digest, caller and job), the layer's form and
/// revision checks, `filter.apply`'s gate `fresh_filter_preview` and, for a workspace row, the durable action, the
/// workspace revision it moves and its undo entry; on the source route the records stay in the
/// run's store, and the layer's revision, log and undo hint do not move. The run's name differs and appears in no
/// output, since no entry proposes. Covers no conformance ID: it is C6's evidence for C5's item 1.
#[test]
fn the_source_route_gives_the_command_routes_value_views_and_records() {
    let host = ToolHost::new();
    let mut session = session();
    session.commit(&[1]);
    serve(&mut session.layer);
    let served = command_route(&host, &mut session);
    let preview = preview_parts(&served);
    for one in &served {
        let (row, job) = (one.row, &one.job);
        let fixed = session.fixed();
        let (name, inputs) = (format!("source/{row}"), vec![named_word_block()]);
        let source = host.run(&session.layer, job, typed(row, preview), &name, inputs);
        let source = source.unwrap_or_else(|error| panic!("{row}: {error:?}"));
        assert_eq!(session.fixed(), fixed, "{row}: the source route moves nothing in the layer");
        assert_eq!(source, one.output, "{row}");
        let Status::Completed(Completion { result: Some(reference), .. }) = &one.receipt.status else {
            panic!("{row}: {:?}", one.receipt.status)
        };
        let (digest, writes) = written(row, &source, &job.revision);
        assert_eq!(reference.digest, digest, "{row}");
        for write in &writes {
            let held = session.layer.record(&write.name);
            assert_eq!(held, write.value.as_ref(), "{row}: the layer holds what the run stored");
        }
    }
}

/// The layer checks the forms of the rows' arguments before it admits a job, so no malformed or stale argument reaches
/// an entry: a scope other than `body` or `complete`, a pair of one cell, a cell outside 0 to 599, a negative layer, a
/// kind other than `identity` or `position`, a member outside 0 to 177,119 (`CanonicalObjectRefs`, the kernel's
/// `PIECES`), a name that is no text, and a `FilterPreviewRef` without its epoch, with a negative job or with a third
/// field are refused with `KN5:input.argument_form`, and a `revision` that is not the current one with
/// `KN5:stale.revision_changed`; none takes a job or moves anything. Covers no conformance ID.
#[test]
fn the_layer_checks_the_rows_argument_forms_before_any_job() {
    let mut session = session();
    serve(&mut session.layer);
    let mut stale = session.layer.revision().clone();
    stale.state += 1;
    // A well-formed `FilterRef` that names no predicate: the stale revision is refused before it is resolved.
    let unresolved = json::object([("digest", text("00")), ("job", Json::Int(999))]);
    let save = |kind: &str, members: &[i64], name: Json| {
        json::object([("kind", text(kind)), ("members", ints(members)), ("name", name)])
    };
    let refused = [
        ("view.effect.scope", json::object([("scope", text("partial"))]), code::ARGUMENT_FORM),
        ("structure.compare", json::object([("cells", ints(&[1]))]), code::ARGUMENT_FORM),
        ("structure.layer", json::object([("cell", Json::Int(600)), ("layer", Json::Int(2))]), code::ARGUMENT_FORM),
        ("structure.layer", json::object([("cell", Json::Int(7)), ("layer", Json::Int(-1))]), code::ARGUMENT_FORM),
        ("set.save", save("other", &[3], text("pair")), code::ARGUMENT_FORM),
        ("set.save", save("identity", &[3], Json::Int(5)), code::ARGUMENT_FORM),
        ("set.save", save("identity", &[3, -5], text("pair")), code::ARGUMENT_FORM),
        ("filter.apply", json::object([("preview", json::object([("job", Json::Int(1))]))]), code::ARGUMENT_FORM),
        (
            "filter.apply",
            json::object([("preview", json::object([("epoch", Json::Int(0)), ("job", Json::Int(-1))]))]),
            code::ARGUMENT_FORM,
        ),
        (
            "filter.apply",
            json::object([(
                "preview",
                json::object([("epoch", Json::Int(0)), ("job", Json::Int(1)), ("x", Json::Int(1))]),
            )]),
            code::ARGUMENT_FORM,
        ),
        (
            "filter.preview",
            json::object([("predicate", unresolved), ("revision", stale.to_json())]),
            code::REVISION_CHANGED,
        ),
    ];
    for (row, args, expected) in refused {
        let before = session.fixed();
        let receipt = session.shell.invoke(&mut session.layer, row, args).expect("prepared");
        assert_eq!(receipt.status.code(), Some(expected), "{row}: {:?}", receipt.status);
        assert!(session.layer.take_program_job().is_none(), "{row}");
        assert_eq!(session.fixed(), before, "{row}");
    }
    assert!(session.layer.records().is_empty());
}

/// `filter.apply` is served with the other five rows, and its gate `fresh_filter_preview` refuses a stale filter
/// preview; `each_served_row_runs_its_entry_and_completes_as_its_kind_says` runs its completion. The layer keeps a
/// filter preview for a completed `filter.preview` job, and the availability hint for its `FilterPreviewRef` is clear
/// while it is fresh. After a commit moves the state, the hint and the shell's invocation refuse it with
/// `KN5:stale.filter_preview`, as they refuse a reference to a job that made none; a running program may not invoke
/// the workspace row (`LG3:capability.not_granted`). No refusal takes a job or moves anything. Covers no conformance
/// ID: `c600-command`'s `tests/filter_apply.rs` runs the row's gate and completion.
#[test]
fn filter_apply_is_served_and_refuses_a_stale_filter_preview() {
    let host = ToolHost::new();
    let mut session = session();
    session.commit(&[1]);
    serve(&mut session.layer);
    let need = NEEDS.iter().find(|need| need.row == "filter.apply").expect("a listed row");
    assert!(need.served);
    let overlay = Overlay { module: MODULE.to_owned(), entry: need.entry.expect("an entry").to_owned() };
    let again = session.layer.serve_row(need.row, overlay).map_err(|error| error.code);
    assert_eq!(again, Err(code::OVERLAY_ROW_CONFLICT));

    let layer_args = json::object([("cell", Json::Int(7)), ("layer", Json::Int(2))]);
    session.shell.invoke(&mut session.layer, "structure.layer", layer_args).expect("prepared");
    let (prepared, output, _) = host.serve_next(&mut session.layer).expect("the predicate's job");
    let digest = output.expect("the predicate").digest();
    let predicate = json::object([("digest", text(&digest)), ("job", Json::Int(prepared.job as i64))]);
    let preview_args = json::object([("predicate", predicate), ("revision", session.layer.revision().to_json())]);
    session.shell.invoke(&mut session.layer, "filter.preview", preview_args).expect("prepared");
    let (counted, output, _) = host.serve_next(&mut session.layer).expect("the filter preview's job");
    output.expect("the counts");
    let kept = session.layer.filter_preview(counted.job).expect("the layer keeps the filter preview");
    let reference = kept.reference();
    let fresh = json::object([("preview", reference.clone())]);
    assert_eq!(session.layer.availability_for(need.row, &fresh), Ok(()), "a fresh filter preview");

    session.commit(&[2]);
    let before = session.fixed();
    let unknown = c600_command::filter::preview_ref(999, session.layer.revision().epoch);
    for preview in [reference, unknown] {
        let what = format!("{preview:?}");
        let args = json::object([("preview", preview)]);
        let hint = session.layer.availability_for(need.row, &args).map_err(|error| error.code);
        assert_eq!(hint, Err(code::STALE_FILTER_PREVIEW), "{what}");
        let receipt = session.shell.invoke(&mut session.layer, need.row, args).expect("prepared");
        assert_eq!(receipt.status.code(), Some(code::STALE_FILTER_PREVIEW), "{what} from the shell");
    }
    let receipt = session.layer.invoke(&program_channel(), session.runtime_call("rt/apply", need.row));
    assert_eq!(receipt.status.code(), Some(code::NOT_GRANTED), "from a program");
    assert!(session.layer.take_program_job().is_none());
    assert_eq!(session.fixed(), before);
    for need in NEEDS.iter().filter(|need| need.served) {
        assert_eq!(session.layer.availability(need.row), Ok(()), "{}", need.row);
    }
}

/// A running program may not invoke a served workspace row: a run reaches no workspace-kind row (finding B3 of the KN5
/// boundary attack; ONE.52, the owner's reading of 18 November 2026), so the layer refuses `set.save` on the program's
/// channel with `LG3:capability.not_granted`, as it refuses `workspace.set`, admits no job, and nothing is written or
/// moved. The host's own refusal of a running program's job (its arguments carry no blocks, which BND.22 needs) is no
/// longer reached for this row. Covers no conformance ID.
#[test]
fn a_running_program_cannot_invoke_a_served_workspace_row() {
    let mut session = session();
    serve(&mut session.layer);
    let before = session.fixed();
    let invocation = Invocation {
        command: "run-1/1".to_owned(),
        row: "set.save".to_owned(),
        args: json::object([("kind", text("identity")), ("members", ints(&[3, 5])), ("name", text("pair"))]),
        token: None,
        epoch: session.layer.revision().epoch,
        budget: Some(c600_command::Budget::CEILING),
    };
    let refused = session.layer.invoke(&program_channel(), invocation);
    assert_eq!(refused.status.code(), Some(code::NOT_GRANTED), "{:?}", refused.status);
    assert!(session.layer.take_program_job().is_none(), "the refused invocation admitted a job");
    assert_eq!(session.fixed(), before);
    assert!(session.layer.records().is_empty());
}

/// A running program's invocation of a served query or view row carries the provenance blocks of its arguments, which
/// its host builds from the run's context (BND.22; LP2's `invoke_with_inputs`). Here the calling run stands in as the
/// run `run-1` of the tool's `compare_cells` entry, and its one block reads as a program block of the tool, built-in,
/// in the solving profile, that may read the state, with the solver's word as its one part. The layer checks the block
/// with C5's reader and holds it on the job (`ProgramJob::inputs`), and the host runs the entry with it as the run's
/// input: `filter.preview`, `structure.compare` and `view.effect.scope` complete transiently at the job's revision with
/// the output the shell's invocation of the same row gives, and nothing moves. Without blocks the host fails such a job
/// with `LG3:capability.not_granted` and runs nothing; a block the reader refuses refuses the invocation with
/// `PS1:capability.provenance_incompatible` before any job. Covers no conformance ID.
#[test]
fn a_running_programs_query_and_view_jobs_run_on_blocks_built_from_its_context() {
    let host = ToolHost::new();
    let mut session = session();
    session.commit(&[1]);
    serve(&mut session.layer);
    let layer_args = json::object([("cell", Json::Int(7)), ("layer", Json::Int(2))]);
    session.shell.invoke(&mut session.layer, "structure.layer", layer_args).expect("prepared");
    let (prepared, output, _) = host.serve_next(&mut session.layer).expect("the predicate's job");
    let digest = output.expect("the predicate").digest();
    let predicate = json::object([("digest", text(&digest)), ("job", Json::Int(prepared.job as i64))]);

    let (caller, revision) = (program_channel(), session.layer.revision().clone());
    let Caller::Runtime { run } = &caller else { unreachable!("the program's channel") };
    let blocks = host.blocks(&session.layer, "compare_cells", run, &revision);
    let block = provenance::read(&blocks[0]).expect("a canonical block");
    assert_eq!((field::author(&block), field::producer(&block)), (Author::BuiltIn.name(), "program"));
    assert_eq!(field::profile(&block), Profile::Solving.name());
    assert!(field::may_read_state(&block));
    assert_eq!(field::parts(&block), vec![sha256(&named_word_block())]);

    let calls = [
        ("filter.preview", json::object([("predicate", predicate), ("revision", revision.to_json())])),
        ("structure.compare", json::object([("cells", ints(&[1, 2]))])),
        ("view.effect.scope", json::object([("scope", text("complete"))])),
    ];
    for (n, (row, args)) in calls.into_iter().enumerate() {
        let call = |i: usize| Invocation {
            command: format!("{run}/{}", 3 * n + i),
            row: row.to_owned(),
            args: args.clone(),
            token: None,
            epoch: revision.epoch,
            budget: Some(c600_command::Budget::CEILING),
        };
        session.shell.invoke(&mut session.layer, row, args.clone()).expect("prepared");
        let (_, shell, _) = host.serve_next(&mut session.layer).expect("the shell's job");
        let shell = shell.unwrap_or_else(|error| panic!("{row} from the shell: {error:?}"));
        assert_eq!(host.runs.borrow().last(), Some(&vec![named_word_block()]), "{row}: the shell's run's input");
        let (before, runs) = (session.fixed(), host.runs.borrow().len());

        let bare = session.layer.invoke(&caller, call(1));
        assert!(matches!(bare.status, Status::Running(_)), "{row}: {:?}", bare.status);
        let (job, output, receipt) = host.serve_next(&mut session.layer).expect("the job without blocks");
        assert!(job.inputs.is_empty(), "{row}");
        assert_eq!(output.map_err(|error| error.code), Err(code::NOT_GRANTED), "{row}");
        assert_eq!(receipt.status.code(), Some(code::NOT_GRANTED), "{row}");
        assert_eq!(host.runs.borrow().len(), runs, "{row}: no run");

        let refused = session.layer.invoke_with_inputs(&caller, call(2), vec![b"no block".to_vec()]);
        assert_eq!(refused.status.code(), Some(code::PROVENANCE_INCOMPATIBLE), "{row}");
        assert!(session.layer.take_program_job().is_none(), "{row}");

        let started = session.layer.invoke_with_inputs(&caller, call(3), blocks.clone());
        let Status::Running(id) = started.status else { panic!("{row}: {:?}", started.status) };
        let (job, output, receipt) = host.serve_next(&mut session.layer).expect("the job with blocks");
        assert_eq!((job.job, &job.caller, &job.inputs, &job.revision), (id, &caller, &blocks, &revision), "{row}");
        let output = output.unwrap_or_else(|error| panic!("{row}: {error:?}"));
        assert_eq!(&host.runs.borrow()[runs..], std::slice::from_ref(&blocks), "{row}: one run, on the job's blocks");
        assert_eq!(output, shell, "{row}: the shell's output");
        let need = NEEDS.iter().find(|need| need.row == row).expect("a listed row");
        let result = Some(ResultRef { job: Some(id), digest: output.digest() });
        let completion = Completion { kind: need.completion, revision: revision.clone(), result };
        assert_eq!(receipt.status, Status::Completed(completion), "{row}");
        assert_eq!(session.fixed(), before, "{row}: nothing moves");
    }
}

/// One shell invocation of `row` with `args`, its job served by `host`: the job and the output it completed with.
fn shell_job(host: &ToolHost, session: &mut Session, row: &str, args: Json) -> (ProgramJob, JobOutput) {
    let started = session.shell.invoke(&mut session.layer, row, args).expect("prepared");
    assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
    let (job, output, _) = host.serve_next(&mut session.layer).expect("the row's job");
    (job, output.unwrap_or_else(|error| panic!("{row}: {error:?}")))
}

/// Prepares the layer predicate of `cell` and `layer` from the shell and makes its filter preview, as `command_route`
/// does: the job of that filter preview and the `FilterPreviewRef` the layer gives for it.
fn previewed(host: &ToolHost, session: &mut Session, cell: i64, layer: i64) -> (u64, Json) {
    let args = json::object([("cell", Json::Int(cell)), ("layer", Json::Int(layer))]);
    let (prepared, output) = shell_job(host, session, "structure.layer", args);
    let predicate = json::object([("digest", text(&output.digest())), ("job", Json::Int(prepared.job as i64))]);
    let args = json::object([("predicate", predicate), ("revision", session.layer.revision().to_json())]);
    let (counted, _) = shell_job(host, session, "filter.preview", args);
    let kept = session.layer.filter_preview(counted.job).expect("the layer keeps the filter preview");
    (counted.job, kept.reference())
}

/// The members of a layer predicate as LP2's kernel row gives them.
fn members_of(cell: i64, layer: i64) -> Members {
    let listed = kernel().layer_members(cell, layer).expect("a layer");
    let narrow = |items: &[usize]| items.iter().map(|&n| n as u32).collect::<std::collections::BTreeSet<u32>>();
    let pieces = narrow(&listed.pieces);
    let slots = narrow(&listed.slots);
    Members {
        cell: Some(listed.cell as u32),
        layer: Some(listed.layer as u32),
        work_pieces: pieces.clone(),
        work_slots: slots.clone(),
        pieces,
        slots,
    }
}

/// A sheet with one occurrence each of a member and a non-member slot, sticker, piece and certificate point, and of a
/// cell, a grip, a cap and an orbit, analysed for the two non-members: the objects in sheet order, the ones an applied
/// filter of `members` keeps, and the sheet.
fn sheet_of(members: &Members) -> (Vec<ObjectId>, Vec<ObjectId>, Representation) {
    let slot_in = *members.slots.first().expect("a member slot");
    let slot_out = (0..).find(|slot| !members.slots.contains(slot)).expect("a slot outside");
    let piece_in = *members.pieces.first().expect("a member position");
    let piece_out = (0..).find(|piece| !members.pieces.contains(piece)).expect("a position outside");
    let point = |witness: u32| ObjectId::Point { witness, grip: 0, role: "witness".to_owned() };
    let objects = vec![
        ObjectId::Slot(slot_in),
        ObjectId::Slot(slot_out),
        ObjectId::Sticker(slot_in),
        ObjectId::Sticker(slot_out),
        ObjectId::Piece(piece_in),
        ObjectId::Piece(piece_out),
        point(piece_in),
        point(piece_out),
        ObjectId::Cell(members.cell.unwrap_or(0)),
        ObjectId::Grip(0),
        ObjectId::Cap(0),
        ObjectId::Orbit(0),
    ];
    let kept = vec![ObjectId::Slot(slot_in), ObjectId::Sticker(slot_in), ObjectId::Piece(piece_in), point(piece_in)];
    let occurrences: Vec<_> =
        objects.iter().enumerate().map(|(i, object)| occurrence(i as u64 + 1, object.clone(), None)).collect();
    let analysed = [ObjectId::Slot(slot_out), ObjectId::Piece(piece_out)];
    let sheet = Representation::layout(&header(1, &revision(1)), &analysed, Vec::new(), &occurrences).expect("a sheet");
    (objects, kept, sheet)
}

/// The objects a representation shows, in order.
fn shown(representation: &Representation) -> Vec<ObjectId> {
    representation.occurrences().expect("a sheet").into_iter().map(|occurrence| occurrence.object).collect()
}

/// The applied filter's display (`c600_repr::applied`) on the durable `filter-1` definition published by `filter.apply`:
/// survives commits, predicate overwrites, newer previews, reopen, and workspace undo/redo without mutating state.
#[test]
fn the_display_applies_the_applied_filter_while_the_layer_keeps_its_preview() {
    let host = ToolHost::new();
    let mut session = session();
    serve(&mut session.layer);
    assert_eq!(Applied::read(&session.layer), Applied::None, "nothing applied");

    let (first, reference) = previewed(&host, &mut session, 7, 2);
    shell_job(&host, &mut session, "filter.apply", json::object([("preview", reference)]));
    let members = members_of(7, 2);
    let before = session.fixed();
    let applied = Applied::read(&session.layer);
    assert_eq!(applied, Applied::Members(members.clone()));
    assert_eq!(session.fixed(), before, "a read changes nothing");
    let (objects, kept, sheet) = sheet_of(&members);
    let filtered = applied.show(&sheet).expect("a sheet filters");
    assert_eq!(filtered.unavailable, None);
    assert_eq!(shown(&filtered.representation), kept);
    assert_eq!(filtered.representation.analysed(), sheet.analysed(), "the analysed set stays");
    assert!(objects.iter().all(|object| applied.keeps(object) == kept.contains(object)));

    session.commit(&[1]);
    let stale = session.layer.filter_preview(first).expect("kept while stale");
    assert!(!session.layer.filter_fresh(stale), "the commit made it stale");
    assert_eq!(Applied::read(&session.layer), applied, "the members read no state");

    // Overwriting `structure.layer` no longer breaks or retargets the applied durable definition.
    let args = json::object([("cell", Json::Int(7)), ("layer", Json::Int(3))]);
    shell_job(&host, &mut session, "structure.layer", args);
    assert_eq!(Applied::read(&session.layer), applied);

    // Computing a newer preview drops the stale one, yet the durable applied filter stays valid.
    let (_, reference) = previewed(&host, &mut session, 7, 3);
    assert!(session.layer.filter_preview(first).is_none(), "the stale preview is dropped");
    assert_eq!(Applied::read(&session.layer), applied);
    shell_job(&host, &mut session, "filter.apply", json::object([("preview", reference)]));
    assert_eq!(Applied::read(&session.layer), Applied::Members(members_of(7, 3)));

    // Reopening the session preserves the durable `filter-1` definition intact.
    let store = session.layer.store().clone();
    let mut reopened = CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), store).expect("reopens");
    serve(&mut reopened);
    assert_eq!(reopened.record("filter.apply"), session.layer.record("filter.apply"), "the record is durable");
    assert_eq!(Applied::read(&reopened), Applied::Members(members_of(7, 3)));

    // Undoing the second apply restores the first durable definition `(7, 2)`.
    let hint = session.layer.undo_hint(Direction::Undo).expect("the second apply");
    let undo = session.shell.invoke(&mut session.layer, "session.undo", json::object([("hint", hint.to_json())]));
    assert!(matches!(undo.expect("prepared").status, Status::Committed(_)));
    assert_eq!(Applied::read(&session.layer), Applied::Members(members_of(7, 2)));
}

#[test]
fn durable_filter_survives_predicate_overwrite_and_reopen() {
    let host = ToolHost::new();
    let mut session = session();
    serve(&mut session.layer);
    let initial_digest = session.layer.snapshot().digest().to_owned();
    let initial_protected = session.layer.protected().orbits().to_vec();

    let (_, reference) = previewed(&host, &mut session, 7, 2);
    shell_job(&host, &mut session, "filter.apply", json::object([("preview", reference)]));
    let expected = Applied::Members(members_of(7, 2));
    assert_eq!(Applied::read(&session.layer), expected);

    // Computing another predicate must not invalidate or retarget the applied filter.
    let args = json::object([("cell", Json::Int(7)), ("layer", Json::Int(3))]);
    shell_job(&host, &mut session, "structure.layer", args);
    assert_eq!(Applied::read(&session.layer), expected);

    // Reopening the session must still restore the applied filter.
    let store = session.layer.store().clone();
    let mut reopened = CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), store).expect("reopens");
    serve(&mut reopened);
    assert_eq!(Applied::read(&reopened), expected);
    assert_eq!(reopened.snapshot().digest(), initial_digest);
    assert_eq!(reopened.protected().orbits(), initial_protected.as_slice());
}

/// A1 rule 3: an exact legacy `{"epoch":{"int":"..."},"job":{"int":"..."}}` record in `filter.apply` is preserved,
/// reports its specific unavailable reason after reopen (`OtherEpoch`), never reconstructs from the latest
/// `structure.layer`, and unknown-version / wrong-model / malformed records are always `Unavailable` (never `None` or
/// show-everything).
#[test]
fn legacy_apply_never_retargets() {
    let host = ToolHost::new();
    let mut session = session();
    serve(&mut session.layer);
    let (preview_job, reference) = previewed(&host, &mut session, 7, 2);
    let applied_epoch = session.layer.revision().epoch;
    shell_job(&host, &mut session, "filter.apply", json::object([("preview", reference)]));

    // Rewrite the stored journal's `filter.apply` payload to the exact legacy two-field form as older sessions wrote it.
    let mut legacy_store = session.layer.store().clone();
    let legacy_payload = json::object([("epoch", int(applied_epoch)), ("job", int(preview_job))]);
    let last = legacy_store.log.last_mut().expect("apply transaction");
    assert_eq!(last.row, "filter.apply");
    last.records[0].value.as_mut().expect("value").payload = legacy_payload.clone();

    let mut reopened =
        CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), legacy_store).expect("reopens");
    serve(&mut reopened);
    // Record is preserved, and display reports OtherEpoch — never reconstructing from `structure.layer` `(7, 2)`.
    assert_eq!(reopened.record("filter.apply").map(|r| &r.payload), Some(&legacy_payload));
    assert_eq!(Applied::read(&reopened), Applied::Unavailable(Unavailable::OtherEpoch));

    // Computing a newer `structure.layer` `(7, 3)` and a new preview must never retarget the legacy apply.
    let mut reopened_session = Session {
        layer: reopened,
        shell: c600_command::Shell::new(Secret::fixed(SECRET), "shell"),
        frames: c600_command::HeadlessFrames::new(),
    };
    let (_, _) = previewed(&host, &mut reopened_session, 7, 3);
    assert_eq!(reopened_session.layer.record("filter.apply").map(|r| &r.payload), Some(&legacy_payload));
    assert_eq!(Applied::read(&reopened_session.layer), Applied::Unavailable(Unavailable::OtherEpoch));

    // Also verify unknown version, wrong model, and malformed payloads are always `Unavailable` (never `None` or all).
    let bad_cases: Vec<(Json, Unavailable)> = vec![
        (
            json::object([
                ("bindings", Json::Array(Vec::new())),
                ("format", text("filter-99")),
                ("kind", text("query")),
                ("model", text(&session.layer.revision().identity)),
                ("rules", Json::Array(vec![json::object([("scope", text("work")), ("text", text("O30"))])])),
            ]),
            Unavailable::UnknownVersion("filter-99".to_owned()),
        ),
        (StoredFilter::from_legacy_layer(&"0".repeat(64), 7, 2).to_payload(), Unavailable::OtherModel),
        (json::object([("broken", Json::Bool(true))]), Unavailable::Form),
    ];
    for (bad_payload, expected_reason) in bad_cases {
        let mut store = session.layer.store().clone();
        store.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad_payload.clone();
        let reopened = CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), store).expect("reopens");
        assert_eq!(reopened.record("filter.apply").map(|r| &r.payload), Some(&bad_payload));
        assert_eq!(Applied::read(&reopened), Applied::Unavailable(expected_reason));
    }
}

/// P5-09: check actual kept and work-eligible occurrences for `none`, a parenthesized layer, frozen identity and
/// position singletons, and a live query after a move and reopen; for malformed, newer-version and wrong-model
/// records, verify distinct `Unavailable`, `keeps == false`, `eligible_work == false`, and `show` returning the
/// unfiltered view with `unavailable: Some(reason)` and unrestricted mechanical analysis.
#[test]
fn p5_09_unavailable_keeps_no_work_and_general_definitions_resolve() {
    use c600_command::{
        FilterComposition, FilterKind, FilterRule, SyncFilterEvaluator, FILTER_APPLY_RECORD, FILTER_APPLY_ROW,
        FILTER_PREVIEW_ROW,
    };
    use c600_jumble::Context;
    use c600_tools::tool::named_word_block;

    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
    let exact = std::sync::Arc::new(Context::load(&assets).expect("exact context"));
    let block = String::from_utf8(named_word_block()).expect("utf8");
    let setup = |layer: &mut CommandLayer| {
        serve(layer);
        layer.set_filter_context(exact.clone()).unwrap();
        layer.set_filter_evaluator(Box::new(SyncFilterEvaluator::new(kernel_arc(), exact.clone()).unwrap()));
    };
    let apply_rules = |session: &mut Session, rules: &[FilterRule], kind: FilterKind, gen: u64| {
        let cand = session.layer.prepare_filter_rules(rules, None, kind, FilterComposition::Replace, gen).unwrap();
        let rev = session.layer.revision().to_json();
        let r = session
            .shell
            .invoke(
                &mut session.layer,
                FILTER_PREVIEW_ROW,
                json::object([("predicate", cand.to_json()), ("revision", rev)]),
            )
            .unwrap();
        let Status::Running(pjob) = r.status else { panic!("{r:?}") };
        session.layer.take_program_job().unwrap();
        let pdone = session.layer.run_filter_preview(pjob).unwrap();
        assert!(matches!(pdone.status, Status::Completed(_)), "{pdone:?}");
        let pref = session.layer.filter_preview(pjob).unwrap().reference();
        let r = session
            .shell
            .invoke(&mut session.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())]))
            .unwrap();
        let Status::Running(ajob) = r.status else { panic!("{r:?}") };
        session.layer.take_program_job().unwrap();
        let mut records = BTreeMap::new();
        records.insert(
            FILTER_APPLY_RECORD.to_owned(),
            c600_command::RecordValue { payload: pref, provenance: block.clone() },
        );
        let done = session
            .layer
            .finish_program_job_with(ajob, Ok(JobOutput { value: Json::Null, views: Vec::new(), records }))
            .unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{done:?}");
    };
    let reopen_with_ctx = |layer: &CommandLayer| -> CommandLayer {
        let mut r =
            CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), layer.store().clone()).unwrap();
        setup(&mut r);
        r
    };

    // Find a generator that moves piece 1000 away from position 1000.
    let moving_gen = (1i64..=1200)
        .find(|&g| {
            let rec = kernel().word(&[g]).unwrap();
            match kernel().derive(&kernel().solved(), &rec, &kernel().protected_set(&[]).unwrap()).unwrap() {
                c600_kernel::Derivation::Derived(d) => {
                    kernel().positions(&d.state, &[1000]).unwrap()[0].position != Some(1000)
                }
                _ => false,
            }
        })
        .expect("moving gen");

    // 1. `none` filter: keeps 0 occurrences, analysed set stays unrestricted.
    let mut s = session();
    setup(&mut s.layer);
    apply_rules(&mut s, &[FilterRule::work("none")], FilterKind::Query, 1);
    let applied_none = Applied::read(&s.layer);
    let (_, _, sheet_sample) = sheet_of(&members_of(2, 1));
    let view_none = applied_none.show(&sheet_sample).unwrap();
    assert_eq!(view_none.unavailable, None);
    assert!(shown(&view_none.representation).is_empty(), "`none` must keep zero occurrences");
    assert_eq!(view_none.representation.analysed(), sheet_sample.analysed());
    assert!(!applied_none.keeps(&ObjectId::Piece(1000)));
    assert!(!applied_none.eligible_work(&ObjectId::Piece(1000)));

    // 2. Parenthesized layer `(layer(C3, L1))`: resolves to exact layer (2, 1) members even without exact context!
    apply_rules(&mut s, &[FilterRule::work("(layer(C3, L1))")], FilterKind::Query, 2);
    let expected_layer = members_of(2, 1);
    assert_eq!(Applied::read(&s.layer), Applied::Members(expected_layer.clone()));
    let reopened_no_ctx =
        CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), s.layer.store().clone()).unwrap();
    assert_eq!(Applied::read(&reopened_no_ctx), Applied::Members(expected_layer));

    // 3. Frozen Identity singleton (`O30.C3.bad` = piece 1000): after a move and reopen, follows piece 1000 to its NEW position!
    apply_rules(&mut s, &[FilterRule::work("O30.C3.bad")], FilterKind::Identity, 3);
    s.commit(&[moving_gen]);
    let new_pos = kernel().positions(s.layer.snapshot(), &[1000]).unwrap()[0].position.unwrap() as u32;
    assert_ne!(new_pos, 1000);
    let reopened_id = reopen_with_ctx(&s.layer);
    let app_id = Applied::read(&reopened_id);
    assert!(app_id.keeps(&ObjectId::Piece(new_pos)) && app_id.eligible_work(&ObjectId::Piece(new_pos)));
    assert!(!app_id.keeps(&ObjectId::Piece(1000)) && !app_id.eligible_work(&ObjectId::Piece(1000)));

    // 4. Live query (`O30.C3.bad` as Reference + `O30 & unsolved` as Work): survives reopen and distinguishes keeps vs eligible_work!
    apply_rules(
        &mut s,
        &[FilterRule::reference("O30.C3.bad"), FilterRule::work("O30 & unsolved")],
        FilterKind::Query,
        4,
    );
    let reopened_live = reopen_with_ctx(&s.layer);
    let app_live = Applied::read(&reopened_live);
    // `new_pos` matched the Reference rule first -> visible (`keeps == true`), NOT eligible work (`eligible_work == false`).
    assert!(app_live.keeps(&ObjectId::Piece(new_pos)));
    assert!(!app_live.eligible_work(&ObjectId::Piece(new_pos)));
    let Applied::Members(live) = &app_live else { panic!("{app_live:?}") };
    assert!(!live.work_pieces.is_empty() && live.work_pieces.is_subset(&live.pieces));
    // On a sheet the reference-only piece and its stickers are shown beside a piece of the work, neither of them is
    // eligible, and what is analysed is as it was.
    let worked = *live.work_pieces.first().expect("a work position");
    let stickers = live.slots.difference(&live.work_slots).map(|&slot| ObjectId::Sticker(slot));
    let objects: Vec<ObjectId> =
        [ObjectId::Piece(new_pos), ObjectId::Piece(worked)].into_iter().chain(stickers).collect();
    assert!(objects.len() > 2, "the piece has stickers");
    let hidden = ObjectId::Piece((0..).find(|piece| !live.pieces.contains(piece)).expect("a hidden position"));
    let listed: Vec<_> = objects.iter().chain([&hidden]).enumerate().collect();
    let occurrences: Vec<_> =
        listed.iter().map(|(i, object)| occurrence(*i as u64 + 1, (*object).clone(), None)).collect();
    let analysed = [ObjectId::Piece(new_pos), hidden.clone()];
    let sheet = Representation::layout(&header(1, &revision(1)), &analysed, Vec::new(), &occurrences).expect("a sheet");
    let view = app_live.show(&sheet).expect("the sheet filters");
    assert_eq!((view.unavailable, shown(&view.representation)), (None, objects.clone()));
    assert_eq!(view.representation.analysed(), sheet.analysed());
    let eligible: Vec<ObjectId> = objects.into_iter().filter(|object| app_live.eligible_work(object)).collect();
    assert_eq!(eligible, [ObjectId::Piece(worked)]);

    // Before the exact model is there, nothing has read the query: it is unavailable, and nothing is eligible.
    let store = s.layer.store().clone();
    let bare = CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), store).unwrap();
    let waiting = Applied::read(&bare);
    assert_eq!(waiting, Applied::Unavailable(Unavailable::AwaitingNames));
    assert!(!waiting.keeps(&ObjectId::Piece(new_pos)) && !waiting.eligible_work(&ObjectId::Piece(worked)));
    let view = waiting.show(&sheet).expect("shown as without a filter");
    assert_eq!((view.unavailable, view.representation), (Some(Unavailable::AwaitingNames), sheet));

    // 5. Malformed, unknown-version, wrong-model: distinct Unavailable, keeps == false, eligible_work == false,
    //    show returns unfiltered layout + unavailable reason + intact analysed set.
    for (bad_payload, expected_reason) in [
        (json::object([("broken", Json::Bool(true))]), Unavailable::Form),
        (
            json::object([
                ("bindings", Json::Array(Vec::new())),
                ("format", text("filter-99")),
                ("kind", text("query")),
                ("model", text(&s.layer.revision().identity)),
                ("rules", Json::Array(vec![json::object([("scope", text("work")), ("text", text("O30"))])])),
            ]),
            Unavailable::UnknownVersion("filter-99".to_owned()),
        ),
        (StoredFilter::from_legacy_layer(&"0".repeat(64), 2, 1).to_payload(), Unavailable::OtherModel),
    ] {
        let mut store = s.layer.store().clone();
        // Find last `filter.apply` transaction and replace its payload.
        let tx = store.log.iter_mut().rev().find(|t| t.row == FILTER_APPLY_ROW).unwrap();
        tx.records[0].value.as_mut().unwrap().payload = bad_payload;
        let reopened = CommandLayer::open(kernel_arc(), Table::h08(), Secret::fixed(SECRET), store).unwrap();
        let app = Applied::read(&reopened);
        assert_eq!(app, Applied::Unavailable(expected_reason.clone()));
        assert!(!app.keeps(&ObjectId::Piece(0)), "Unavailable must not treat pieces as kept");
        assert!(!app.eligible_work(&ObjectId::Piece(0)), "Unavailable must not count pieces as eligible work");
        let view = app.show(&sheet_sample).unwrap();
        assert_eq!(view.unavailable, Some(expected_reason));
        assert_eq!(shown(&view.representation), shown(&sheet_sample), "shows pieces as without a filter");
        assert_eq!(view.representation.analysed(), sheet_sample.analysed(), "mechanical analysis stays unrestricted");
    }
}
