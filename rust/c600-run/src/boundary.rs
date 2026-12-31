//! The run-time boundary under capability separation (LP2, M3; chapter 07, LQ21).
//!
//! [`Boundary`] is the runtime's adapter between a running program and the engine side (a [`Host`]). For one run it
//!
//! - builds the provenance block of everything the run stores or proposes from the run's [`Context`] (BND.22): the
//!   author class, the producing module and entry, the profile, whether the run read the state, and, as `parts`, the
//!   blocks of the arguments and stored values the run took in, with their join (BND.24). The IR has no operation that
//!   sets a field;
//! - stores workspace records and granted files with their blocks in a [`Store`], so a word carried through either
//!   keeps its block (BND.32; BND.47's storage row);
//! - in the solving profile, admits each proposal as the command layer's provenance adapter does at preview admission
//!   ([`admit_preview`]: BND.61, BND.84, BND.85), gives the program one fixed acknowledgement whatever the engine
//!   answered (BND.42, BND.43), and keeps the full answer for the shell (charter E6, ERR.13);
//! - in tool authoring and research, records each proposal as a capture and asks the engine for nothing, so no preview
//!   and no token exist (BND.60).
//!
//! [`Boundary::under`] applies policy table version 1 (OV-5). The interim reading stays the default until the hosts
//! switch. The checker owns the separation check (`c600-check::admit_under` under version 1). The boundary raises no
//! flow refusal (CT-BND-24). Recording the admitted-class declassifier awaits an FP.17 `declassified` format for
//! the class and policy identity.
//!
//! M3 drafts, which freeze with the IR and the command table:
//!
//! - The acknowledgement is the receipt `{base, id}`. `id` is the run's proposal number, `<run>/<n>`, assigned before
//!   the engine answers, so it is the same for an accepted and a refused proposal; the shell maps it to the preview. A
//!   capture gets the same receipt: no preview exists, so there is no effect, protection, end state or N to give.
//! - Records are per run, as capability separation records them: everything a run stores or proposes cites every
//!   block the run has taken in so far, in first-read order. `read_state` is `yes` when the admitted entry holds a
//!   state read, when the run read a snapshot, or when a part does not record `read_state: no`. A part that records
//!   `not_recorded` or is unreadable therefore joins as `yes`: FP.17 never infers `no`. Under version 1, a keyed read
//!   of a state-independent row leaves `read_state` as it was, and a solving run of a withheld class that read the
//!   state is refused at `publish_view`.
//! - The IR draft has one construct for snapshot and workspace reads. The adapter serves a name it stores as a
//!   workspace record and passes any other read to the engine as a snapshot read.
//! - Admission checks each block's format first and refuses with `PS1:capability.provenance_incompatible` a block
//!   that does not read, is in another form, names a pin the policy in force does not hold, or records a pick that
//!   does not resolve: its Ref is no version-1 `c600-pick` Ref, the store holds no such record ([`Store::picks`]), or
//!   the record's `chosen` differs from the block's (FP.38). A resolved pick from a list that is no fixed entry or
//!   fixed object set (the record's `fixed` is false) is refused with `LG3:capability.not_granted`: BND.54 serves the
//!   solver's own pick under BND.55, which stays open until the joint setting, so the interim admits none (LP2 draft;
//!   it fails closed). A pick from a fixed entry, such as a built-in setup search or repair list, passes, and admission
//!   follows the listed entry's block in `parts` (BND.85, CT-BND-29). Under version 1 the pick rule of BND.55 stands
//!   and a picked word takes the class of the list's producer (OV-5). The record's `list` names the entry or program
//!   that built the list (BND.54) by [`provenance::list_identity`], the digest of FP.17's `producer` of its output
//!   (LP6 reading, LP6-09), and admission resolves it through the producer's block: one of the word's kept parts must
//!   have that producer, so the traversal applies its class (BND.85). This holds for a shipped fixed entry too
//!   ([`BoundaryPolicy::fixed_lists`]), whose missing block is missing origin. Only a pick from a shipped fixed object
//!   set ([`BoundaryPolicy::fixed_object_sets`]) whose record says `fixed` has no producer to follow. A fork's list,
//!   marked fixed or not, has the fork's identity and is read as not fixed. A pick whose producer is not found reads
//!   unknown and is refused with `LG3:capability.not_granted` (BND.21). Then it refuses with
//!   `LG3:capability.not_granted` author `unknown`, research output and program output excluded by the policy. Under
//!   version 1 the admitted-class declassifier applies to each block regardless of its `read_state`.
//! - The engine's preview call does not take the block yet (KN5.9); the shell record keeps it beside the answer.
//! - A menu-word proposal ([`Request::ProposeMenu`], LB1.8) is admitted, answered and captured as a literal-word one;
//!   its shell record and capture hold the menu word in `menu` and leave `word` empty.
//! - The store is in memory and returns the stored value as written; M6's session store persists records and decodes
//!   them by the reader's type.
//! - A workspace write keeps its declared qualified type beside the value ([`Store::types`]), and
//!   [`Host::declared`] gives it for a read that the store serves; a read the store does not serve asks the engine,
//!   which declares the type of a value it holds as stored and nothing for state data. `perform` checks the declared
//!   type against the read's before the read ([`crate::stored::read_keeps`], LG2.19; FREEZE-01), so the check holds
//!   whatever wraps the interpreter (a module run's host, the runtime's child process, a debugger). A refusal is a
//!   host refusal of the row, charged as one. A record the store holds without a declared type, as a host preloads
//!   one into [`Store::records`] directly, is not checked; such a host keeps [`Store::types`] in step (draft).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use c600_digest::sha256;

