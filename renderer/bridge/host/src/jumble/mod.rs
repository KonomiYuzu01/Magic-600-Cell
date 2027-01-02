//! Live detailed observations of the open jumbled solve on a single worker thread (K2 Part 2).
//!
//! Exposes `straddlers`, `covers`, `nu`, `seat_checks`, and `exit_pieces` through [`m6h_jumble_observe`].
//! Every answer names the solve, head, and cap; at most one worker runs at a time; no frame call waits.
//! The two questions of the gauges, `after` and `trend`, have one more worker of their own ([`after`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::Revision;
use c600_jumble::levels::Derived;
use c600_jumble::model::POLES;
use c600_jumble::state::{Cancel, Halt};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use self::after::Gauges;
use crate::results::RESULTS_VERSION;
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

mod after;
mod compute;

pub(crate) use compute::one_seat;

/// Maximum rows returned in one page of a paged observation.
pub const MAX_PAGE_ROWS: usize = 1000;
/// Maximum canonical JSON bytes for one page of rows (512 KiB).
pub const MAX_PAGE_BYTES: usize = 512 * 1024;
/// Maximum corrections allowed in one correction-set check request.
pub const MAX_CORRECTION_SET: usize = 256;
const KEPT: usize = 4;

/// Test hook called on the worker thread at look 0 (before starting) and before each cancel check.
pub type Probe = Arc<dyn Fn(&str, &str, u64, &AtomicBool) -> Result<(), String> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QueryKind { Straddlers, Covers, Nu, SeatChecks, ExitPieces, After, Trend }

