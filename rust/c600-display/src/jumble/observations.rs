//! Producers for the jumbling payloads J07, J09, J11 and J12 (RM.34; JI.41's "Domain and lattice masks", "Rim map
//! and counts", "Covers and repair rows", "Release/word check data" and "Nu and correction-set observations"). Each
//! asks M5's and M8's engine (`c600_jumble::observe`, `observe::cuts`, `nu` and `corrections`) about one state and
//! copies its exact answer, bound to that state's pose digest. Like J08's seam table they are payloads, not supported
//! rows: no plan for them is produced or published, and the fixture report keeps them unsupported (RM.15). They rank,
//! filter, select, default and execute nothing. An answer that did not complete, or that lacks a field, is a
//! [`Missing`] value, never a shortened or filled-in payload.

use std::collections::BTreeMap;

use c600_digest::sha256_hex;
use c600_jumble::corrections;
use c600_jumble::levels::{Base, Partial as Exact, ReachKind};
use c600_jumble::model::{NP, POLES};
use c600_jumble::nu;
use c600_jumble::observe::{self, cuts, Batch, Rows, Scope};
use c600_jumble::state::{Cancel, Halt, Pose, State};
use c600_jumble::twist::Twist;
use c600_jumble::Context as Engine;
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Puzzle};

use super::contacts::{self, Contact};
use super::Missing;
use crate::crosswalk::{self, Catalogue, Correction, CoverTable, NuObservation, ReleaseLog, RepairList};
use crate::error::Error;
use crate::pick::Partial;

// ------------------------------------------------------------------------------------------------ answer fields

fn field<'a>(answer: &'a Value, row: &'static str, name: &'static str) -> Result<&'a Value, Missing> {
    answer.get(name).ok_or(Missing::Malformed { row, field: name })
}

fn text<'a>(answer: &'a Value, row: &'static str, name: &'static str) -> Result<&'a str, Missing> {
    field(answer, row, name)?.as_str().ok_or(Missing::Malformed { row, field: name })
}

fn int(answer: &Value, row: &'static str, name: &'static str) -> Result<i64, Missing> {
    field(answer, row, name)?.as_i64().ok_or(Missing::Malformed { row, field: name })
}

/// An integer field that may be `null`.
fn opt_int(answer: &Value, row: &'static str, name: &'static str) -> Result<Option<i64>, Missing> {
    match field(answer, row, name)? {
        Value::Null => Ok(None),
        value => value.as_i64().map(Some).ok_or(Missing::Malformed { row, field: name }),
    }
}

/// A text field that may be `null`.
fn opt_text(answer: &Value, row: &'static str, name: &'static str) -> Result<Option<String>, Missing> {
    match field(answer, row, name)? {
        Value::Null => Ok(None),
        value => value.as_str().map(|s| Some(s.to_owned())).ok_or(Missing::Malformed { row, field: name }),
    }
}

fn array<'a>(answer: &'a Value, row: &'static str, name: &'static str) -> Result<&'a [Value], Missing> {
    field(answer, row, name)?.as_array().ok_or(Missing::Malformed { row, field: name })
}

/// The answer's status must be `complete`; any other status (`cut_off`, `cancelled`, `error`, a refusal) is
/// [`Missing::Incomplete`].
fn completed(answer: &Value, row: &'static str, complete: &str) -> Result<(), Missing> {
    match answer.get("status").and_then(Value::as_str) {
        Some(status) if status == complete => Ok(()),
        Some(status) => Err(Missing::Incomplete { row, status: status.to_owned() }),
        None => Err(Missing::Malformed { row, field: "status" }),
    }
}

/// A cap or piece ID below `bound`.
fn id(value: &Value, row: &'static str, name: &'static str, bound: usize) -> Result<u32, Missing> {
    value
        .as_i64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| (v as usize) < bound)
        .ok_or(Missing::Malformed { row, field: name })
}

// ----------------------------------------------------------------------------------------------- J07: masks

/// A piece mask of J07 (JI.41 "Domain and lattice masks"): exactly one bit per piece, 177,120 bits, bound to the
/// pose digest of the state it was read on. Membership comes from the engine's exact answer, never from floats or a
/// pose index of another revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PieceMask {
    pub input: String,
    words: Vec<u64>,
}

impl PieceMask {
    /// The number of bits: one per piece of the model.
    pub const BITS: usize = NP;

    fn empty(input: &str) -> PieceMask {
        PieceMask { input: input.to_owned(), words: vec![0; NP.div_ceil(64)] }
    }

    fn insert(&mut self, piece: u32) {
        self.words[piece as usize / 64] |= 1 << (piece % 64);
    }

    pub fn contains(&self, piece: u32) -> bool {
        (piece as usize) < NP && self.words[piece as usize / 64] & (1 << (piece % 64)) != 0
    }

    /// The number of pieces in the mask.
    pub fn count(&self) -> u64 {
        self.words.iter().map(|w| u64::from(w.count_ones())).sum()
    }

    /// The bits, piece p at bit p % 64 of word p / 64; the bits past piece 177,119 are 0.
    pub fn words(&self) -> &[u64] {
        &self.words
    }
}

/// The domain and lattice masks of one state (J07): the pieces on the lattice, and the pieces of each exact domain
/// (JI.53's coset key), in domain-ID order. Only domains that hold a piece are listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainMasks {
    pub input: String,
    /// The ID of the lattice domain, the domain of every pose in K⁺.
    pub lattice_domain: String,
    /// The pieces whose pose is in K⁺.
    pub lattice: PieceMask,
    pub domains: Vec<(String, PieceMask)>,
}

/// J07's domain and lattice masks of `state`, from the engine's `units` (JI.9: every piece off the lattice, grouped
/// by exact pose, with its pose's domain) and `heights` (the lattice domain's ID and the off count). A piece no unit
/// names is on the lattice, in the lattice domain; the off count of `heights` must agree with the units, or the
/// answer is [`Missing::Malformed`].
pub fn domain_masks(engine: &Engine, state: &State) -> Result<DomainMasks, Missing> {
    const ROW: &str = "J07";
    let input = state.digest(engine);
    let units = observe::units(engine, state, None).map_err(Missing::Engine)?;
    completed(&units, ROW, "ok")?;
    if units.get("complete") != Some(&Value::Bool(true)) {
        return Err(Missing::Incomplete { row: ROW, status: "incomplete".to_owned() });
    }
    let heights = observe::heights(engine, state).map_err(Missing::Engine)?;
    let lattice_domain = text(&heights, ROW, "lattice_key")?.to_owned();
    let mut off = PieceMask::empty(&input);
    let mut domains: BTreeMap<String, PieceMask> = BTreeMap::new();
    for unit in array(&units, ROW, "units")? {
        let domain = text(unit, ROW, "domain")?;
        let mask = domains.entry(domain.to_owned()).or_insert_with(|| PieceMask::empty(&input));
        for member in array(unit, ROW, "members")? {
            let piece = id(member, ROW, "members", NP)?;
            if off.contains(piece) {
                return Err(Missing::Malformed { row: ROW, field: "members" });
            }
            off.insert(piece);
            mask.insert(piece);
        }
    }
    if int(&heights, ROW, "off")? != off.count() as i64 {
        return Err(Missing::Malformed { row: ROW, field: "off" });
    }
    let mut lattice = PieceMask::empty(&input);
    for piece in (0..NP as u32).filter(|&piece| !off.contains(piece)) {
        lattice.insert(piece);
    }
    if lattice.count() > 0 {
        let mask = domains.entry(lattice_domain.clone()).or_insert_with(|| PieceMask::empty(&input));
        for (word, &bits) in mask.words.iter_mut().zip(&lattice.words) {
            *word |= bits;
        }
    }
    Ok(DomainMasks { input, lattice_domain, lattice, domains: domains.into_iter().collect() })
}