use crate::interp::{Host, Limit, Refusal, Request, RowTariff, Sink};
use crate::menu::{MenuIdentity, INCOMPATIBLE_ALPHABET};
use crate::meter::code::NOT_GRANTED;
use crate::provenance::{self, field, Author, Pin, Producer, Profile, INCOMPATIBLE};
use crate::stored::read_keeps;
use crate::value::{MenuWord, Value};
use c600_ir::QTy;

/// Where a stored value lives.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Workspace(String),
    File(String),
}

/// A stored value, its canonical bytes and the canonical bytes of its block (FP.11's `provenance` field).
#[derive(Clone, Debug)]
pub struct Stored {
    pub value: Value,
    pub bytes: Vec<u8>,
    pub block: Vec<u8>,
}

/// Workspace records, granted files, every block the runtime has kept, and the session store's pick records, by
/// content digest.
#[derive(Clone, Debug, Default)]
pub struct Store {
    pub records: BTreeMap<Place, Stored>,
    pub blocks: BTreeMap<[u8; 32], Vec<u8>>,
    /// FP.38's `c600-pick` records as FP.5 bytes, by the SHA-256 of those bytes: what a block's `pick` Ref names. The
    /// host writes one when the solver picks (BND.54).
    pub picks: BTreeMap<[u8; 32], Vec<u8>>,
    /// The qualified type each workspace write declared, by place (LG2.19's storage row): what a later read, of this
    /// run or of a program admitted apart from the writer, is checked against.
    pub types: BTreeMap<Place, QTy>,
}

impl Store {
    /// Keeps block bytes, readable or not, under their content digest (PS1.33) and returns the digest.
    pub fn keep(&mut self, block: &[u8]) -> [u8; 32] {
        let digest = sha256(block);
        self.blocks.entry(digest).or_insert_with(|| block.to_vec());
        digest
    }

    /// Keeps a pick record's bytes under their content digest (FP.11, FP.38) and returns the digest.
    pub fn keep_pick(&mut self, record: &[u8]) -> [u8; 32] {
        let digest = sha256(record);
        self.picks.entry(digest).or_insert_with(|| record.to_vec());
        digest
    }
}

/// The contract and checker pins the policy in force can read (FP.17).
#[derive(Clone, Debug, Default)]
pub struct Pins {
    pub contracts: Vec<Pin>,
    pub checkers: Vec<Pin>,
}