impl QueryKind {
    fn parse(name: &str) -> Option<QueryKind> {
        match name {
            "straddlers" => Some(Self::Straddlers),
            "covers" => Some(Self::Covers),
            "nu" => Some(Self::Nu),
            "seat_checks" => Some(Self::SeatChecks),
            "exit_pieces" => Some(Self::ExitPieces),
            "after" => Some(Self::After),
            "trend" => Some(Self::Trend),
            _ => None,
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Straddlers => "straddlers",
            Self::Covers => "covers",
            Self::Nu => "nu",
            Self::SeatChecks => "seat_checks",
            Self::ExitPieces => "exit_pieces",
            Self::After => "after",
            Self::Trend => "trend",
        }
    }
    /// Whether the gauges ask it, and so their own worker answers it.
    fn of_gauges(self) -> bool { matches!(self, Self::After | Self::Trend) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HeadKey { opening: String, session: String, epoch: u64, digest: String, menu: String }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QueryKey {
    pub(super) kind: QueryKind,
    pub(super) cap: Option<u32>,
    pub(super) seat: Option<u8>,
    pub(super) corrections: Vec<(u32, i64)>,
    pub(super) budget: Option<u64>,
    /// The word of an `after`.
    pub(super) letters: Vec<Value>,
    /// The journal's event whose trend is asked for: one state may stand at two places of a journal.
    pub(super) event: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WorkKey { head: HeadKey, query: QueryKey }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Page { limit: usize, after: Option<u64> }

struct ParsedRequest { query: QueryKey, page: Page, cancel: bool }

struct Present { key: HeadKey, jumble: bool, protection: u64, at: u64, event: Option<String> }

pub(super) enum Payload {
    Straddlers { cap: u32, blocked: bool, counts: Value, exact_evaluations: u64, rows: Vec<(u32, String)> },
    Covers { domain: Value, parameters: Value, rows: Vec<(u32, String)> },
    Nu { value: Value },
    SeatChecks { value: Value },
    ExitPieces { allowed: bool, reason: Option<String>, detail: Option<String>, fact: Option<Value>, checkpoint: Option<Value>, pieces: Vec<u32> },
    After(after::Numbers),
    /// Every step of the trend is known; the pages are read from the gauges' own memory.
    Trend,
}

pub(super) enum Outcome {
    Complete(Payload),
    CutOff(Value),
    Refused { code: String, message: String },
    Failed(String),
}

struct Run { key: WorkKey, cancel: Arc<AtomicBool>, thread: Option<JoinHandle<Option<Outcome>>> }

impl Run {
    fn start(key: WorkKey, exact: Arc<Exact>, derived: Derived, given: after::Given, probe: Option<Probe>) -> std::io::Result<Run> {
        let cancel = Arc::new(AtomicBool::new(false));
        let (flag, digest, query) = (Arc::clone(&cancel), key.head.digest.clone(), key.query.clone());
        let kind_name = query.kind.name();
        let job = move || {
            let probed = |look| probe.as_ref().map_or(Ok(()), |p| p(&digest, kind_name, look, &flag));
            if let Err(err) = probed(0) { return Some(Outcome::Failed(err)); }
            if flag.load(Ordering::Relaxed) { return None; }
            let looks = Cell::new(0u64);
            let stopped = || {
                looks.set(looks.get() + 1);
                let _ = probed(looks.get());
                flag.load(Ordering::Relaxed)
            };
            let run = || compute::run_query(&exact, &derived, &query, given, Cancel(Some(&stopped)));
            match catch_unwind(AssertUnwindSafe(run)) {
                Ok(Ok(outcome)) => (!flag.load(Ordering::Relaxed)).then_some(outcome),
                Ok(Err(Halt::Cancelled)) => None,
                Ok(Err(Halt::Failed(err))) => Some(Outcome::Failed(err)),
                Err(panic) => {
                    let msg = panic.downcast_ref::<String>().map(String::as_str).or(panic.downcast_ref::<&str>().copied());
                    Some(Outcome::Failed(format!("the observation panicked: {}", msg.unwrap_or("no words"))))
                }
            }
        };
        let thread = std::thread::Builder::new().name("c600-shell-jumble-obs".to_owned()).spawn(job)?;
        Ok(Run { key, cancel, thread: Some(thread) })
    }

    fn ended(&self) -> bool { self.thread.as_ref().is_none_or(JoinHandle::is_finished) }
    fn take(&mut self) -> Option<Outcome> {
        self.thread.take()?.join().unwrap_or_else(|_| Some(Outcome::Failed("the observation thread panicked".to_owned())))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() { let _ = thread.join(); }
    }
}

#[derive(Default)]
pub struct Jumble {
    #[doc(hidden)]
    pub probe: Option<Probe>,
    present: Option<Present>,
    active: Option<QueryKey>,
    run: Option<Run>,
    kept: VecDeque<(WorkKey, Outcome)>,
    /// How many of the ν values were not 0 at a head, and how many after the newest set whose check was handed out there.
    after_set: Option<(HeadKey, usize, usize)>,
    counter: u64,
    gauges: Gauges,
}

impl Jumble {
    pub(crate) fn stands(&mut self, opening: &str, menu: &str, now: &Revision, at: u64) {
        let key = HeadKey {
            opening: opening.to_owned(), session: now.session.clone(), epoch: now.epoch,
            digest: now.digest.clone(), menu: menu.to_owned(),
        };
        if self.present.as_ref().is_some_and(|p| p.key.opening != key.opening) { self.gauges = Gauges::default(); }
        self.present = Some(Present { key, jumble: now.mode == JUMBLE_ON_MODE, protection: now.protection, at, event: Some(now.head.clone()) });
        self.land();
    }

    fn want_key(&self) -> Option<WorkKey> {
        let present = self.present.as_ref().filter(|p| p.jumble)?;
        Some(WorkKey { head: present.key.clone(), query: self.active.as_ref()?.clone() })
    }

    fn kept_get(&mut self, key: &WorkKey) -> Option<&Outcome> {
        let pos = self.kept.iter().position(|(k, _)| k == key)?;
        let entry = self.kept.remove(pos)?;
        self.kept.push_back(entry);
        self.kept.back().map(|(_, out)| out)
    }

    fn keep(&mut self, key: WorkKey, outcome: Outcome) {
        self.kept.retain(|(k, _)| k != &key);
        self.kept.push_back((key, outcome));
        while self.kept.len() > KEPT { self.kept.pop_front(); }
    }

    /// The ν values that are not 0 at the present head, and after the newest set whose check was handed out there, be it
    /// computed then or kept from before: how many of each.
    pub(crate) fn nonzero_after_set(&self) -> Option<(usize, usize)> {
        let (_, now, then) = self.after_set.as_ref().filter(|(of, ..)| Some(of) == self.present.as_ref().map(|p| &p.key))?;
        Some((*now, *then))
    }

    fn land(&mut self) {
        self.gauges.land(self.present.as_ref());
        let want = self.want_key();
        let Some(run) = &mut self.run else { return };
        let matches = want.as_ref() == Some(&run.key);
        if !matches { run.cancel.store(true, Ordering::Relaxed); }
        if run.ended() {
            let of = run.key.clone();
            let outcome = run.take().filter(|_| matches);
            self.run = None;
            if let Some(outcome) = outcome { self.keep(of, outcome); }
        }
    }
}

/// How many of the ν values are not 0 at the head, and after the set that was checked, where both are defined.
fn nonzero(payload: &Payload) -> Option<(usize, usize)> {
    let Payload::Nu { value } = payload else { return None };
    let count = |part: &str| Some(value.get(part)?.get("nonzero")?.as_array()?.len());
    count("nu").zip(count("check"))
}

fn invalid(msg: &str) -> Failure { (M6H_E_INVALID_ARGUMENT, format!("the observation request {msg}")) }

fn parse_cap(v: Option<&Value>, required: bool) -> Result<Option<u32>, Failure> {
    match v {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::Int(n)) if (0..POLES as i64).contains(n) => Ok(Some(*n as u32)),
        _ => Err(invalid("needs a cap in 0..599")),
    }
}

fn parse_opt_u64(v: Option<&Value>, name: &str) -> Result<Option<u64>, Failure> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(n)) if *n >= 0 => Ok(Some(*n as u64)),
        _ => Err(invalid(&format!("needs a non-negative integer for `{name}`"))),
    }
}

