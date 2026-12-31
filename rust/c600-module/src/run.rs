//! Loading an approved closure and running its entry through the boundary (LG5.1, LG5.6, LG3.13, BND.39, BND.42).
//!
//! [`load`] refuses a closure whose digests differ from the approval's: different bytes never run under an approval
//! (LG5.1, LG5.6, CT-RTE-08). [`Ready::run`] builds the run's [`Context`] from the approval and puts two thin hosts
//! around `c600-run`'s [`Boundary`]: the outer one notes, at each proposal, whether the block the boundary will record
//! may read state; the inner one, between the boundary and the engine, refuses that proposal with
//! `LG3:capability.not_granted`. The approval's policy table may let one program of that class on that puzzle do both
//! (version 3: the solver's own tool on 600-cell-Full); then the proposal passes unless the run took in what another
//! tool or an import may have read ([`Boundary::took_in_own_reads_alone`]). The boundary's preview admission runs first
//! and keeps its own codes (BND.84, BND.85), and the program gets the boundary's fixed acknowledgement `{base, id}`
//! either way (BND.42, BND.43). A proposal is a literal word's or a menu word's ([`Request::is_proposal`]; LB1.8, LP2
//! draft): both pass the same gate. An entry that uses a function of a module which is neither its own nor shipped never
//! has the exception ([`crate::approval::Admitted::foreign`]), and under a table without reads in portions such a read is
//! refused as it was before there were any.
//! [`Ready::run_with`] puts the same two hosts around another executor of the closure (LP4-2), such as the runtime's
//! child, which forwards each host call to them.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use c600_ir::Ty;
use c600_run::boundary::{Answer, Boundary, Capture, Context, Pins, Shown, Store};
use c600_run::interp::{self, Host, Limit, Loaded, Options, Request, RowTariff, Run, Sink};
use c600_run::menu::{MenuAlphabet, MenuIdentity};
use c600_run::provenance::{self, field, hex, Json, Producer, Profile};
use c600_run::value::{MenuWord, Value};

use crate::code::{DIGEST_MISMATCH, IDENTITY_MISMATCH, MODEL_NOT_SUPPORTED, NOT_GRANTED};
use crate::{refuse, Approval, Closure, Identity, Refusal};

/// A loaded closure and the approval it runs under.
pub struct Ready {
    loaded: Loaded,
    approval: Approval,
}

/// Loads a verified closure under an approval. A different closure or manifest digest is refused. The lock's bytes
/// may differ by their locations only, since a location never decides identity (LG5.1; Drafts: locations in the lock
/// only).
pub fn load(closure: &Closure, approval: &Approval) -> Result<Ready, Refusal> {
    if (closure.digest, closure.manifest_digest) != (approval.closure, approval.manifest) {
        let detail = format!(
            "the approval covers the closure {}; these bytes form the closure {} (LG5.1, LG5.6, RTE.45)",
            hex(&approval.closure),
            hex(&closure.digest)
        );
        return Err(refuse(DIGEST_MISMATCH, detail));
    }
    if closure.identity != approval.identity {
        return Err(refuse(MODEL_NOT_SUPPORTED, "the approval names another model identity (LG5.5)"));
    }
    let loaded = interp::load(&closure.program)?;
    Ok(Ready { loaded, approval: approval.clone() })
}

/// One run's inputs: the session's identity the run reads, the run's name and base revision, the entry's arguments and
/// their stored blocks, and the pins the policy in force can read.
pub struct RunRequest<'a> {
    /// The identity of the session the run reads (KN0.1). The run is refused before any operation when the approval's
    /// identity, or the pinned menu's, differs from it in any field (LG5.5, KN1.4, CT-LG5-04; LP2 draft).
    pub session: &'a Identity,
    pub run: &'a str,
    pub base: &'a str,
    pub args: Vec<Value>,
    pub inputs: Vec<Vec<u8>>,
    pub pins: Pins,
    pub options: Options<'a>,
}

/// The session identity, pinned alphabet, run name and base revision, the entry arguments' blocks and the policy's
/// pins (CT-LG5-04, IR-12 draft). [`Ready::run_with`] checks the same alphabet the executor uses.
pub struct RunContext<'a> {
    pub session: &'a Identity,
    pub menu: Option<&'a MenuAlphabet>,
    pub run: &'a str,
    pub base: &'a str,
    pub inputs: Vec<Vec<u8>>,
    pub pins: Pins,
}