/// Policy table version 1 as the boundary applies it (OV-5): plain data a host fills from
/// `c600_check::PolicyTable`. It has no default: an empty value would admit no class and withhold none, so a host
/// builds every field from the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundaryPolicy {
    /// The policy identity, the digest of the shipped table (BND.27, BND.28).
    pub identity: String,
    /// Author class names whose program words pass the admitted-class declassifier (OV-5 `admitted`).
    pub admitted: BTreeSet<String>,
    /// Author class names whose run publishes nothing after a state read (OV-5 `display`).
    pub withheld: BTreeSet<String>,
    /// Rows ruled `in` with state-independent facts (OV-5's static facts).
    pub state_independent_rows: BTreeSet<String>,
    /// Rows the base tier rules `in` (OV-5): the only engine rows a solver's tool reads in the solving profile
    /// ([`Boundary::engine_read`]).
    pub admitted_rows: BTreeSet<String>,
    /// The shipped manifest's fixed entries (setup search for a named target, the repair list) by the identity a pick
    /// record's `list` names them with ([`provenance::list_identity`]: the digest of FP.17's `producer` of the entry's
    /// output, module and entry together; OV-5's fork limits; BND.54). A fixed entry is a program, so a pick from it
    /// still needs the entry's block among the word's parts (BND.85's missing-origin rule), and the traversal applies
    /// the entry's class as for any list. Under capability separation the set therefore changes no admission outcome:
    /// it names the refusal (missing origin rather than an unknown producer) and records which lists are fixed. A pick
    /// record whose `fixed` is set for any other list, a fork's included, is read as a pick from a list that is not
    /// fixed.
    pub fixed_lists: BTreeSet<[u8; 32]>,
    /// The shipped manifest's fixed object sets (BND.55: such as any cap on the map) by the content digest a pick
    /// record's `list` names them with. No program built such a list, so a pick from one has no producer block to
    /// follow; it passes the pick check only when its record's `fixed` is set.
    pub fixed_object_sets: BTreeSet<[u8; 32]>,
}

/// Preview admission in a solving session (BND.61, BND.84, BND.85). It reads the stored blocks of the word and of
/// every part, recursively and in listed order, and performs no flow analysis. A refusal names the first block that
/// fails; the command layer gives the same answer at `operation.preview`.
pub fn admit_preview(block: &[u8], store: &Store, pins: &Pins) -> Result<(), Refusal> {
    admit_preview_with_policy(block, store, pins, None)
}

/// Preview admission with OV-5's admitted-class declassifier for the word's block and each part.
pub fn admit_preview_under(block: &[u8], store: &Store, pins: &Pins, policy: &BoundaryPolicy) -> Result<(), Refusal> {
    admit_preview_with_policy(block, store, pins, Some(policy))
}

fn admit_preview_with_policy(
    block: &[u8],
    store: &Store,
    pins: &Pins,
    policy: Option<&BoundaryPolicy>,
) -> Result<(), Refusal> {
    let mut pending = admit_one(block, store, pins, "the word's block", policy)?;
    pending.reverse();
    let mut seen = BTreeSet::new();
    while let Some(digest) = pending.pop() {
        if !seen.insert(digest) {
            continue;
        }
        let what = format!("part {}", provenance::hex(&digest));
        let Some(bytes) = store.blocks.get(&digest) else {
            let detail = format!("{what} has no stored content and reads unknown (BND.21, BND.85)");
            return Err(Refusal { code: NOT_GRANTED, detail });
        };
        let mut parts = admit_one(bytes, store, pins, &what, policy)?;
        parts.reverse();
        pending.extend(parts);
    }
    Ok(())
}