fn parse_limit(v: Option<&Value>, default: usize, max: usize) -> Result<usize, Failure> {
    match v {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Int(n)) if *n >= 1 && (*n as usize) <= max => Ok(*n as usize),
        _ => Err(invalid(&format!("needs `limit` in 1..={max}"))),
    }
}

fn parse_request(raw: &str) -> Result<ParsedRequest, Failure> {
    let doc = json::parse(raw.as_bytes()).map_err(|_| invalid("is not JSON"))?;
    let fields = doc.as_object().ok_or_else(|| invalid("is not an object"))?;
    let kind = fields.get("kind").and_then(Value::as_str).and_then(QueryKind::parse).ok_or_else(|| invalid("names an unknown `kind`"))?;
    let cancel = match fields.get("cancel") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err(invalid("needs a boolean `cancel`")),
    };
    let mut budget = parse_opt_u64(fields.get("budget"), "budget")?;
    let mut after = parse_opt_u64(fields.get("after"), "after")?;
    let mut letters = Vec::new();
    let (cap, seat, corrections, limit) = match kind {
        QueryKind::Straddlers => (parse_cap(fields.get("cap"), true)?, None, Vec::new(), parse_limit(fields.get("limit"), 200, MAX_PAGE_ROWS)?),
        QueryKind::Covers => (parse_cap(fields.get("cap"), true)?, None, Vec::new(), parse_limit(fields.get("limit"), 80, 80)?),
        QueryKind::Nu => {
            let cap = parse_cap(fields.get("cap"), false)?;
            let mut set = Vec::new();
            if let Some(arr) = fields.get("corrections").filter(|v| *v != &Value::Null) {
                let items = arr.as_array().ok_or_else(|| invalid("needs an array for `corrections`"))?;
                if items.len() > MAX_CORRECTION_SET {
                    return Err(invalid(&format!("exceeds the limit of {MAX_CORRECTION_SET} corrections")));
                }
                for entry in items {
                    let pair = entry.as_array().filter(|p| p.len() == 2).ok_or_else(|| invalid("needs [id, mult] pairs"))?;
                    let id = pair[0].as_i64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| invalid("needs a non-negative correction id"))?;
                    let mult = pair[1].as_i64().ok_or_else(|| invalid("needs an integer multiplicity"))?;
                    set.push((id, mult));
                }
            }
            (cap, None, set, MAX_PAGE_ROWS)
        }
        QueryKind::SeatChecks => {
            let cap = parse_cap(fields.get("cap"), true)?;
            let seat = fields.get("seat").and_then(Value::as_i64).filter(|n| (1..=4).contains(n)).ok_or_else(|| invalid("needs `seat` in 1..=4"))? as u8;
            (cap, Some(seat), Vec::new(), 12)
        }
        QueryKind::ExitPieces => (parse_cap(fields.get("cap"), false)?, None, Vec::new(), parse_limit(fields.get("limit"), MAX_PAGE_ROWS, MAX_PAGE_ROWS)?),
        QueryKind::After => {
            let word = fields.get("letters").and_then(Value::as_array).ok_or_else(|| invalid("needs an array for `letters`"))?;
            (letters, budget) = (word.to_vec(), None);
            (parse_cap(fields.get("cap"), false)?, None, Vec::new(), 1)
        }
        QueryKind::Trend => {
            (after, budget) = (parse_opt_u64(fields.get("after_step"), "after_step")?, None);
            (None, None, Vec::new(), parse_limit(fields.get("limit"), 500, MAX_PAGE_ROWS)?)
        }
    };
    Ok(ParsedRequest { query: QueryKey { kind, cap, seat, corrections, budget, letters, event: None }, page: Page { limit, after }, cancel })
}