/// The end of one run: the interpreter's result, what the shell shows for each proposal, the captures, and the
/// proposals that capability separation refused.
#[derive(Debug)]
pub struct Outcome {
    pub run: Run,
    pub shell: Vec<Shown>,
    pub captures: Vec<Capture>,
    /// The IDs of the proposals refused at the preview point because their block may read state (LG3.13, BND.39).
    pub separated: Vec<String>,
    /// The block of what the run gives at its end, its output included (BND.22, BND.24), as FP.17's canonical bytes: every
    /// state that it read and every part that it took in count, where a proposal's block is of its own moment. The
    /// canonical result bytes do not have it.
    pub block: Vec<u8>,
}

/// Why [`Ready::run_with`] gave no outcome: the run was refused before any operation because its session or menu
/// identity differs from the approval's (LG5.5, KN1.4; LP2 draft), or the executor left no interpreter run.
#[derive(Debug)]
pub enum Halt<E> {
    Refused(Refusal),
    Executor(Halted<E>),
}

/// A run whose executor left no interpreter run, with what the boundary recorded before it stopped: what the shell
/// shows for each proposal that reached it, the captures and the separated proposals ([`Ready::run_with`]).
#[derive(Debug)]
pub struct Halted<E> {
    pub cause: E,
    pub shell: Vec<Shown>,
    pub captures: Vec<Capture>,
    pub separated: Vec<String>,
}

impl Ready {
    pub fn approval(&self) -> &Approval {
        &self.approval
    }

    /// Refuses with `KN1:input.identity_mismatch` when the approval's identity differs from the session's, or from the
    /// pinned menu's, in any field; the detail names the first differing field in KN1.4's order. The module's words
    /// are never read in another order, and a refused module is not kept as a recorded state: LG5.5 offers "refused
    /// or recorded" and this draft refuses (LG5.5, KN1.4, CT-LG5-04; LP2 draft).
    pub fn admit_identity(&self, session: &Identity, menu: Option<&MenuIdentity>) -> Result<(), Refusal> {
        let approved = &self.approval.identity;
        if let Some(field) = approved.differing(session) {
            let detail =
                format!("the approval names another session identity: the field `{field}` differs (LG5.5, KN1.4)");
            return Err(refuse(IDENTITY_MISMATCH, detail));
        }
        if let Some(field) = menu.and_then(|m| approved.differing_menu(m)) {
            let detail =
                format!("the run pins a menu alphabet the approval does not name: `{field}` differs (LG5.5, KN1.4)");
            return Err(refuse(IDENTITY_MISMATCH, detail));
        }
        Ok(())
    }

    /// Runs the approved entry with an engine and a store, in this process.
    pub fn run(&self, request: RunRequest, engine: &mut dyn Host, store: &mut Store) -> Result<Outcome, Refusal> {
        let RunRequest { session, run, base, args, inputs, pins, options } = request;
        let (module, function) = (&self.approval.entry.module, &self.approval.entry.function);
        let menu = options.menu;
        let context = RunContext { session, menu, run, base, inputs, pins };
        let execute = |host: &mut dyn Host| self.loaded.run(module, function, args, host, &options);
        self.run_with(context, engine, store, execute).map_err(|halt| match halt {
            Halt::Refused(refusal) => refusal,
            Halt::Executor(halted) => halted.cause,
        })
    }