// ------------------------------------------------------------------------------------------ J07: rims, counts

/// The rim counts of an admissible cap (JI.6 `rim_summary`): N_c, In_c, Out_c, A_c, the floor F_c and whether N_c is at
/// the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RimCounts {
    pub n: i64,
    pub inside: i64,
    pub outside: i64,
    pub aligned: i64,
    pub floor: i64,
    pub at_floor: bool,
}

/// One cap of the rim map (J07, JI.41 "Rim map and counts"). Only an admissible cap has a rim: a blocked cap has none
/// and an uncertain one claims none, so their counts are `None` with the engine's reason, never zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapRim {
    pub cap: u32,
    pub status: String,
    /// Whether the cap is blocked; `None` when its classification is uncertain.
    pub blocked: Option<bool>,
    pub rim: Option<RimCounts>,
    /// Why the counts are undefined (`cap_not_admissible`, `uncertain_under_budget`).
    pub undefined: Option<String>,
}

/// X5's left-height counts (J07): every bin the engine keeps (`n_0`, `n_2`, `n_4`, `n_6`, `n_above_6`, and a sparse
/// odd bin where one occurs), in key order, and the largest left height above 6, `None` when no piece has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeightCounts {
    pub bins: Vec<(String, i64)>,
    pub max_above_6: Option<i64>,
}

impl HeightCounts {
    fn metadata(&self, max_left_height: i64, phi: i64) -> Value {
        json::object([
            ("bins", Value::Object(self.bins.iter().map(|(k, v)| (k.clone(), Value::Int(*v))).collect())),
            ("max_above_6", self.max_above_6.map_or(Value::Null, Value::Int)),
            ("max_left_height", Value::Int(max_left_height)),
            ("phi", Value::Int(phi)),
        ])
    }

    /// The count of one bin, 0 when the engine kept no such bin.
    pub fn bin(&self, key: &str) -> i64 {
        self.bins.iter().find(|(k, _)| k == key).map_or(0, |&(_, n)| n)
    }
}

/// The rim map and counts of one state (J07): every cap in cap-ID order, the sum of N_c over the caps (`grip_n`),
/// total N from a seam enumeration of scope `all`, and X5's counts. The sums are undefined, with the reason, when
/// their coverage is not full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RimMap {
    pub input: String,
    pub caps: Vec<CapRim>,
    pub grip_n: Partial<i64>,
    pub total_n: Partial<u64>,
    pub heights: HeightCounts,
}

/// J07's rim map of `state`: `rim_summary` over all 600 caps, `seam_facts` of scope `all` with `Rows::None` run as
/// `batch` for total N, and `heights` for X5's counts. Caps keep the engine's cap-ID order; there is no sort, cap rank
/// or helpful-twist field. Total N is undefined unless the seam batch completed, and `grip_n` unless every cap was
/// classified. `eval_budget` bounds each classification. The state is read, never changed.
pub fn rim_map(engine: &Engine, state: &mut State, batch: &Batch, eval_budget: Option<u64>) -> Result<RimMap, Missing> {
    const ROW: &str = "J07";
    if batch.chunk == 0 {
        return Err(Missing::Malformed { row: ROW, field: "chunk" });
    }
    let input = state.digest(engine);
    let (caps, _rim_complete, _uncertain, grip_n) =
        read_rim_summary(engine, state, &input, eval_budget, Cancel::NEVER)?;
    let facts =
        observe::seam_facts(engine, state, Scope::All, batch, Rows::None, eval_budget).map_err(Missing::Engine)?;
    let total_n = match parse_seams(&facts)? {
        Some(seams) => match seams.totals {
            Some(totals) => Partial::Total(totals.total_n),
            None => Partial::Undefined("the enumeration stopped before full coverage".to_owned()),
        },
        None => Partial::Undefined("the enumeration stopped before full coverage".to_owned()),
    };
    let (heights, ..) = read_heights(&observe::heights(engine, state).map_err(Missing::Engine)?)?;
    Ok(RimMap { input, caps, grip_n, total_n, heights })
}

// --------------------------------------------------------------------------------------- J09: covers, repair

/// A completed cover table of J09 (JI.12 `covers`): the [`CoverTable`] of every cap meeting the named cap, in cap-ID
/// order, and the engine's answer for each, copied in the same order (both directions, their counts and the
/// straddlers on the face). It marks, ranks and focuses nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Covers {
    pub input: String,
    pub table: CoverTable,
    pub answers: Vec<Value>,
}

/// J09's cover table at `cap` on `state`. Only a completed answer is a table: a job the classification budget cut off,
/// and an error (a blocked or closed cap), are [`Missing::Incomplete`] with the answer's status; a cap outside the
/// model is the engine's refusal, also incomplete. The state is read, never changed.
pub fn covers(engine: &Engine, state: &mut State, cap: u32, eval_budget: Option<u64>) -> Result<Covers, Missing> {
    const ROW: &str = "J09";
    let answer = cuts::covers(engine, state, i64::from(cap), eval_budget).map_err(Missing::Engine)?;
    completed(&answer, ROW, "completed")?;
    let input = text(&answer, ROW, "input_digest")?.to_owned();
    let answers = array(&answer, ROW, "answers")?.to_vec();
    let rows = answers
        .iter()
        .map(|row| id(field(row, ROW, "cap")?, ROW, "cap", c600_jumble::model::POLES))
        .collect::<Result<Vec<u32>, Missing>>()?;
    let domain = array(&answer, ROW, "domain")?;
    if domain.len() != rows.len() || domain.iter().zip(&rows).any(|(d, &r)| d.as_i64() != Some(i64::from(r))) {
        return Err(Missing::Malformed { row: ROW, field: "answers" });
    }
    let table = CoverTable::new(cap, rows).map_err(|_| Missing::Malformed { row: ROW, field: "answers" })?;
    Ok(Covers { input, table, answers })
}