fn admit_one(
    bytes: &[u8],
    store: &Store,
    pins: &Pins,
    what: &str,
    policy: Option<&BoundaryPolicy>,
) -> Result<Vec<[u8; 32]>, Refusal> {
    let refuse = |code: &'static str, why: &str| Err(Refusal { code, detail: format!("{what} {why}") });
    let Ok(b) = provenance::read(bytes) else {
        return refuse(INCOMPATIBLE, "does not read as an FP.17 block and reads unknown (BND.21)");
    };
    if field::form(&b) != "capability_separation" {
        return refuse(INCOMPATIBLE, "is in another form; a switch of forms is a recorded migration (CT-BND-22)");
    }
    if !field::contract(&b).is_some_and(|p| pins.contracts.contains(&p)) {
        return refuse(INCOMPATIBLE, "names a contract pin the policy in force does not hold (FP.17)");
    }
    if field::checker(&b).is_some_and(|p| !pins.checkers.contains(&p)) {
        return refuse(INCOMPATIBLE, "names a checker pin the policy in force does not hold (FP.17)");
    }
    if field::has_pick(&b) {
        let Some(digest) = field::pick_record(&b) else {
            return refuse(
                INCOMPATIBLE,
                "records a pick whose Ref names no version-1 `c600-pick` record (FP.11, FP.38)",
            );
        };
        let record = pick_record(store, digest);
        let Some((fixed, chosen)) = record.as_ref().and_then(field::pick_payload) else {
            return refuse(INCOMPATIBLE, "records a pick whose `c600-pick` record does not resolve here (FP.38)");
        };
        if field::pick_chosen(&b) != Some(chosen) {
            return refuse(INCOMPATIBLE, "records a pick whose `chosen` differs from its record's (FP.38)");
        }
        match policy {
            None if !fixed => {
                let why = "records a pick from a list that is no fixed entry or fixed object set, which the interim \
                           does not admit while BND.55 is open (BND.54)";
                return refuse(NOT_GRANTED, why);
            }
            None => {}
            Some(policy) => {
                // OV-5: the pick rule of BND.55 stands, and a picked word takes the class of the list's producer.
                // `list` names the entry or program that built the list (BND.54), not a block, so it is resolved
                // through the producer's block among the word's parts (BND.85): the part whose `producer` has that
                // identity. The traversal below then applies the producer's class. Only a shipped fixed object set
                // has no producer to follow. A shipped fixed entry is a program like any other here, so its block
                // must be present too; a fork of the repair list or of setup search has another identity and is
                // not fixed (OV-5's fork limits).
                let Some(list) = record.as_ref().and_then(field::pick_list) else {
                    return refuse(INCOMPATIBLE, "records a pick whose `c600-pick` record names no list (FP.38)");
                };
                if !(fixed && policy.fixed_object_sets.contains(&list)) && !producer_among_parts(&b, list, store) {
                    let why = if fixed && policy.fixed_lists.contains(&list) {
                        "records a pick from a shipped fixed entry whose block is not among its kept parts, so the \
                         pick's origin is missing and reads unknown (BND.85, BND.21)"
                    } else {
                        "records a pick from a list that is no shipped fixed entry or fixed object set, and the \
                         list's producer is not among its kept parts, so its class reads unknown (OV-5, BND.21, \
                         BND.85)"
                    };
                    return refuse(NOT_GRANTED, why);
                }
            }
        }
    }
    let author = field::author(&b);
    if author == "unknown" {
        return refuse(NOT_GRANTED, "has author `unknown`, which no row admits (BND.21)");
    }
    if field::profile(&b) == "research" {
        return refuse(NOT_GRANTED, "is research output (BND.61)");
    }
    if field::producer(&b) == "program" && author != "built_in" && !policy.is_some_and(|p| p.admitted.contains(author))
    {
        return refuse(NOT_GRANTED, &format!("is the output of a solver-authored module, author `{author}` (BND.84)"));
    }
    Ok(field::parts(&b))
}

/// Where a picked word's list came from under policy table version 1, as preview admission resolves it (BND.85;
/// LP6-09): the kept block of the list's producer, or a shipped fixed object set, which no program built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickOrigin {
    Producer(Vec<u8>),
    ObjectSet,
}

/// The origin of the pick `block` records, resolved as [`admit_preview_under`] resolves it, for the label of the
/// shown preview (OV-5's labels; LP6-11). `None` when the block records no pick or the pick does not resolve: no
/// record, another `chosen`, no list, or no kept part with the list's producer. It admits nothing; admission decides.
pub fn pick_origin(block: &[u8], store: &Store, policy: &BoundaryPolicy) -> Option<PickOrigin> {
    let b = provenance::read(block).ok()?;
    let record = pick_record(store, field::pick_record(&b)?)?;
    let (fixed, chosen) = field::pick_payload(&record)?;
    if field::pick_chosen(&b) != Some(chosen) {
        return None;
    }
    let list = field::pick_list(&record)?;
    if fixed && policy.fixed_object_sets.contains(&list) {
        return Some(PickOrigin::ObjectSet);
    }
    producer_part(&b, list, store).map(PickOrigin::Producer)
}