fn page_serialized(rows: &[(u32, String)], page: Page) -> (String, Value) {
    let start = rows.partition_point(|(id, _)| page.after.is_some_and(|a| u64::from(*id) <= a));
    let (mut out, mut count, mut last_id) = (String::from("["), 0usize, None);
    for &(id, ref text) in &rows[start..] {
        if count >= page.limit || (count > 0 && out.len() + text.len() + 2 > MAX_PAGE_BYTES) { break; }
        if count > 0 { out.push(','); }
        out.push_str(text);
        count += 1;
        last_id = Some(id);
    }
    out.push(']');
    let next = if start + count < rows.len() { last_id.map_or(Value::Null, |id| Value::Int(i64::from(id))) } else { Value::Null };
    (out, next)
}

fn page_u32(pieces: &[u32], page: Page) -> (Vec<Value>, Value) {
    let start = pieces.partition_point(|&id| page.after.is_some_and(|a| u64::from(id) <= a));
    let (mut out, mut bytes, mut last) = (Vec::new(), 2usize, None);
    for &id in &pieces[start..] {
        if out.len() >= page.limit || (!out.is_empty() && bytes + 12 > MAX_PAGE_BYTES) { break; }
        out.push(Value::Int(i64::from(id)));
        bytes += 12;
        last = Some(id);
    }
    let next = if start + out.len() < pieces.len() { last.map_or(Value::Null, |id| Value::Int(i64::from(id))) } else { Value::Null };
    (out, next)
}

fn format_payload(payload: &Payload, page: Page) -> String {
    match payload {
        Payload::Straddlers { cap, blocked, counts, exact_evaluations, rows } => {
            let (rows_json, next) = page_serialized(rows, page);
            format!("{{\"blocked\":{blocked},\"cap\":{cap},\"counts\":{},\"exact_evaluations\":{exact_evaluations},\"next\":{},\"rows\":{rows_json},\"total\":{}}}", counts.canonical(), next.canonical(), rows.len())
        }
        Payload::Covers { domain, parameters, rows } => {
            let (rows_json, next) = page_serialized(rows, page);
            format!("{{\"domain\":{},\"next\":{},\"parameters\":{},\"rows\":{rows_json},\"total\":{}}}", domain.canonical(), next.canonical(), parameters.canonical(), rows.len())
        }
        Payload::Nu { value } | Payload::SeatChecks { value } => value.canonical(),
        Payload::After(numbers) => numbers.json().canonical(),
        Payload::Trend => "null".to_owned(),
        Payload::ExitPieces { allowed, reason, detail, fact, checkpoint, pieces } => {
            let (page_pieces, next) = page_u32(pieces, page);
            json::object([
                ("allowed", Value::Bool(*allowed)),
                ("reason", reason.as_deref().map_or(Value::Null, |s| Value::String(s.to_owned()))),
                ("detail", detail.as_deref().map_or(Value::Null, |s| Value::String(s.to_owned()))),
                ("fact", fact.clone().unwrap_or(Value::Null)),
                ("checkpoint", checkpoint.clone().unwrap_or(Value::Null)),
                ("total", Value::Int(pieces.len() as i64)),
                ("pieces", Value::Array(page_pieces)),
                ("next", next),
            ]).canonical()
        }
    }
}