/// One row of a completed repair list (J09; JI.12 `repair_list`): the item x, the meeting cap d, the items y and z,
/// and the change of N, which is negative. The owner's reading of 17 October 2026 lets the program list these pairs
/// in a neutral order for the solver to pick from; nothing here ranks or picks one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepairRow {
    pub x: u32,
    pub d: u32,
    pub y: u32,
    pub z: u32,
    pub delta: i64,
}

/// A repair list of J09: the [`RepairList`] of RM.37 (its completed pairs (x, d), or cut off), the rows of a completed
/// list in the engine's order (pinned item order, then cap-ID order), and the number of pairs tried, which is coverage
/// and never a negative claim when the list stopped early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repairs {
    pub list: RepairList,
    pub rows: Vec<RepairRow>,
    pub pairs_tried: u64,
}

/// J09's repair list at `cap` on `state`, with the engine's pair budget `max_pairs`, cancellation point `cancel_after`
/// and classification budget. A completed answer is [`RepairList::Completed`]; a cut-off or cancelled one is
/// [`RepairList::CutOff`] with no rows, so it supplies no negative; an error (a blocked or closed cap, free mode) or a
/// refusal is [`Missing::Incomplete`].
pub fn repair_list(
    engine: &Engine,
    state: &State,
    cap: u32,
    max_pairs: Option<u64>,
    cancel_after: Option<u64>,
    eval_budget: Option<u64>,
) -> Result<Repairs, Missing> {
    const ROW: &str = "J09";
    let answer = cuts::repair_list(engine, state, i64::from(cap), max_pairs, cancel_after, eval_budget)
        .map_err(Missing::Engine)?;
    let status = text(&answer, ROW, "status")?;
    let input = text(&answer, ROW, "input_digest")?.to_owned();
    let pairs_tried = int(field(&answer, ROW, "coverage")?, ROW, "pairs_tried")?;
    let pairs_tried = u64::try_from(pairs_tried).map_err(|_| Missing::Malformed { row: ROW, field: "coverage" })?;
    match status {
        "completed" => {
            let mut rows = Vec::new();
            for row in array(&answer, ROW, "rows")? {
                let values =
                    row.as_array().filter(|v| v.len() == 5).ok_or(Missing::Malformed { row: ROW, field: "rows" })?;
                let item = |v: &Value| id(v, ROW, "rows", u32::MAX as usize);
                let delta =
                    values[4].as_i64().filter(|&d| d < 0).ok_or(Missing::Malformed { row: ROW, field: "rows" })?;
                rows.push(RepairRow {
                    x: item(&values[0])?,
                    d: id(&values[1], ROW, "rows", c600_jumble::model::POLES)?,
                    y: item(&values[2])?,
                    z: item(&values[3])?,
                    delta,
                });
            }
            let repairs = rows.iter().map(|row| (row.x, row.d)).collect();
            Ok(Repairs { list: RepairList::Completed { cap, input, repairs }, rows, pairs_tried })
        }
        "cut_off" | "cancelled" => {
            if field(&answer, ROW, "rows")? != &Value::Null {
                return Err(Missing::Malformed { row: ROW, field: "rows" });
            }
            Ok(Repairs { list: RepairList::CutOff { cap, input }, rows: Vec::new(), pairs_tried })
        }
        other => Err(Missing::Incomplete { row: ROW, status: other.to_owned() }),
    }
}

// ------------------------------------------------------------------------------------------- J11: word checks

/// A word or release check of J11 (JI.11's `WordObservation`), bound to its start digest and the word's digest. The
/// engine's answer is kept whole; the fields the shell binds on are read out. A refused letter ends the check: the
/// suffix after it is unchecked and stays uncovered, and every end-state field is undefined. The step flag is LB3.8's
/// conjunction, undefined without a named unit; it is no score and grants no permission to execute.
#[derive(Clone, Debug, PartialEq)]
pub struct WordObservation {
    pub start: String,
    pub word: String,
    pub letters: u64,
    /// The processed prefix [0, processed): the letters checked, a refused letter last.
    pub processed: u64,
    /// The first refused letter and its status.
    pub refused: Option<(u64, String)>,
    pub end: Partial<String>,
    pub step: Partial<bool>,
    pub answer: Value,
}

impl WordObservation {
    /// Keeps this completed check in `log` at `revision`, under the word's digest, after the checks tried before it.
    /// A check of another revision is not kept (J11; RM.37's [`ReleaseLog`]).
    pub fn keep(&self, log: &mut ReleaseLog, revision: u64) -> bool {
        log.check(revision, &self.word)
    }
}

fn word_observation(answer: Value) -> Result<WordObservation, Missing> {
    const ROW: &str = "J11";
    completed(&answer, ROW, "ok")?;
    let count = |name: &'static str| -> Result<u64, Missing> {
        u64::try_from(int(&answer, ROW, name)?).map_err(|_| Missing::Malformed { row: ROW, field: name })
    };
    let processed = array(&answer, ROW, "processed")?;
    let processed = match processed {
        [start, end] if start.as_i64() == Some(0) => end
            .as_i64()
            .and_then(|e| u64::try_from(e).ok())
            .ok_or(Missing::Malformed { row: ROW, field: "processed" })?,
        _ => return Err(Missing::Malformed { row: ROW, field: "processed" }),
    };
    let refused = match (opt_int(&answer, ROW, "failing_letter_index")?, opt_text(&answer, ROW, "failing_status")?) {
        (None, None) => None,
        (Some(index), Some(status)) if index >= 0 => Some((index as u64, status)),
        _ => return Err(Missing::Malformed { row: ROW, field: "failing_status" }),
    };
    let end = match (answer.get("end_digest").and_then(Value::as_str), opt_text(&answer, ROW, "end_state_undefined")?) {
        (Some(digest), None) => Partial::Total(digest.to_owned()),
        (None, Some(reason)) => Partial::Undefined(reason),
        _ => return Err(Missing::Malformed { row: ROW, field: "end_digest" }),
    };
    let step = match (field(&answer, ROW, "step_flag")?, opt_text(&answer, ROW, "step_flag_undefined")?) {
        (Value::Bool(flag), None) => Partial::Total(*flag),
        (Value::Null, Some(reason)) => Partial::Undefined(reason),
        _ => return Err(Missing::Malformed { row: ROW, field: "step_flag" }),
    };
    Ok(WordObservation {
        start: text(&answer, ROW, "start_digest")?.to_owned(),
        word: text(&answer, ROW, "word_digest")?.to_owned(),
        letters: count("letters")?,
        processed,
        refused,
        end,
        step,
        answer,
    })
}