/// The `c600-pick` record the store keeps under `digest`, when its bytes are the canonical bytes of what they parse to
/// (FP.5, FP.38).
fn pick_record(store: &Store, digest: [u8; 32]) -> Option<provenance::Json> {
    store.picks.get(&digest).and_then(|r| provenance::parse(r).filter(|j| provenance::canonical(j) == *r))
}

/// The kept block among `b`'s parts whose producer is the entry or program `list` names, if any.
fn producer_part(b: &provenance::Json, list: [u8; 32], store: &Store) -> Option<Vec<u8>> {
    field::parts(b).iter().find_map(|part| {
        let bytes = store.blocks.get(part)?;
        let block = provenance::read(bytes).ok()?;
        (field::producer_identity(&block) == Some(list)).then(|| bytes.clone())
    })
}

/// Whether one of `b`'s parts is a kept block whose producer is the entry or program `list` names (BND.54, BND.85):
/// [`field::producer_identity`] of the part's block equals `list`. A part the store does not hold, or that does not
/// read, cannot show its producer.
fn producer_among_parts(b: &provenance::Json, list: [u8; 32], store: &Store) -> bool {
    producer_part(b, list, store).is_some()
}

/// What the host knows about one run (BND.17, BND.22).
#[derive(Clone, Debug)]
pub struct Context {
    /// Names the run in proposal IDs.
    pub run: String,
    /// The revision the run reads: the acknowledgement's `base`.
    pub base: String,
    pub producer: Producer,
    /// Whether the admitted entry holds a state read: `c600-check`'s `Separation::reads_state`.
    pub reads_state: bool,
    /// The stored blocks of the entry's arguments, as the shell holds them.
    pub inputs: Vec<Vec<u8>>,
    pub pins: Pins,
}

/// What the shell shows for a proposal in a solving session: the engine's full answer (charter E6, ERR.13).
#[derive(Clone, Debug)]
pub struct Shown {
    pub id: String,
    pub word: Vec<i32>,
    /// A menu-word proposal's word (LB1.8; LP2 draft): its letters and the identity block of its alphabet. `word` is
    /// then empty.
    pub menu: Option<MenuWord>,
    pub target: String,
    pub block: [u8; 32],
    pub answer: Answer,
}

#[derive(Clone, Debug)]
pub enum Answer {
    /// The engine's receipt, every field included.
    Previewed(Value),
    /// Refused at admission, before the engine saw the proposal, or by the engine.
    Refused(Refusal),
}

/// A proposal in tool authoring or research, recorded for a test to read (BND.60).
#[derive(Clone, Debug)]
pub struct Capture {
    pub id: String,
    pub word: Vec<i32>,
    /// A menu-word proposal's word (LB1.8; LP2 draft); `word` is then empty.
    pub menu: Option<MenuWord>,
    pub target: String,
    pub block: [u8; 32],
}

/// The runtime's adapter for one run.
pub struct Boundary<'a> {
    engine: &'a mut dyn Host,
    store: &'a mut Store,
    context: Context,
    policy: Option<BoundaryPolicy>,
    parts: Vec<[u8; 32]>,
    reads_state: bool,
    proposals: u64,
    pub shell: Vec<Shown>,
    pub captures: Vec<Capture>,
}

impl<'a> Boundary<'a> {
    pub fn new(engine: &'a mut dyn Host, store: &'a mut Store, context: Context) -> Self {
        let inputs = context.inputs.clone();
        let mut boundary = Boundary {
            engine,
            store,
            reads_state: context.reads_state,
            context,
            policy: None,
            parts: Vec::new(),
            proposals: 0,
            shell: Vec::new(),
            captures: Vec::new(),
        };
        for input in &inputs {
            boundary.join(input);
        }
        boundary
    }