    /// Runs the approved entry through `execute`, an executor of the same closure: in this process
    /// ([`Ready::run`]), or in the runtime's own process, whose child runs the closure's bytes and forwards each host
    /// call to the host `execute` is given. That host is the one [`Ready::run`] uses: the boundary with this approval's
    /// context and the separation gate around the engine, in the caller's process. `execute` runs the approved entry
    /// on that host and gives its run, or why it left none.
    pub fn run_with<E>(
        &self,
        context: RunContext,
        engine: &mut dyn Host,
        store: &mut Store,
        execute: impl FnOnce(&mut dyn Host) -> Result<Run, E>,
    ) -> Result<Outcome, Halt<E>> {
        self.admit_identity(context.session, context.menu.map(MenuAlphabet::identity)).map_err(Halt::Refused)?;
        let a = &self.approval;
        let producer = Producer {
            contract: a.contract.clone(),
            checker: Some(a.checker.clone()),
            author: a.entry.author,
            module: a.module,
            entry: a.entry.function.clone(),
            profile: a.entry.profile,
        };
        let context = Context {
            run: context.run.to_string(),
            base: context.base.to_string(),
            producer,
            reads_state: a.admitted.separation.reads_state,
            inputs: context.inputs,
            pins: context.pins,
        };
        // The approval's policy is the run's: preview admission, the boundary's admitted rows and the separation gate read
        // the same table, author class and puzzle that admitted the entry (OV-5).
        let class = c600_check::AuthorClass::from_name(a.entry.author.name()).unwrap_or(c600_check::AuthorClass::Unknown);
        let open = a.entry.profile == Profile::Solving
            && a.admitted.foreign.is_none()
            && a.policy.as_ref().is_some_and(|p| p.table().reads_and_prepares(class, a.identity.puzzle()));
        let portions = a.policy.as_ref().is_some_and(|p| !p.table().in_portions().is_empty());
        let gate = Gate { open, portions, ..Gate::default() };
        let mut split = Split { engine, gate: &gate };
        let boundary = Boundary::new(&mut split, store, context);
        let boundary = match &a.policy {
            Some(policy) => boundary.under(policy.boundary_for(class)),
            None => boundary,
        };
        let mut outer = Outer { boundary, gate: &gate };
        let ran = execute(&mut outer);
        let block = outer.boundary.block();
        let shell = std::mem::take(&mut outer.boundary.shell);
        let captures = std::mem::take(&mut outer.boundary.captures);
        let separated = gate.separated.take();
        match ran {
            Ok(run) => Ok(Outcome { run, shell, captures, separated, block }),
            Err(cause) => Err(Halt::Executor(Halted { cause, shell, captures, separated })),
        }
    }
}

/// The code of the row bridges for an argument that is not of the row's form.
const ARGUMENT_FORM: &str = "KN5:input.argument_form";

/// The refusal that a read of a portion always got before a table knew portions: of the type that it declares, or of its
/// argument. None for a read of a whole row.
fn portion(request: &Request) -> Option<&'static str> {
    let Request::SnapshotWith { query, arg, ty } = request else { return None };
    let limited = || matches!(provenance::parse(arg), Some(Json::Object(fields)) if fields.contains_key("limit"));
    match *query {
        "labels" | "positions" if matches!(ty.ty, Ty::Record(_)) => Some(c600_check::TYPE_MISMATCH),
        "covers" | "heights" | "rim_summary" | "straddlers" | "units" if limited() => Some(ARGUMENT_FORM),
        _ => None,
    }
}

/// What the two hosts share: whether the approval lets one run both read the state and prepare a preview, whether its table
/// knows reads in portions (OV-10), whether the current proposal must stay apart from a read, and the refused proposal IDs.
#[derive(Default)]
struct Gate {
    open: bool,
    portions: bool,
    apart: Cell<bool>,
    refused: Cell<bool>,
    separated: RefCell<Vec<String>>,
}

/// Between the program and the boundary.
struct Outer<'a> {
    boundary: Boundary<'a>,
    gate: &'a Gate,
}

impl Host for Outer<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        self.boundary.tariff(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.boundary.more(limit, given)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        if !request.is_proposal() {
            return self.boundary.perform(request);
        }
        let block = self.boundary.block();
        let read = provenance::read(&block).map_or(true, |b| field::may_read_state(&b));
        self.gate.apart.set(read && !(self.gate.open && self.boundary.took_in_own_reads_alone()));
        self.gate.refused.set(false);
        let answer = self.boundary.perform(request);
        if self.gate.refused.get() {
            if let Some(shown) = self.boundary.shell.last() {
                self.gate.separated.borrow_mut().push(shown.id.clone());
            }
        }
        answer
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], site: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        self.boundary.sink(sink, value, bytes, site)
    }
}

/// Between the boundary and the engine. The boundary asks the engine for a preview only in the solving profile and
/// only after its own admission (BND.60, BND.84), and for a read that the approval's table knows.
struct Split<'a> {
    engine: &'a mut dyn Host,
    gate: &'a Gate,
}