/// J11's word check (JI.11 `word_check`) of the solver's `letters` from `start`, with the solver's optional unit and
/// cap. A unit or cap outside the model is the engine's refusal, [`Missing::Incomplete`]. `start` never changes.
pub fn word_check(
    engine: &Engine,
    start: &State,
    letters: &[([i64; 2], Twist)],
    unit: Option<&[i64]>,
    cap: Option<i64>,
    eval_budget: Option<u64>,
) -> Result<WordObservation, Missing> {
    word_observation(observe::word_check(engine, start, letters, unit, cap, eval_budget).map_err(Missing::Engine)?)
}

/// J11's release check (JI.6 `release_check`) of one released letter: its one-letter word check with the rim of the
/// letter's cap before and after, which stay in [`WordObservation::answer`].
pub fn release_check(
    engine: &Engine,
    start: &State,
    letter: &([i64; 2], Twist),
    cap: Option<i64>,
    eval_budget: Option<u64>,
) -> Result<WordObservation, Missing> {
    word_observation(cuts::release_check(engine, start, letter, cap, eval_budget).map_err(Missing::Engine)?)
}

// ------------------------------------------------------------------------------------------------ J12: nu

/// J12's correction catalogue: the shipped catalogue's 36 rows in ID order, each row's ν effect as its 45 values, over
/// ν's coordinate moduli (2 for the bits, 5 for C5_17 and C5_28). Nothing is filtered, lit or reordered by state. An
/// engine error reading the catalogue is [`Missing::Engine`].
pub fn catalogue() -> Result<Catalogue, Missing> {
    let shipped = corrections::catalogue().map_err(|error| Missing::Engine(error.0))?;
    let rows =
        shipped.rows().iter().map(|row| Correction { id: row.id(), effect: row.row().values().to_vec() }).collect();
    Catalogue::new(rows, nu::MODULI.to_vec()).map_err(|error| Missing::Engine(error.summary))
}

/// J12's ν observation of a base (KN2.4's `nu` row): the 45 values on a lattice configuration, with the nine
/// coordinates A5 fixes at 0 (`nu::I_A_FIXED`) named only when the engine's claim covers them: the state's menu is I_a
/// by its order-free identity and its claim is witnessed at that state. Off the lattice it is
/// [`NuObservation::OffLattice`], never zeros or an older value; a raw table with two pieces in one chamber is
/// [`Missing::Undefined`] with `pieces_collide`. [`crosswalk::nu`] then refuses a nonzero fixed coordinate in form
/// freeze, exactly when the engine's row refuses it.
pub fn nu_observation(engine: &Engine, base: Base) -> Result<NuObservation, Missing> {
    let (state, claim) = match base {
        Base::Snapshot(snapshot) => (snapshot.state(), snapshot.reachability()),
        Base::Derived(derived) => (derived.state(), derived.reachability()),
    };
    let claimed = state.menu().map(|menu| menu.identity.as_str()) == Some(nu::I_A_MENU_IDENTITY)
        && claim.kind() == ReachKind::Witnessed
        && claim.at().is_some_and(|at| at == state.digest(engine));
    match nu::value(engine, state).map_err(|error| Missing::Engine(error.0))? {
        Exact::Total(value) => Ok(NuObservation::Lattice {
            nu: value.values().to_vec(),
            fixed: if claimed { nu::I_A_FIXED.to_vec() } else { Vec::new() },
        }),
        Exact::Undefined(reason) if reason == nu::OFF_LATTICE => Ok(NuObservation::OffLattice),
        Exact::Undefined(reason) => Err(Missing::Undefined { row: "J12", reason }),
        Exact::Partial { .. } => Err(Missing::Malformed { row: "J12", field: "nu" }),
    }
}

/// J12's predicted ν after the caller's signed multiplicities, one per catalogue row in ID order (JI.13): ν of the
/// observation plus [`Catalogue::predict`], each coordinate modulo its own modulus. It is undefined off the lattice, as
/// ν is, and refused as ν is when a fixed coordinate is nonzero. It solves, suggests and filters nothing.
pub fn predicted(
    observation: &NuObservation,
    catalogue: &Catalogue,
    multiplicities: &[i64],
) -> Result<Partial<Vec<i64>>, Error> {
    Ok(match crosswalk::nu(observation)? {
        Partial::Total(value) => {
            if value.len() != catalogue.moduli().len() {
                return Err(Error::invalid("the ν observation and the catalogue have different widths"));
            }
            let delta = catalogue.predict(multiplicities);
            let sums = value.iter().zip(delta).zip(catalogue.moduli());
            Partial::Total(sums.map(|((&v, d), &m)| (v + d).rem_euclid(m)).collect())
        }
        other => other,
    })
}

// --------------------------------------------------------------------------------------- live observations (P7-02)

/// The form version of [`LiveObservation`].
pub const LIVE_FORM: &str = "magic600-jumble-observation/1";

/// Whether `seam_facts(Scope::All, Rows::None)` completed or stopped under its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStatus {
    Complete,
    CutOff,
}

/// Complete seam totals from `seam_facts(Scope::All, Rows::None)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeamTotals {
    pub total_n: u64,
    pub on_grip: u64,
    pub off_grip: u64,
    pub aligned: u64,
}

/// Seam-facts summary: `totals` is `Some` only when `status == ReadStatus::Complete`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeamSummary {
    pub status: ReadStatus,
    pub processed: u64,
    pub cells: u64,
    pub domains: u64,
    pub chunks: u64,
    pub totals: Option<SeamTotals>,
}

/// Named cap's exact reading, present only when the caller supplied a cap (`0..600`); never defaulted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedCapSummary {
    pub cap: u32,
    pub status: String,
    pub blocked: Option<bool>,
    pub rim: Option<RimCounts>,
    pub on_cap: Option<u64>,
    pub off_cap: Option<u64>,
    pub undefined: Option<String>,
}

/// Per-pose style row in engine pose-index order (`0..state.poses().len()`), identity at index 0 included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoseStyleRow {
    pub kidx: Option<u16>,
    pub domain: u32,
    pub heights: [i64; 2],
    pub branches: [i64; 2],
    pub count: u64,
    pub height_step: u8,
    pub contact_class: Option<u8>,
}

impl PoseStyleRow {
    pub fn on_lattice(&self) -> bool {
        self.kidx.is_some()
    }
}

/// Domain contact graph and DSatur contact classes (ADR-D02.21), indexed into [`LiveObservation::domains`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactSummary {
    pub edges: Vec<Contact>,
    pub classes: Vec<u8>,
    pub class_count: u8,
    pub overflow: u32,
    pub seam_faces: u64,
    pub planes: u64,
    pub tests: u64,
}