    /// OV-5 at a keyless read that the store does not hold and the engine would answer: in the solving profile under
    /// version 1, a solver's tool reads only a row the base tier rules `in`, and any other name is refused with
    /// `LG3:capability.not_granted` before the engine is asked (BND.21, BND.64). Gives whether the read joins the run's
    /// `read_state`: always, except a solver's read of a state-independent row under version 1. A built-in tool's
    /// rows stay as its class lists them. The checker refuses the names it knows statically (`c600-check::admit_under`);
    /// this is the decision for the rest, kept in one place for the engine read node.
    fn engine_read(&self, query: &str) -> Result<bool, &'static str> {
        let producer = &self.context.producer;
        let Some(policy) = self.policy.as_ref().filter(|_| producer.author != Author::BuiltIn) else {
            return Ok(true);
        };
        if producer.profile == Profile::Solving && !policy.admitted_rows.contains(query) {
            return Err(NOT_GRANTED);
        }
        Ok(!(producer.profile == Profile::Solving && policy.state_independent_rows.contains(query)))
    }

    /// Applies OV-5's policy table to this run.
    pub fn under(mut self, policy: BoundaryPolicy) -> Self {
        self.policy = Some(policy);
        self
    }

    /// The canonical block of what the run stores or proposes now (BND.22, BND.24).
    pub fn block(&self) -> Vec<u8> {
        provenance::canonical(&provenance::program(&self.context.producer, self.reads_state, &self.parts))
    }

    /// Whether what this run took in may stand beside its own reads of the state (LG3.13's exception, owner, 31 December
    /// 2026): a part that may depend on the state is itself the output of the solver's own program, and so is every such
    /// part below it. An imported macro, whose reads nobody recorded, and what a built-in, forked or imported tool worked
    /// out from the state are none, and neither is a part that the store does not hold (BND.21).
    pub fn took_in_own_reads_alone(&self) -> bool {
        let mut pending = self.parts.clone();
        let mut seen = BTreeSet::new();
        while let Some(digest) = pending.pop() {
            if !seen.insert(digest) {
                continue;
            }
            let Some(block) = self.store.blocks.get(&digest).and_then(|bytes| provenance::read(bytes).ok()) else {
                return false;
            };
            let own = field::author(&block) == "own" && field::producer(&block) == "program";
            if field::may_read_state(&block) && !own {
                return false;
            }
            pending.extend(field::parts(&block));
        }
        true
    }

    fn join(&mut self, block: &[u8]) {
        let digest = self.store.keep(block);
        if !self.parts.contains(&digest) {
            self.parts.push(digest);
        }
        if provenance::read(block).map_or(true, |b| field::may_read_state(&b)) {
            self.reads_state = true;
        }
    }

    fn propose(&mut self, request: &Request, word: &[i32], menu: Option<MenuWord>, target: &str) -> Value {
        self.proposals += 1;
        let id = format!("{}/{}", self.context.run, self.proposals);
        let block = self.block();
        let digest = self.store.keep(&block);
        let (word, target) = (word.to_vec(), target.to_string());
        if self.context.producer.profile == Profile::Solving {
            let admission = match &self.policy {
                Some(policy) => admit_preview_under(&block, self.store, &self.context.pins, policy),
                None => admit_preview(&block, self.store, &self.context.pins),
            };
            let answer = match admission {
                Err(refusal) => Answer::Refused(refusal),
                Ok(()) => match self.engine.perform(request) {
                    Ok(receipt) => Answer::Previewed(receipt),
                    Err(code) => Answer::Refused(Refusal { code, detail: "the engine refused the preview".into() }),
                },
            };
            self.shell.push(Shown { id: id.clone(), word, menu, target, block: digest, answer });
        } else {
            self.captures.push(Capture { id: id.clone(), word, menu, target, block: digest });
        }
        Value::receipt(vec![("base", Value::text(&self.context.base)), ("id", Value::text(&id))])
    }
}