fn refusal(code: &str, message: &str) -> Value {
    json::object([("code", Value::String(code.to_owned())), ("message", Value::String(message.to_owned()))])
}

fn format_envelope(counter: u64, kind: QueryKind, state: &str, key: Option<(&HeadKey, Option<u32>)>, revision: u64, protection: Option<u64>, cut_off: Value, refusal: Value, message: Value, result_json: &str) -> String {
    let key_val = key.map_or(Value::Null, |(h, cap)| json::object([
        ("opening", Value::String(h.opening.clone())),
        ("session", Value::String(h.session.clone())),
        ("epoch", Value::Int(h.epoch as i64)),
        ("digest", Value::String(h.digest.clone())),
        ("menu", Value::String(h.menu.clone())),
        ("cap", cap.map_or(Value::Null, |c| Value::Int(i64::from(c)))),
    ]));
    let prot = protection.map_or(Value::Null, |p| Value::Int(p as i64));
    format!(
        "{{\"counter\":{counter},\"cut_off\":{},\"key\":{},\"kind\":\"{}\",\"message\":{},\"protection_revision\":{},\"refusal\":{},\"result\":{result_json},\"revision\":{revision},\"state\":\"{state}\",\"version\":{RESULTS_VERSION}}}",
        cut_off.canonical(), key_val.canonical(), kind.name(), message.canonical(), prot.canonical(), refusal.canonical(),
    )
}

impl ShellHost {
    /// Ends the gauges' worker and lets go what they know, for a solve that goes. The worker's reader of the journal keeps
    /// the solve's folder locked, so this comes before anything opens the folder again. It waits for the worker: at height
    /// 8, on a 2.1 GHz Xeon, 1 ms in the middle and 28 ms at the longest of 200 drawn moments.
    pub(crate) fn end_gauges(&mut self) {
        self.jumble.gauges = Gauges::default();
    }

    pub(crate) fn poll_jumble(&mut self) {
        if self.jumble.present.take_if(|p| p.key.opening != self.opening).is_some() {
            self.end_gauges();
        }
        self.jumble.kept.retain(|(k, _)| k.head.opening == self.opening);
        self.jumble.land();
    }