/// One compact, canonical observation payload of a live `c600_jumble::state::State` (P7-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveObservation {
    pub form: String,
    pub identity: IdentityBlock,
    pub state_digest: String,
    pub pose_ids_digest: String,
    pub pose_lattice_digest: String,
    pub named_cap: Option<u32>,
    pub complete: bool,
    pub on_lattice: bool,
    pub off_lattice: u64,
    pub heights: HeightCounts,
    pub max_left_height: i64,
    pub phi: i64,
    pub seams: SeamSummary,
    pub named_cap_summary: Option<NamedCapSummary>,
    pub caps: Vec<CapRim>,
    pub rim_complete: bool,
    pub uncertain_caps: u64,
    pub grip_n: Partial<i64>,
    pub lattice_key: String,
    pub domains: Vec<String>,
    pub lattice_domain: u32,
    pub poses: Vec<PoseStyleRow>,
    pub pose_ids: Vec<u32>,
    pub contacts: Option<ContactSummary>,
}

fn nonneg(answer: &Value, name: &'static str) -> Result<u64, Missing> {
    u64::try_from(int(answer, "J07", name)?).map_err(|_| Missing::Malformed { row: "J07", field: name })
}

fn bool_field(answer: &Value, name: &'static str) -> Result<bool, Missing> {
    match field(answer, "J07", name)? {
        Value::Bool(b) => Ok(*b),
        _ => Err(Missing::Malformed { row: "J07", field: name }),
    }
}

/// J07's answer to a read that ended without one: a cancelled read is incomplete, a failed one is the engine's error.
fn halted(halt: Halt) -> Missing {
    match halt {
        Halt::Cancelled => Missing::Incomplete { row: "J07", status: "cancelled".to_owned() },
        Halt::Failed(error) => Missing::Engine(error),
    }
}