impl Host for Boundary<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match request {
            Request::Snapshot { query, .. }
                if !self.store.records.contains_key(&Place::Workspace((*query).to_owned())) =>
            {
                self.engine_read(query)?;
            }
            Request::SnapshotWith { query, .. } => {
                self.engine_read(query)?;
            }
            _ => {}
        }
        self.engine.tariff(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.engine.more(limit, given)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        let place = match request {
            Request::Snapshot { query, .. } => Place::Workspace(query.to_string()),
            Request::FileRead { path, .. } => Place::File(path.to_string()),
            Request::Propose { word, target, .. } => return Ok(self.propose(request, word, None, target)),
            Request::ProposeMenu { letters, menu, target, .. } => {
                // The interpreter builds the request from a word of the pinned alphabet; a request built otherwise
                // with an index of 600 or more is refused before it is shown or captured.
                let Some(word) = MenuWord::new(Arc::new(MenuIdentity::clone(menu)), letters) else {
                    return Err(INCOMPATIBLE_ALPHABET);
                };
                return Ok(self.propose(request, &[], Some(word), target));
            }
            Request::SnapshotWith { query, .. } => {
                // OV-5's static facts and base-tier row gate apply to the solver's tools; a built-in tool's rows stay
                // as its class lists them, so its keyed reads join as a state read under either policy.
                if self.engine_read(query)? {
                    self.reads_state = true;
                }
                return self.engine.perform(request);
            }
            // A kernel row of the identity tower is judged as a keyed read of the same row (LP6-03): it joins as a
            // state read unless version 1 rules the row state-independent for a solver's tool. Under version 1,
            // `import` and `resolve` are state-independent while the pinned menu is fixed during a Jumble episode, so
            // a solver's tool that reads only them publishes as one that read no state; under the interim reading, or
            // for a built-in tool, every kernel row counts as a state read as before. `resolve` (T3 draft) arrives as
            // `Request::Kernel` with `KernelOp::Resolve`, a request kind of its own, which the engine, the profile's
            // host, grants or refuses by its operation alone, apart from the reads and from `derive` (BND.57). The
            // checker's `Row::Resolve` lets a class deny it before the run.
            Request::Kernel { op, .. } => {
                let built_in = self.context.producer.author == Author::BuiltIn;
                if built_in || !self.policy.as_ref().is_some_and(|p| p.state_independent_rows.contains(&op.row())) {
                    self.reads_state = true;
                }
                return self.engine.perform(request);
            }
            _ => return self.engine.perform(request),
        };
        // A stored value keeps the qualifier its writer declared: a reader admitted apart from the writer cannot take
        // it under a weaker type (LG2.19; FREEZE-01). The check precedes the read on both paths, so a refused read
        // joins no block, reads no state and asks the engine nothing.
        if let (Place::Workspace(_), Request::Snapshot { ty, .. }) = (&place, request) {
            if let Some(stored) = self.declared(request) {
                read_keeps(&stored, ty)?;
            }
        }
        if let Some(stored) = self.store.records.get(&place) {
            let (value, block) = (stored.value.clone(), stored.block.clone());
            self.join(&block);
            return Ok(value);
        }
        if let Request::Snapshot { query, .. } = request {
            if self.engine_read(query)? {
                self.reads_state = true;
            }
        }
        self.engine.perform(request)
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        // The store serves a name it holds as a workspace record first, as `perform` does.
        if let Request::Snapshot { query, .. } = request {
            let place = Place::Workspace(query.to_string());
            if self.store.records.contains_key(&place) {
                return self.store.types.get(&place).cloned();
            }
        }
        self.engine.declared(request)
    }

    fn sink(
        &mut self,
        sink: &Sink,
        value: &Value,
        bytes: &[u8],
        site: Option<&crate::step::Operation>,
    ) -> Result<(), &'static str> {
        let place = match sink {
            Sink::Workspace { record, .. } => Place::Workspace(record.to_string()),
            Sink::File { path } => Place::File(path.to_string()),
            Sink::View
                if self.context.producer.profile == Profile::Solving
                    && self.reads_state
                    && self
                        .policy
                        .as_ref()
                        .is_some_and(|p| p.withheld.contains(self.context.producer.author.name())) =>
            {
                return Err(NOT_GRANTED);
            }
            _ => return self.engine.sink(sink, value, bytes, site),
        };
        match sink {
            Sink::Workspace { ty, .. } => self.store.types.insert(place.clone(), QTy::clone(ty)),
            _ => self.store.types.remove(&place),
        };
        let block = self.block();
        self.store.keep(&block);
        self.store.records.insert(place, Stored { value: value.clone(), bytes: bytes.to_vec(), block });
        Ok(())
    }
}