    fn handle_jumble_observe(&mut self, mut req: ParsedRequest) -> String {
        self.poll_jumble();
        self.jumble.counter += 1;
        let (counter, kind) = (self.jumble.counter, req.query.kind);
        // The five older questions say that Jumble is off by the state alone.
        let off = |why: &str| if !kind.of_gauges() { Value::Null } else { refusal(after::JUMBLE_OFF, why) };
        let Some(present) = &self.jumble.present else {
            return format_envelope(counter, kind, "off", None, self.revision, None, Value::Null, off("No solve is open."), Value::Null, "null");
        };
        let (revision, protection) = (present.at.max(self.revision), Some(present.protection));
        if !present.jumble {
            let why = off("Jumble is off. N and the blocked caps are counted only with Jumble on.");
            return format_envelope(counter, kind, "off", None, revision, protection, Value::Null, why, Value::Null, "null");
        }
        let head = present.key.clone();
        if kind == QueryKind::Trend { req.query.event = present.event.clone(); }
        if req.cancel {
            if kind.of_gauges() { self.jumble.gauges.forget(&req.query); } else { self.jumble.active = None; }
            self.jumble.land();
            let cut = json::object([("reason", Value::String("cancelled".to_owned()))]);
            return format_envelope(counter, kind, "cancelled", Some((&head, req.query.cap)), revision, protection, cut, Value::Null, Value::Null, "null");
        }
        let shown = !self.keys.flying() && revision == self.revision && self.digests.get(&revision) == Some(&head.digest);
        let work_key = WorkKey { head: head.clone(), query: req.query.clone() };
        if kind.of_gauges() {
            if shown { self.start_gauges(&work_key); }
        } else {
            self.jumble.active = Some(req.query.clone());
        }
        self.jumble.land();
        if kind == QueryKind::Trend {
            let (state, result, message) = if shown { self.jumble.gauges.trend(&work_key, req.page) } else { ("pending", "null".to_owned(), Value::Null) };
            return format_envelope(counter, kind, state, Some((&head, None)), revision, protection, Value::Null, Value::Null, message, &result);
        }
        if shown && !kind.of_gauges() && self.jumble.run.is_none() && self.jumble.kept_get(&work_key).is_none() {
            if let Some((exact, derived)) = self.turns.as_ref().and_then(|t| t.jumbled_snapshot()) {
                match Run::start(work_key.clone(), exact, derived, after::Given::default(), self.jumble.probe.clone()) {
                    Ok(run) => self.jumble.run = Some(run),
                    Err(err) => self.jumble.keep(work_key.clone(), Outcome::Failed(format!("worker did not start: {err}"))),
                }
            }
        }
        let kept = match kind {
            _ if !shown => None,
            QueryKind::After => self.jumble.gauges.answer(&work_key),
            _ => self.jumble.kept_get(&work_key),
        };
        match kept {
            None => format_envelope(counter, kind, "pending", Some((&head, req.query.cap)), revision, protection, Value::Null, Value::Null, Value::Null, "null"),
            Some(Outcome::Complete(payload)) => {
                let res = format_payload(payload, req.page);
                let some = req.query.corrections.iter().any(|(_, times)| *times != 0);
                if let Some((now, then)) = nonzero(payload).filter(|_| some) {
                    self.jumble.after_set = Some((head.clone(), now, then));
                }
                format_envelope(counter, kind, "complete", Some((&head, req.query.cap)), revision, protection, Value::Null, Value::Null, Value::Null, &res)
            }
            Some(Outcome::CutOff(cut)) => format_envelope(counter, kind, "cut_off", Some((&head, req.query.cap)), revision, protection, cut.clone(), Value::Null, Value::Null, "null"),
            Some(Outcome::Refused { code, message }) => {
                let r = refusal(code, message);
                format_envelope(counter, kind, "refused", Some((&head, req.query.cap)), revision, protection, Value::Null, r, Value::Null, "null")
            }
            Some(Outcome::Failed(msg)) => format_envelope(counter, kind, "failed", Some((&head, req.query.cap)), revision, protection, Value::Null, Value::Null, Value::String(msg.clone()), "null"),
        }
    }

    /// Notes the question `key` of the gauges and starts their worker for the question whose turn has come.
    fn start_gauges(&mut self, key: &WorkKey) {
        let (gauges, probe) = (&mut self.jumble.gauges, self.jumble.probe.clone());
        let Some(turns) = &self.turns else { return };
        let Some(key) = &gauges.asked(key) else { return };
        let Some(session) = turns.session() else { return };
        // The layer may be a step ahead of what the host has taken in. Then the question waits for that.
        let stands = session.layer.revision();
        if stands.digest != key.head.digest || key.query.event.as_ref().is_some_and(|event| *event != stands.head) { return }
        let journal = || Some((session.layer.store().history_reader(), session.layer.position().order));
        if let (Some((exact, derived)), Some(given)) = (turns.jumbled_snapshot(), gauges.given(key, journal)) {
            gauges.started(key.clone(), Run::start(key.clone(), exact, derived, given, probe));
        }
    }
}

/// Asks for or polls one of the detailed observations of the open jumbled solve (`straddlers`, `covers`, `nu`,
/// `seat_checks`, `exit_pieces`) or one of the gauges' questions (`after`, `trend`). `request` (`request_len` UTF-8
/// bytes) is a JSON request; [`crate::m6h_answer`] returns the canonical JSON answer. Never blocks on the worker;
/// malformed requests answer [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
/// `handle` is a live handle used by one thread at a time; `request` points to `request_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_jumble_observe(handle: *mut ShellHost, request: *const u8, request_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let raw = utf8(request, request_len, "request")?;
            let parsed = parse_request(raw)?;
            shell.answer = shell.handle_jumble_observe(parsed);
            Ok(())
        })
    }
}