fn read_rim_summary(
    engine: &Engine,
    state: &mut State,
    input: &str,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<(Vec<CapRim>, bool, u64, Partial<i64>), Missing> {
    const ROW: &str = "J07";
    let summary = cuts::rim_summary_until(engine, state, None, eval_budget, cancel).map_err(halted)?;
    completed(&summary, ROW, "ok")?;
    if text(&summary, ROW, "digest")? != input {
        return Err(Missing::Malformed { row: ROW, field: "digest" });
    }
    let mut caps = Vec::with_capacity(POLES);
    for row in array(&summary, ROW, "rows")? {
        let status = text(row, ROW, "status")?.to_owned();
        let blocked = match field(row, ROW, "blocked")? {
            Value::Null => None,
            Value::Bool(b) => Some(*b),
            _ => return Err(Missing::Malformed { row: ROW, field: "blocked" }),
        };
        let rim = match opt_int(row, ROW, "N_c")? {
            None => None,
            Some(n) => Some(RimCounts {
                n,
                inside: int(row, ROW, "In_c")?,
                outside: int(row, ROW, "Out_c")?,
                aligned: int(row, ROW, "A_c")?,
                floor: int(row, ROW, "F_c")?,
                at_floor: bool_field(row, "at_floor")?,
            }),
        };
        let ok = match status.as_str() {
            "admissible" => blocked == Some(false) && rim.is_some(),
            "blocked" => blocked == Some(true) && rim.is_none(),
            "uncertain" => blocked.is_none() && rim.is_none(),
            _ => false,
        };
        if !ok {
            return Err(Missing::Malformed { row: ROW, field: "status" });
        }
        caps.push(CapRim {
            cap: id(field(row, ROW, "cap")?, ROW, "cap", POLES)?,
            status,
            blocked,
            rim,
            undefined: opt_text(row, ROW, "undefined")?,
        });
    }
    if caps.len() != POLES || caps.iter().zip(0u32..).any(|(cap, c)| cap.cap != c) {
        return Err(Missing::Malformed { row: ROW, field: "rows" });
    }
    let grip_n = match (opt_int(&summary, ROW, "grip_n")?, opt_text(&summary, ROW, "grip_n_undefined")?) {
        (Some(n), None) => Partial::Total(n),
        (None, Some(reason)) => Partial::Undefined(reason),
        _ => return Err(Missing::Malformed { row: ROW, field: "grip_n" }),
    };
    Ok((caps, bool_field(&summary, "complete")?, nonneg(&summary, "uncertain_caps")?, grip_n))
}

/// Parses `seam_facts(Scope::All, Rows::None)`. Returns `Ok(None)` when the batch was cancelled.
fn parse_seams(facts: &Value) -> Result<Option<SeamSummary>, Missing> {
    const ROW: &str = "J07";
    if text(facts, ROW, "scope")? != "all" {
        return Err(Missing::Malformed { row: ROW, field: "scope" });
    }
    if bool_field(facts, "cancelled")? {
        return Ok(None);
    }
    let (complete, cut_off) = (bool_field(facts, "complete")?, bool_field(facts, "cut_off")?);
    let processed = match array(facts, ROW, "coverage")? {
        [s, e] if s.as_i64() == Some(0) => {
            e.as_i64().and_then(|v| u64::try_from(v).ok()).ok_or(Missing::Malformed { row: ROW, field: "coverage" })?
        }
        _ => return Err(Missing::Malformed { row: ROW, field: "coverage" }),
    };
    let (status, totals) = match (complete, cut_off, field(facts, ROW, "totals")?) {
        (true, false, obj @ Value::Object(_)) => {
            let (total_n, on_grip, off_grip, aligned) = (
                nonneg(obj, "total_N")?,
                nonneg(obj, "on_grip_mismatches")?,
                nonneg(obj, "off_grip_mismatches")?,
                nonneg(obj, "aligned")?,
            );
            if on_grip.checked_add(off_grip) != Some(total_n) {
                return Err(Missing::Malformed { row: ROW, field: "totals" });
            }
            (ReadStatus::Complete, Some(SeamTotals { total_n, on_grip, off_grip, aligned }))
        }
        (false, true, Value::Null) => (ReadStatus::CutOff, None),
        _ => return Err(Missing::Malformed { row: ROW, field: "totals" }),
    };
    Ok(Some(SeamSummary {
        status,
        processed,
        cells: nonneg(facts, "cells")?,
        domains: nonneg(facts, "domains")?,
        chunks: nonneg(facts, "chunks")?,
        totals,
    }))
}

fn read_heights(h: &Value) -> Result<(HeightCounts, u64, i64, i64, String), Missing> {
    const ROW: &str = "J07";
    let counts_val = field(h, ROW, "height_counts")?;
    let counts = counts_val.as_object().ok_or(Missing::Malformed { row: ROW, field: "height_counts" })?;
    let mut bins = Vec::with_capacity(counts.len());
    for (k, v) in counts.iter().filter(|(k, _)| k.as_str() != "max_above_6") {
        bins.push((k.clone(), v.as_i64().ok_or(Missing::Malformed { row: ROW, field: "height_counts" })?));
    }
    let heights = HeightCounts { bins, max_above_6: opt_int(counts_val, ROW, "max_above_6")? };
    if heights.max_above_6.is_some() != (heights.bin("n_above_6") > 0) {
        return Err(Missing::Malformed { row: ROW, field: "max_above_6" });
    }
    Ok((
        heights,
        nonneg(h, "off")?,
        int(h, ROW, "phi")?,
        int(h, ROW, "max_left_height")?,
        text(h, ROW, "lattice_key")?.to_owned(),
    ))
}

fn height_step(h: i64) -> u8 {
    match h {
        ..=0 => 0,
        1..=2 => 1,
        3..=4 => 2,
        5..=6 => 3,
        _ => 4,
    }
}

fn opt_string(value: &Option<String>) -> Value {
    value.clone().map_or(Value::Null, Value::String)
}

fn rim_json(rim: Option<RimCounts>) -> Value {
    rim.map_or(Value::Null, |r| {
        json::object([
            ("n", Value::Int(r.n)),
            ("inside", Value::Int(r.inside)),
            ("outside", Value::Int(r.outside)),
            ("aligned", Value::Int(r.aligned)),
            ("floor", Value::Int(r.floor)),
            ("at_floor", Value::Bool(r.at_floor)),
        ])
    })
}

impl NamedCapSummary {
    /// The metadata's `named_cap_summary` ([`LiveObservation::canonical_metadata`]).
    pub fn to_json(&self) -> Value {
        let count = |v: Option<u64>| v.map_or(Value::Null, |n| Value::Int(n as i64));
        json::object([
            ("cap", Value::Int(i64::from(self.cap))),
            ("status", Value::String(self.status.clone())),
            ("blocked", self.blocked.map_or(Value::Null, Value::Bool)),
            ("rim", rim_json(self.rim)),
            ("on_cap", count(self.on_cap)),
            ("off_cap", count(self.off_cap)),
            ("undefined", opt_string(&self.undefined)),
        ])
    }
}

/// The exact reading of `cap` from the rims and the seam totals of its state: it needs no other read, so naming another
/// cap leaves everything else as it is.
fn named_cap_summary(caps: &[CapRim], seams: &SeamSummary, cap: u32) -> Result<NamedCapSummary, Missing> {
    const BAD: Missing = Missing::Malformed { row: "J07", field: "N_c" };
    let row = caps.get(cap as usize).ok_or(Missing::NoSuchCap { cap })?;
    let on_cap = row.rim.map(|r| u64::try_from(r.n).map_err(|_| BAD)).transpose()?;
    let off_cap = match (on_cap, seams.totals) {
        (Some(on), Some(t)) => Some(t.total_n.checked_sub(on).ok_or(BAD)?),
        _ => None,
    };
    Ok(NamedCapSummary {
        cap,
        status: row.status.clone(),
        blocked: row.blocked,
        rim: row.rim,
        on_cap,
        off_cap,
        undefined: row.undefined.clone(),
    })
}

impl LiveObservation {
    /// The exact reading of `cap` on this observation's state, as [`live_observation`] gives it when `cap` is named.
    pub fn named(&self, cap: u32) -> Result<NamedCapSummary, Missing> {
        named_cap_summary(&self.caps, &self.seams, cap)
    }

    /// Canonical JSON metadata (`pose_ids` carried by digest and encoding, matching `canonical.rs`). A cap whose status
    /// is `uncertain` is pending: the exact arithmetic did not decide it under its budget, and its counts are null.
    /// `contacts.use` is `display`: its edges, and so its classes, come from binary64 with the relative tolerance
    /// `contacts.tolerance`, and decide nothing exact.
    pub fn canonical_metadata(&self) -> Value {
        let s = |v: &str| Value::String(v.to_owned());
        let opt_s = opt_string;
        let rim = rim_json;
        let (grip_n, grip_n_undef) = match &self.grip_n {
            Partial::Total(n) => (Value::Int(*n), Value::Null),
            Partial::Undefined(r) => (Value::Null, s(r)),
            Partial::Partial { .. } => (Value::Null, s("partial")),
        };
        json::object([
            ("form", s(&self.form)),
            (
                "identity",
                json::object([
                    ("puzzle", s(if self.identity.puzzle == Puzzle::Full { "full" } else { "jumbling" })),
                    ("model_id", s(&self.identity.model_id)),
                    ("menu_id", opt_s(&self.identity.menu_id)),
                    ("menu_order", opt_s(&self.identity.menu_order)),
                    ("contract_rev", opt_s(&self.identity.contract_rev)),
                ]),
            ),
            ("state_digest", s(&self.state_digest)),
            ("pose_ids_digest", s(&self.pose_ids_digest)),
            ("pose_ids_encoding", s("u32le")),
            ("pose_ids_count", Value::Int(self.pose_ids.len() as i64)),
            ("pose_lattice_digest", s(&self.pose_lattice_digest)),
            ("named_cap", self.named_cap.map_or(Value::Null, |c| Value::Int(i64::from(c)))),
            ("complete", Value::Bool(self.complete)),
            ("on_lattice", Value::Bool(self.on_lattice)),
            ("off_lattice", Value::Int(self.off_lattice as i64)),
            ("heights", self.heights.metadata(self.max_left_height, self.phi)),
            (
                "seams",
                json::object([
                    ("status", s(if self.seams.status == ReadStatus::Complete { "complete" } else { "cut_off" })),
                    ("processed", Value::Int(self.seams.processed as i64)),
                    ("cells", Value::Int(self.seams.cells as i64)),
                    ("domains", Value::Int(self.seams.domains as i64)),
                    ("chunks", Value::Int(self.seams.chunks as i64)),
                    (
                        "totals",
                        self.seams.totals.map_or(Value::Null, |t| {
                            json::object([
                                ("total_n", Value::Int(t.total_n as i64)),
                                ("on_grip", Value::Int(t.on_grip as i64)),
                                ("off_grip", Value::Int(t.off_grip as i64)),
                                ("aligned", Value::Int(t.aligned as i64)),
                            ])
                        }),
                    ),
                ]),
            ),
            ("named_cap_summary", self.named_cap_summary.as_ref().map_or(Value::Null, NamedCapSummary::to_json)),
            ("rim_complete", Value::Bool(self.rim_complete)),
            ("uncertain_caps", Value::Int(self.uncertain_caps as i64)),
            ("grip_n", grip_n),
            ("grip_n_undefined", grip_n_undef),
            (
                "caps",
                Value::Array(
                    self.caps
                        .iter()
                        .map(|c| {
                            json::object([
                                ("cap", Value::Int(i64::from(c.cap))),
                                ("status", s(&c.status)),
                                ("blocked", c.blocked.map_or(Value::Null, Value::Bool)),
                                ("rim", rim(c.rim)),
                                ("undefined", opt_s(&c.undefined)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("lattice_key", s(&self.lattice_key)),
            ("domains", Value::Array(self.domains.iter().map(|d| s(d)).collect())),
            ("lattice_domain", Value::Int(i64::from(self.lattice_domain))),
            (
                "poses",
                Value::Array(
                    self.poses
                        .iter()
                        .map(|r| {
                            json::object([
                                ("k", r.kidx.map_or(Value::Null, |k| Value::Int(i64::from(k)))),
                                ("domain", Value::Int(i64::from(r.domain))),
                                ("heights", Value::Array(vec![Value::Int(r.heights[0]), Value::Int(r.heights[1])])),
                                ("branches", Value::Array(vec![Value::Int(r.branches[0]), Value::Int(r.branches[1])])),
                                ("count", Value::Int(r.count as i64)),
                                ("height_step", Value::Int(i64::from(r.height_step))),
                                ("contact_class", r.contact_class.map_or(Value::Null, |c| Value::Int(i64::from(c)))),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "contacts",
                self.contacts.as_ref().map_or(Value::Null, |c| {
                    json::object([
                        (
                            "edges",
                            Value::Array(
                                c.edges
                                    .iter()
                                    .map(|e| {
                                        Value::Array(vec![
                                            Value::Int(i64::from(e.a)),
                                            Value::Int(i64::from(e.b)),
                                            Value::Bool(e.on_grip),
                                            Value::Bool(e.off_grip),
                                        ])
                                    })
                                    .collect(),
                            ),
                        ),
                        ("classes", Value::Array(c.classes.iter().map(|&x| Value::Int(i64::from(x))).collect())),
                        ("class_count", Value::Int(i64::from(c.class_count))),
                        ("overflow", Value::Int(i64::from(c.overflow))),
                        ("seam_faces", Value::Int(c.seam_faces as i64)),
                        ("planes", Value::Int(c.planes as i64)),
                        ("tests", Value::Int(c.tests as i64)),
                        ("use", s("display")),
                        ("arithmetic", s("binary64")),
                        ("tolerance", s(&format!("{:e}", contacts::TOLERANCE))),
                    ])
                }),
            ),
        ])
    }

    /// Compact canonical payload bytes: `u32le` metadata length, canonical metadata UTF-8, and `NP` `u32le` pose IDs.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let meta = self.canonical_metadata().canonical();
        let mut out = Vec::with_capacity(4 + meta.len() + self.pose_ids.len() * 4);
        out.extend_from_slice(&(meta.len() as u32).to_le_bytes());
        out.extend_from_slice(meta.as_bytes());
        for &pid in &self.pose_ids {
            out.extend_from_slice(&pid.to_le_bytes());
        }
        out
    }

    pub fn byte_len(&self) -> u64 {
        self.canonical_bytes().len() as u64
    }
    pub fn digest(&self) -> String {
        sha256_hex(&self.canonical_bytes())
    }
}

/// Exact live observation payload of `state` (P7-02): lattice flag, heights with `n_above_6`/`max_above_6`,
/// `seam_facts(Scope::All, Rows::None)` totals (with on-grip/off-grip and optional named-cap parts), `rim_summary`
/// across all 600 caps, `contact_graph`, and per-piece pose indices with engine-ordered pose styles (identity included).
/// Bounds are checked before allocating; a cancelled seam batch stops early and returns [`Missing::Incomplete`].
pub fn live_observation(
    engine: &Engine,
    state: &mut State,
    named_cap: Option<u32>,
    batch: &Batch,
    eval_budget: Option<u64>,
) -> Result<LiveObservation, Missing> {
    live_observation_until(engine, state, named_cap, batch, eval_budget, Cancel::NEVER)
}

/// [`live_observation`], which `cancel` ends between two items of any of its parts: it then answers
/// [`Missing::Incomplete`] with the status `cancelled` and no part.
pub fn live_observation_until(
    engine: &Engine,
    state: &mut State,
    named_cap: Option<u32>,
    batch: &Batch,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<LiveObservation, Missing> {
    live_observation_parts(engine, state, named_cap, batch, eval_budget, cancel, 1, |_| {})
}

/// Offers only the global height and domain totals before the expensive reads. The caller must still
/// check the key and cancellation when adopting either part. The worker limit includes the calling thread.
#[allow(clippy::too_many_arguments)]
pub fn live_observation_parts(
    engine: &Engine,
    state: &mut State,
    named_cap: Option<u32>,
    batch: &Batch,
    eval_budget: Option<u64>,
    cancel: Cancel,
    workers: usize,
    early: impl FnOnce(Value),
) -> Result<LiveObservation, Missing> {
    #[cfg(test)]
    let mut lap = std::time::Instant::now();
    macro_rules! timed {
        ($what:literal) => {
            #[cfg(test)]
            {
                eprintln!("{} {:?}", $what, lap.elapsed());
                lap = std::time::Instant::now();
            }
        };
    }
    const ROW: &str = "J07";
    if let Some(cap) = named_cap.filter(|&c| (c as usize) >= POLES) {
        return Err(Missing::NoSuchCap { cap });
    }
    if batch.chunk == 0 {
        return Err(Missing::Malformed { row: ROW, field: "chunk" });
    }
    let state_digest = state.digest(engine);
    timed!("digest");
    let (totals, domain_count) = observe::height_totals_until(engine, state, workers, cancel).map_err(halted)?;
    let (heights, off_lattice, phi, max_left_height, lattice_key) = read_heights(&totals)?;
    if off_lattice != state.off_lattice_count() as u64 {
        return Err(Missing::Malformed { row: ROW, field: "off" });
    }
    early(json::object([
        ("state_digest", Value::String(state_digest.clone())),
        ("off_lattice", Value::Int(off_lattice as i64)),
        ("heights", heights.metadata(max_left_height, phi)),
        ("domains", Value::Int(domain_count as i64)),
    ]));
    timed!("read_heights");
    cancel.check().map_err(halted)?;
    let pose_count = state.poses().len();
    if state.pose_ids().len() != NP
        || pose_count == 0
        || state.poses()[0] != Pose::K(0)
        || state.pose_ids().iter().any(|&pid| (pid as usize) >= pose_count)
    {
        return Err(Missing::Malformed { row: ROW, field: "pose_ids" });
    }
    timed!("validation");
    let facts =
        observe::seam_facts_until(engine, state, Scope::All, batch, Rows::None, eval_budget, cancel).map_err(halted)?;
    timed!("seam_facts_until");
    let Some(seams) = parse_seams(&facts)? else {
        return Err(Missing::Incomplete { row: ROW, status: "cancelled".to_owned() });
    };
    let (caps, rim_complete, uncertain_caps, grip_n) =
        read_rim_summary(engine, state, &state_digest, eval_budget, cancel)?;
    timed!("read_rim_summary");
    let named_cap_summary = named_cap.map(|cap| named_cap_summary(&caps, &seams, cap)).transpose()?;
    let (rows_key, raw_rows) = observe::pose_rows(engine, state).map_err(Missing::Engine)?;
    timed!("pose_rows");
    if rows_key != lattice_key || raw_rows.len() != pose_count || raw_rows[0].kidx != Some(0) {
        return Err(Missing::Malformed { row: ROW, field: "poses" });
    }
    let mut domains: Vec<String> = raw_rows.iter().map(|r| r.domain.clone()).collect();
    domains.sort_unstable();
    domains.dedup();
    if domains.len() != domain_count {
        return Err(Missing::Malformed { row: ROW, field: "domains" });
    }
    let lattice_domain =
        domains.binary_search(&lattice_key).map_err(|_| Missing::Malformed { row: ROW, field: "lattice_key" })? as u32;
    let contacts = if seams.status == ReadStatus::Complete {
        timed!("domains");
        let graph = contacts::contact_graph_until(engine, state, cancel).map_err(halted)?;
        timed!("contact_graph_until");
        let idx: Vec<u32> = graph
            .keys
            .iter()
            .map(|k| {
                domains
                    .binary_search(k)
                    .map(|i| i as u32)
                    .map_err(|_| Missing::Malformed { row: ROW, field: "domains" })
            })
            .collect::<Result<_, _>>()?;
        let mut edges: Vec<Contact> = graph
            .edges
            .into_iter()
            .map(|e| {
                let (a, b) = (
                    *idx.get(e.a as usize).ok_or(Missing::Malformed { row: ROW, field: "edges" })?,
                    *idx.get(e.b as usize).ok_or(Missing::Malformed { row: ROW, field: "edges" })?,
                );
                Ok(Contact { a: a.min(b), b: a.max(b), on_grip: e.on_grip, off_grip: e.off_grip })
            })
            .collect::<Result<_, Missing>>()?;
        edges.sort_by_key(|e| (e.a, e.b));
        let classes =
            contacts::contact_classes(domains.len(), Some(lattice_domain as usize), &edges).map_err(Missing::Engine)?;
        let used = classes.iter().fold(0u8, |m, &c| if (1..=6).contains(&c) { m | (1 << (c - 1)) } else { m });
        let overflow = classes.iter().filter(|&&c| c == 7).count() as u32;
        Some(ContactSummary {
            edges,
            classes,
            class_count: used.count_ones() as u8,
            overflow,
            seam_faces: graph.seam_faces,
            planes: graph.planes,
            tests: graph.tests,
        })
    } else {
        None
    };
    let mut poses = Vec::with_capacity(raw_rows.len());
    for row in raw_rows {
        let domain =
            domains.binary_search(&row.domain).map_err(|_| Missing::Malformed { row: ROW, field: "domains" })? as u32;
        let count = u64::try_from(row.count).map_err(|_| Missing::Malformed { row: ROW, field: "count" })?;
        poses.push(PoseStyleRow {
            kidx: row.kidx,
            domain,
            heights: row.heights,
            branches: row.branches,
            count,
            height_step: height_step(row.heights[0]),
            contact_class: contacts.as_ref().map(|c| c.classes[domain as usize]),
        });
    }
    let pose_ids = state.pose_ids().to_vec();
    let mut raw_ids = Vec::with_capacity(NP * 4);
    for &pid in &pose_ids {
        raw_ids.extend_from_slice(&pid.to_le_bytes());
    }
    let complete = seams.status == ReadStatus::Complete && rim_complete && contacts.is_some();
    #[cfg(test)]
    eprintln!("assembly {:?}", lap.elapsed());
    Ok(LiveObservation {
        form: LIVE_FORM.to_owned(),
        identity: engine.identity(state.menu()),
        state_digest,
        pose_ids_digest: sha256_hex(&raw_ids),
        pose_lattice_digest: state.lattice_digest(),
        named_cap,
        complete,
        on_lattice: off_lattice == 0,
        off_lattice,
        heights,
        max_left_height,
        phi,
        seams,
        named_cap_summary,
        caps,
        rim_complete,
        uncertain_caps,
        grip_n,
        lattice_key,
        domains,
        lattice_domain,
        poses,
        pose_ids,
        contacts,
    })
}

#[test]
#[ignore = "release measurement, once per process for cold pose facts"]
fn time_mixed_observation() {
    use c600_jumble::{levels::primitive, q5::identity4, state::Status, twist::Menu};
    use std::{path::Path, sync::Arc, time::Instant};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let engine = Engine::load(&root.join("assets")).unwrap();
    let source = std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let menu = Arc::new(Menu::from_record(&engine, json::parse(&source).unwrap().get("menu").unwrap()).unwrap());
    let mut state = State::new(Some(menu.clone()));
    // Replay c600-command's c600-jumble-scramble-10000-1 draws (seed 7). Display has no command dependency.
    let mut seed = 7u64;
    let mut below = |n: u64| loop {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        if z >= n.wrapping_neg() % n {
            break z % n;
        }
    };
    let items: Vec<_> = (0..menu.items.len()).filter(|&i| menu.items[i].1 != identity4()).collect();
    let mut last = 0;
    for step in 0..11_000 {
        loop {
            let twist = if step < 10_000 {
                let m = 1 + below(1_200) as i64;
                if m == last {
                    continue;
                }
                last = m;
                primitive(&engine, if m % 2 == 0 && below(2) == 1 { -m } else { m }).unwrap()
            } else {
                menu.item_at(&engine, below(600) as usize, items[below(items.len() as u64) as usize]).unwrap()
            };
            if state.apply(&engine, &twist, None, &[]).unwrap().status == Status::Admissible {
                break;
            }
            assert!(step >= 10_000);
        }
    }
    let batch = Batch { chunk: 4096, budget: None, cancel_after: None };
    eprintln!("state {} off {} frames {}", state.digest(&engine), state.off_lattice_count(), state.coset_count());
    eprintln!("available processors {:?}", std::thread::available_parallelism());
    let start = Instant::now();
    let live = live_observation_parts(&engine, &mut state, None, &batch, None, Cancel::NEVER, usize::MAX, |early| {
        eprintln!("early {:?} {}", start.elapsed(), early.canonical());
    })
    .unwrap();
    eprintln!("whole {:?} poses {} domains {}", start.elapsed(), live.poses.len(), live.domains.len());
    assert!(live.complete);
    assert_eq!(sha256_hex(&live.canonical_bytes()), "0ec17c5cb60e0fc30f112b3679f56be47cc6d260a86689f02c7311def9eb542e");
}