impl Host for Split<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        if let Some(refusal) = portion(request).filter(|_| !self.gate.portions) {
            return Err(refusal);
        }
        self.engine.tariff(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.engine.more(limit, given)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        if request.is_proposal() && self.gate.apart.get() {
            self.gate.refused.set(true);
            return Err(NOT_GRANTED);
        }
        self.engine.perform(request)
    }

    fn declared(&mut self, request: &Request) -> Option<c600_ir::QTy> {
        self.engine.declared(request)
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], site: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        self.engine.sink(sink, value, bytes, site)
    }
}

impl Outcome {
    /// The canonical result bytes CT-RTE-07 hashes (RTE.46; draft): the outcome, code, stop position, used amounts,
    /// output bytes, shell answers and captures, in FP.5's canonical JSON. A menu-word proposal's word is the value's
    /// canonical encoding under `menu`, letters and identity block, and `null` for a literal word.
    pub fn canonical(&self) -> Vec<u8> {
        let s = &self.run.summary;
        let word = |w: &[i32]| Json::List(w.iter().map(|l| Json::Int(i64::from(*l))).collect());
        let menu = |m: &Option<MenuWord>| {
            m.as_ref().map_or(Json::Null, |w| {
                let mut bytes = Vec::new();
                let encoded = c600_run::encode::encode(&Value::MenuWord(Arc::new(w.clone())), &mut bytes);
                match encoded.ok().and_then(|()| String::from_utf8(bytes).ok()) {
                    Some(text) => Json::Text(text),
                    // The encoder refuses a word whose identity block names no alphabet. Its fields and letters stay,
                    // so two such words never share canonical bytes.
                    None => {
                        let letter = |&[cap, item]: &[u32; 2]| {
                            Json::List(vec![Json::Int(i64::from(cap)), Json::Int(i64::from(item))])
                        };
                        Json::object([
                            ("identity", Json::object(w.identity().fields().map(|(k, v)| (k, Json::text(v))))),
                            ("letters", Json::List(w.letters().iter().map(letter).collect())),
                            ("noncanonical", Json::Bool(true)),
                        ])
                    }
                }
            })
        };
        let nat = |n: u128| Json::Text(n.to_string());
        let shell = self.shell.iter().map(|row| {
            let answer = match &row.answer {
                Answer::Previewed(receipt) => {
                    // A receipt has no canonical form of its own; its fields encode as a record.
                    let fields = match receipt {
                        Value::Receipt(r) => Value::Record(r.clone()),
                        other => other.clone(),
                    };
                    let mut bytes = Vec::new();
                    let text = match c600_run::encode::encode(&fields, &mut bytes) {
                        Ok(()) => String::from_utf8_lossy(&bytes).into_owned(),
                        Err(_) => "noncanonical".to_string(),
                    };
                    Json::object([("kind", Json::text("previewed")), ("receipt", Json::Text(text))])
                }
                Answer::Refused(r) => Json::object([("code", Json::text(r.code)), ("kind", Json::text("refused"))]),
            };
            Json::object([
                ("answer", answer),
                ("block", Json::Text(hex(&row.block))),
                ("id", Json::text(&row.id)),
                ("menu", menu(&row.menu)),
                ("separated", Json::Bool(self.separated.contains(&row.id))),
                ("target", Json::text(&row.target)),
                ("word", word(&row.word)),
            ])
        });
        let captures = self.captures.iter().map(|c| {
            Json::object([
                ("block", Json::Text(hex(&c.block))),
                ("id", Json::text(&c.id)),
                ("menu", menu(&c.menu)),
                ("target", Json::text(&c.target)),
                ("word", word(&c.word)),
            ])
        });
        let stop = s.stop.as_ref().map_or(Json::Null, |p| {
            Json::object([("at", Json::text(&p.at)), ("phase", Json::text(p.phase)), ("scope", Json::text(&p.scope))])
        });
        let output = self.run.output.as_ref().map_or(Json::Null, |o| Json::Text(String::from_utf8_lossy(o).into()));
        provenance::canonical(&Json::object([
            ("captures", Json::List(captures.collect())),
            ("code", s.code.map_or(Json::Null, Json::text)),
            ("outcome", Json::text(s.outcome.name())),
            ("output", output),
            ("shell", Json::List(shell.collect())),
            ("stop", stop),
            (
                "used",
                Json::object([
                    ("kernel_cost", nat(s.used.kernel_cost)),
                    ("memory", nat(s.used.memory)),
                    ("output", nat(s.used.output)),
                    ("steps", nat(s.used.steps)),
                ]),
            ),
        ]))
    }
}
