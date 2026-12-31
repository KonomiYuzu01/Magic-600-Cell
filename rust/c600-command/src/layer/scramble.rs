//! The scramble of a new solve (K2, `session.scramble` and `jumble.scramble`; draft): a word of legal turns that the
//! program draws and the solver commits.
//!
//! - **Ordinary scramble (`session.scramble`, Jumble off)**: writes the word into one phase of the operation draft
//!   ([`solving`]) and does nothing else; the solver previews, commits and undoes it whole.
//! - **Jumbled scramble (`jumble.scramble`, Jumble on)**: runs as an exclusive job (on a worker thread in the host)
//!   that draws 10,000 ordinary turns on the lattice from [`GENERATOR`] followed by `length` (default 1,000; 1 to
//!   10,000) uniform non-identity menu twists, retrying blocked draws up to [`MAX_STEP_RETRIES`]. It stages an opaque
//!   metadata-only record (`jumble/scramble`) and keeps the witness private to the engine so no reading, preview,
//!   receipt, history row, export, log or error reveals a letter. One preview, one commit (`jumble.word.commit`), one
//!   undo step.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use c600_jumble::q5::matrix_json;
use c600_jumble::state::{State, Status as TurnStatus};
use c600_kernel::request::{menu_request, request_digest, Binding as RequestBinding, MenuPin, Operation};

use super::computing::{pin, Stop};
use super::preview::engine;
use super::solving::{draft_ref, phases, SCRAMBLED};
use super::*;

pub const SCRAMBLE_ROW: &str = "session.scramble";
pub const JUMBLE_SCRAMBLE_ROW: &str = "jumble.scramble";
/// Reserved workspace record holding metadata (never letters) for a staged jumbled scramble.
pub const JUMBLE_SCRAMBLE_RECORD: &str = "jumble/scramble";
/// The name of the ordinary rule. Another rule gets another name.
pub const GENERATOR: &str = "c600-scramble-1";
/// The name of the two-part jumbled rule (10,000 lattice turns from `c600-scramble-1`, then uniform menu steps).
pub const JUMBLE_GENERATOR: &str = "c600-jumble-scramble-10000-1";
/// Ordinary lattice turns prefixed to every jumbled scramble (part of [`JUMBLE_GENERATOR`], not an argument).
pub const JUMBLE_LATTICE_TURNS: u64 = 10_000;
/// Maximum consecutive blocked-draw retries per step before refusing the whole jumbled scramble.
pub const MAX_STEP_RETRIES: u64 = 1_024;
/// The most turns that a scramble has, as in 0.4.
pub const LONGEST: u64 = 10_000;
/// The turns of a scramble whose length the solver does not say, as in 0.4.
pub const USUAL: u64 = 1_000;

/// How many turns of a scramble in a row make a word the scramble's ([`CommandLayer::no_scramble`]).
const RUN: usize = 4;

/// The generators of the puzzle.
const GENERATORS: u64 = 1_200;
const CAPS: u64 = 600;

/// The opaque `draft` operand for `operation.preview` of a staged jumbled scramble.
pub fn jumble_scramble_draft() -> Value {
    json::object([("record", Value::String(JUMBLE_SCRAMBLE_RECORD.into()))])
}

/// The opaque `letters` operand for `jumble.word.commit` of a presented hidden jumbled scramble preview.
pub fn jumble_scramble_letters() -> Value {
    json::object([("scramble", Value::String(JUMBLE_SCRAMBLE_RECORD.into()))])
}

/// What a scramble says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scramble {
    /// The rule that drew the letters ([`GENERATOR`] or [`JUMBLE_GENERATOR`]).
    pub generator: String,
    pub length: u64,
    /// At most `i64::MAX`, the largest whole number of the journal's JSON.
    pub seed: u64,
}

impl Scramble {
    /// Leading ordinary lattice turns encoded in a jumbled generator name (`c600-jumble-scramble-<N>-<v>`).
    pub fn lattice_length(&self) -> Option<u64> {
        let rest = self.generator.strip_prefix("c600-jumble-scramble-")?;
        let (count, version) = rest.split_once('-')?;
        (!version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()))
            .then(|| count.parse::<u64>().ok().filter(|n| (1..=LONGEST).contains(n)))
            .flatten()
    }

    pub fn to_json(&self) -> Value {
        let mut fields = vec![
            ("generator", Value::String(self.generator.clone())),
            ("length", Value::Int(self.length as i64)),
            ("seed", Value::Int(self.seed as i64)),
        ];
        if let Some(lattice) = self.lattice_length() {
            fields.push(("lattice_length", Value::Int(lattice as i64)));
        }
        Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    /// Reads the fields of [`Scramble::to_json`], whatever stands beside them.
    pub(super) fn read(value: &Value) -> Option<Scramble> {
        let nat = |key: &str| u64::try_from(value.get(key)?.as_i64()?).ok();
        let generator = value.get("generator")?.as_str().filter(|name| !name.is_empty())?.to_owned();
        let length = nat("length").filter(|length| (1..=LONGEST).contains(length))?;
        let made = Scramble { generator, length, seed: nat("seed")? };
        let lattice = match value.get("lattice_length") {
            None => None,
            Some(_) => Some(nat("lattice_length").filter(|n| (1..=LONGEST).contains(n))?),
        };
        (lattice == made.lattice_length()).then_some(made)
    }

    /// The phase part that holds an ordinary scramble: `{"letters": [...], "scramble": {"generator", "length", "seed"}}`.
    fn part(&self) -> Value {
        let letters = letters(self.seed, self.length).into_iter().map(Value::Int).collect();
        json::object([("letters", Value::Array(letters)), (SCRAMBLED, self.to_json())])
    }

    /// Reads [`Scramble::part`]'s form strictly, with as many letters as it says.
    pub(super) fn of_part(part: &Value) -> Option<Scramble> {
        let said = part.get(SCRAMBLED)?;
        let made = Scramble::read(said).filter(|made| made.lattice_length().is_none() && made.to_json() == *said)?;
        let letters = part.get("letters")?.as_array()?;
        (part.as_object()?.len() == 2 && letters.len() as u64 == made.length).then_some(made)
    }
}

/// The ordinary scramble that a phase record holds, with the literal digest of its word.
pub(super) fn staged(value: &RecordValue) -> Option<(Scramble, String)> {
    let part = value.payload.get("parts")?.as_array()?.first()?;
    let letters = part.get("letters")?.as_array()?.iter().map(|letter| i32::try_from(letter.as_i64()?).ok());
    Some((Scramble::of_part(part)?, crate::jumble::word_digest(&letters.collect::<Option<Vec<i32>>>()?)))
}

/// Metadata parsed from a `jumble/scramble` workspace record (never holds letters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct JumbleRecord {
    pub(super) meta: Scramble,
    pub(super) literal: String,
    pub(super) base: String,
    pub(super) post: String,
    pub(super) menu: (String, String),
}

impl JumbleRecord {
    fn to_payload(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        json::object([
            ("base", text(&self.base)),
            ("literal", text(&self.literal)),
            ("menu", json::object([("order", text(&self.menu.1)), ("set", text(&self.menu.0))])),
            ("post", text(&self.post)),
            (SCRAMBLED, self.meta.to_json()),
        ])
    }

    fn to_record_value(&self) -> RecordValue {
        let payload = self.to_payload();
        let provenance = format!("{JUMBLE_SCRAMBLE_ROW}/{JUMBLE_SCRAMBLE_RECORD}/{}", digest(&payload));
        RecordValue { payload, provenance }
    }

    pub(super) fn summary(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        let total = self.meta.lattice_length().unwrap_or(0) + self.meta.length;
        json::object([
            ("base", text(&self.base)),
            ("draft", jumble_scramble_draft()),
            ("post", text(&self.post)),
            (SCRAMBLED, self.meta.to_json()),
            ("steps", Value::Int(total as i64)),
        ])
    }

    pub(super) fn from_record(value: &RecordValue) -> Option<JumbleRecord> {
        let fields = value.payload.as_object()?;
        if fields.len() != 5 {
            return None;
        }
        let sha = |s: &str| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let str_sha = |key: &str| fields.get(key)?.as_str().filter(|s| sha(s)).map(str::to_owned);
        let said = fields.get(SCRAMBLED)?;
        let meta = Scramble::read(said).filter(|m| m.lattice_length().is_some() && m.to_json() == *said)?;
        let menu_obj = fields.get("menu")?.as_object()?;
        if menu_obj.len() != 2 {
            return None;
        }
        let set = menu_obj.get("set")?.as_str().filter(|s| sha(s))?.to_owned();
        let order = menu_obj.get("order")?.as_str().filter(|s| sha(s))?.to_owned();
        let rec = JumbleRecord {
            meta,
            literal: str_sha("literal")?,
            base: str_sha("base")?,
            post: str_sha("post")?,
            menu: (set, order),
        };
        (rec.to_record_value() == *value).then_some(rec)
    }
}

/// The jumbled scramble that a `jumble/scramble` record holds, with its literal digest.
pub(super) fn jumble_staged(value: &RecordValue) -> Option<(Scramble, String)> {
    let rec = JumbleRecord::from_record(value)?;
    Some((rec.meta, rec.literal))
}

/// SplitMix64 (Steele, Lea and Flood, 2014).
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `n`, each as likely as another.
    fn below(&mut self, n: u64) -> u64 {
        let over = n.wrapping_neg() % n;
        loop {
            let draw = self.next();
            if draw >= over {
                return draw % n;
            }
        }
    }
}

/// The `length` letters that [`GENERATOR`] draws from `seed`.
pub(super) fn letters(seed: u64, length: u64) -> Vec<i64> {
    let (mut draws, mut last) = (Draws(seed), 0);
    let mut word = Vec::new();
    while (word.len() as u64) < length {
        let turn = 1 + draws.below(GENERATORS) as i64;
        if turn == last {
            continue;
        }
        last = turn;
        word.push(if turn % 2 == 0 && draws.below(2) == 1 { -turn } else { turn });
    }
    word
}

fn form(detail: &str) -> Error {
    Error::new(code::ARGUMENT_FORM, detail)
}

/// The ordinary scramble that the arguments ask for.
fn asked(args: &Value) -> Result<Scramble, Error> {
    let (seed, length) = asked_seed_length(args)?;
    Ok(Scramble { generator: GENERATOR.to_owned(), length, seed })
}

fn asked_seed_length(args: &Value) -> Result<(u64, u64), Error> {
    let said = |name: &str| args.get(name).filter(|value| **value != Value::Null);
    let nat = |value: &Value| value.as_i64().and_then(|n| u64::try_from(n).ok());
    let length = said("length").map_or(Some(USUAL), nat).filter(|length| (1..=LONGEST).contains(length));
    let length = length.ok_or_else(|| form("a scramble has 1 to 10,000 turns"))?;
    let seed = match said("seed") {
        Some(seed) => nat(seed).ok_or_else(|| form("a seed is a whole number from 0 to 9223372036854775807"))?,
        None => crate::token::random_bits().into(),
    };
    Ok((seed, length))
}

/// Private engine-owned witness for a staged jumbled scramble; never exposed in public readings.
pub(super) struct StagedJumble {
    pub(super) record: JumbleRecord,
    pub(super) word: Vec<Twist>,
    pub(super) rotations: Vec<Value>,
    pub(super) end: State,
}

#[derive(Default)]
pub(super) struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

#[derive(PartialEq, Eq)]
struct ScrambleBasis {
    session: String,
    epoch: u64,
    state: u64,
    digest: String,
    menu: Option<(String, String)>,
}

/// Layer's half of a jumbled scramble running on a worker.
pub(super) struct Scrambling {
    stop: Stop,
    progress: Arc<Progress>,
    basis: ScrambleBasis,
}

impl Scrambling {
    pub(super) fn progress(&self) -> Option<(u64, u64)> {
        let total = self.progress.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.progress.done.load(Ordering::Relaxed), total))
    }
}

/// Standalone computation of one jumbled scramble, owned by a worker thread.
pub struct JumbleScrambleJob {
    stopped: Arc<AtomicBool>,
    progress: Arc<Progress>,
    id: u64,
    twists: Twists,
    base: String,
    start: State,
    seed: u64,
    length: u64,
    retry_bound: u64,
}

/// Result of a worker's jumbled scramble computation, for [`CommandLayer::finish_jumble_scramble_job`].
pub struct BuiltJumbleScramble {
    stopped: Arc<AtomicBool>,
    id: u64,
    made: Result<Arc<StagedJumble>, Error>,
}

impl JumbleScrambleJob {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn lost(&self, detail: &str) -> BuiltJumbleScramble {
        BuiltJumbleScramble {
            stopped: Arc::clone(&self.stopped),
            id: self.id,
            made: Err(Error::new(code::ENGINE_LOST, detail)),
        }
    }

    pub fn run(self) -> BuiltJumbleScramble {
        self.run_with(&mut |_, _| {})
    }

    #[doc(hidden)]
    pub fn run_with(self, step: &mut dyn FnMut(u64, u64)) -> BuiltJumbleScramble {
        let JumbleScrambleJob { stopped, progress, id, twists, base, start, seed, length, retry_bound } = self;
        let stop = Arc::clone(&stopped);
        let mut go_on = |done, total| {
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            step(done, total);
            !stop.load(Ordering::Relaxed)
        };
        let made = match draw_jumble(&twists, start, base, seed, length, retry_bound, &progress, &mut go_on) {
            Ok(Some(staged)) => Ok(Arc::new(staged)),
            Ok(None) => Err(Error::new(code::BY_USER, "the scramble was stopped")),
            Err(error) => Err(error),
        };
        BuiltJumbleScramble { stopped, id, made }
    }
}

impl BuiltJumbleScramble {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn abandoned(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// Builds canonical `Resolution::to_json()` for a direct menu item without re-running the chooser.
pub(super) fn menu_rotation_json(menu: &Menu, cap: usize, item: usize, twist: &Twist) -> Value {
    let request = menu_request(&menu.identity, &menu.order, item as u64);
    let req_digest = request_digest(&request);
    let binding = RequestBinding {
        request,
        cap: cap as u32,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
    };
    let choice = json::object([("kind", Value::String("menu_direct".into())), ("index", Value::Int(item as i64))]);
    json::object([
        ("binding", binding.to_json()),
        ("request_digest", Value::String(req_digest)),
        ("choice", choice),
        ("cap", Value::Int(cap as i64)),
        ("matrix", matrix_json(&twist.matrix)),
    ])
}

/// Deterministic integer-only draw for `jumble.scramble`: 10,000 ordinary lattice turns from `Draws(seed)`,
/// followed by `length` uniform non-identity menu twists, retrying blocked draws up to `retry_bound`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_jumble(
    twists: &Twists,
    start: State,
    base: String,
    seed: u64,
    length: u64,
    retry_bound: u64,
    progress: &Progress,
    go_on: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Option<StagedJumble>, Error> {
    let (ctx, menu) = (&*twists.context, &*twists.menu);
    let non_identity: Vec<usize> = (0..menu.items.len()).filter(|&i| menu.items[i].1 != identity4()).collect();
    if non_identity.is_empty() {
        return Err(Error::new(code::HOST_EXHAUSTED, "the pinned menu holds no non-identity turn"));
    }
    let total = JUMBLE_LATTICE_TURNS + length;
    progress.total.store(total, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);

    let mut draws = Draws(seed);
    let mut state = start;
    let mut word = Vec::with_capacity(total as usize);
    let mut chosen: Vec<(usize, usize)> = Vec::with_capacity(total as usize);
    let mut done = 0u64;
    let exhausted = || {
        Error::new(
            code::HOST_EXHAUSTED,
            format!("could not draw a legal scramble step within the retry bound of {retry_bound}"),
        )
    };

    // Part 1: 10,000 ordinary lattice turns from `c600-scramble-1`.
    let mut last = 0i64;
    for _ in 0..JUMBLE_LATTICE_TURNS {
        let mut tries = 0u64;
        loop {
            if !go_on(done, total) {
                return Ok(None);
            }
            let turn = 1 + draws.below(GENERATORS) as i64;
            if turn == last {
                continue;
            }
            let m = if turn % 2 == 0 && draws.below(2) == 1 { -turn } else { turn };
            let twist = levels::primitive(ctx, m).map_err(engine)?;
            let kidx = twist.kidx.ok_or_else(|| engine("primitive twist lacks kidx"))?;
            let item = menu.index_of_element(ctx, twist.grip, kidx).ok_or_else(|| engine("menu lacks A4 turn"))?;
            let outcome = state.apply(ctx, &twist, None, &[]).map_err(engine)?;
            if outcome.status == TurnStatus::Admissible {
                last = turn;
                chosen.push((twist.grip, item));
                word.push(twist);
                done += 1;
                progress.done.store(done, Ordering::Relaxed);
                break;
            }
            if tries >= retry_bound {
                return Err(exhausted());
            }
            tries += 1;
        }
    }

    // Part 2: `length` uniform non-identity menu twists across the 600 caps.
    for _ in 0..length {
        let mut tries = 0u64;
        loop {
            if !go_on(done, total) {
                return Ok(None);
            }
            let cap = draws.below(CAPS) as usize;
            let item = non_identity[draws.below(non_identity.len() as u64) as usize];
            let twist = menu.item_at(ctx, cap, item).map_err(engine)?;
            let outcome = state.apply(ctx, &twist, None, &[]).map_err(engine)?;
            if outcome.status == TurnStatus::Admissible {
                chosen.push((cap, item));
                word.push(twist);
                done += 1;
                progress.done.store(done, Ordering::Relaxed);
                break;
            }
            if tries >= retry_bound {
                return Err(exhausted());
            }
            tries += 1;
        }
    }

    let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
    let mut rotations = Vec::with_capacity(word.len());
    for (i, (&(cap, item), twist)) in chosen.iter().zip(&word).enumerate() {
        if i % 512 == 0 && !go_on(done, total) {
            return Ok(None);
        }
        let rec = cache.entry((cap, item)).or_insert_with(|| menu_rotation_json(menu, cap, item, twist)).clone();
        rotations.push(rec);
    }
    let literal = levels::word_digest(&word);
    let post = state.digest(ctx);
    let meta = Scramble { generator: JUMBLE_GENERATOR.to_owned(), length, seed };
    let record = JumbleRecord { meta, literal, base, post, menu: pin(twists) };
    Ok(Some(StagedJumble { record, word, rotations, end: state }))
}

impl<S: Store> CommandLayer<S> {
    /// The ordinary scramble that stands in the draft, with the name of its phase.
    pub fn staged_scramble(&self) -> Option<(&'static str, Scramble)> {
        phases(self).into_iter().find_map(|(phase, parts)| Some((phase, Scramble::of_part(parts.first()?)?)))
    }

    /// The jumbled scramble staged for the current head, if any.
    pub fn staged_jumble_scramble(&self) -> Option<Scramble> {
        let rec = self.current_jumble_scramble_record()?;
        Some(rec.meta)
    }

    /// The completed summary of `jumble.scramble` job `job` (metadata only, never letters).
    pub fn jumble_scramble_result(&self, job: u64) -> Option<&Value> {
        self.jumble_scramble_results.get(&job)
    }

    /// Test hook: lowers the per-step blocked-draw retry bound so tests can exercise the retry-bound refusal.
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn fault_jumble_scramble_retry_bound(&mut self, bound: u64) {
        self.scramble_retry_bound = Some(bound);
    }

    /// The `jumble/scramble` record if it matches the current head and pinned menu and no action before the head has
    /// committed it: a reset or a finished puzzle brings the same state back, not the scramble.
    pub(super) fn current_jumble_scramble_record(&self) -> Option<JumbleRecord> {
        let twists = self.twists.as_ref()?;
        self.jumbled.as_ref()?;
        let rec = JumbleRecord::from_record(self.record(JUMBLE_SCRAMBLE_RECORD)?)?;
        (rec.base == self.state_digest() && rec.menu == pin(twists) && !self.used_jumble_scramble()).then_some(rec)
    }

    /// The part that `session.scramble` writes for `args`.
    pub(super) fn scramble_part(&self, args: &Value) -> Result<Value, Error> {
        Ok(asked(args)?.part())
    }

    /// The gate of `session.scramble` with Jumble on, in the scramble's own words.
    pub(super) fn scramble_mode(&self) -> Result<(), Error> {
        self.retained_mode().map_err(|error| Error::new(error.code, "a scramble of the 600-cell needs Jumble off"))
    }

    /// The gate of `jumble.scramble`.
    pub(super) fn jumble_scramble_gate(&self) -> Result<(), Error> {
        if self.twists.is_none() {
            return Err(Error::new(
                code::ROW_NOT_BUILT,
                format!("`{JUMBLE_SCRAMBLE_ROW}` needs the host's pinned twist menu"),
            ));
        }
        if self.jumbled.is_none() {
            return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "a jumble scramble needs Jumble on"));
        }
        self.exclusive_free()?;
        if self.scrambling_active() {
            return Err(Error::new(code::LANE_FULL, "another jumble scramble is already running"));
        }
        Ok(())
    }

    pub(super) fn scrambling_active(&self) -> bool {
        self.jobs.iter().any(|job| matches!(job.kind, JobKind::JumbleScramble { .. } | JobKind::Scrambling(_)))
    }

    fn check_jumble_draft_empty(&self) -> Result<(), Error> {
        let full: Vec<&str> =
            phases(self).iter().filter(|(_, parts)| !parts.is_empty()).map(|(phase, _)| *phase).collect();
        if !full.is_empty() {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("a scramble needs an empty draft, and {} holds turns; clear it first", full.join(", ")),
            ));
        }
        if self.current_jumble_scramble_record().is_some() {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "a jumble scramble is already staged; preview, commit or undo it first",
            ));
        }
        Ok(())
    }

    /// Admits `jumble.scramble {seed, length}` and queues its job on the exclusive lane.
    pub(super) fn admit_jumble_scramble(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
    ) -> Result<(Option<u64>, Status), Error> {
        self.jumble_scramble_gate()?;
        let (seed, length) = asked_seed_length(&invocation.args)?;
        self.check_jumble_draft_empty()?;
        let binding = self.authenticate(invocation)?;
        self.bound(&binding, invocation)?;
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        #[cfg(any(debug_assertions, feature = "test-hooks"))]
        let retry_bound = self.scramble_retry_bound.unwrap_or(MAX_STEP_RETRIES);
        #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
        let retry_bound = MAX_STEP_RETRIES;
        let id = self.next_job();
        let kind = JobKind::JumbleScramble { seed, length, retry_bound };
        self.jobs.push_back(Job {
            id,
            command: invocation.command.clone(),
            scope: caller.scope(),
            lane: Lane::Exclusive,
            kind,
        });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// Hands out the queued jumbled scramble job for a host worker to compute.
    pub fn take_jumble_scramble_job(&mut self) -> Option<JumbleScrambleJob> {
        let at = self.jobs.iter().position(|job| matches!(job.kind, JobKind::JumbleScramble { .. }))?;
        let JobKind::JumbleScramble { seed, length, retry_bound } = self.jobs[at].kind else {
            unreachable!("the position names a jumble scramble")
        };
        let (Some(twists), Some(jumbled)) = (&self.twists, &self.jumbled) else {
            let job = self.jobs.remove(at)?;
            let err = Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "a jumble scramble needs Jumble on");
            self.settle_job(&job, Status::Failed(err));
            self.generation += 1;
            return None;
        };
        let id = self.jobs[at].id;
        let stopped = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Progress::default());
        let basis = self.scramble_basis();
        let job = JumbleScrambleJob {
            stopped: Arc::clone(&stopped),
            progress: Arc::clone(&progress),
            id,
            twists: twists.clone(),
            base: jumbled.digest.clone(),
            start: jumbled.derived.state().clone(),
            seed,
            length,
            retry_bound,
        };
        let held = Scrambling { stop: Stop(stopped), progress, basis };
        self.jobs[at].kind = JobKind::Scrambling(Box::new(held));
        self.generation += 1;
        Some(job)
    }

    /// Takes in what a worker computed for `jumble.scramble` and commits the durable staging record.
    pub fn finish_jumble_scramble_job(&mut self, built: BuiltJumbleScramble) -> Option<Receipt> {
        let of = |job: &Job| matches!(&job.kind, JobKind::Scrambling(s) if Arc::ptr_eq(&s.stop.0, &built.stopped));
        let at = self.jobs.iter().position(of)?;
        let key = (self.jobs[at].scope.clone(), self.jobs[at].command.clone());
        let JobKind::Scrambling(held) = &self.jobs[at].kind else { unreachable!("scrambling job") };
        if !self.scramble_basis_current(&held.basis) {
            self.end_scrambling(CancelReason::ReplacedRevision);
            return self.receipts.get(&key).map(|record| record.receipt.clone());
        }
        let job = self.jobs.remove(at)?;
        self.land_jumble_scramble(job.id, &key, built.made);
        self.reconcile_children();
        self.receipts.get(&key).map(|record| record.receipt.clone())
    }

    /// Runs a queued `jumble.scramble` job inline (headless callers without a worker thread).
    pub(super) fn build_jumble_scramble(&mut self, job: Job) {
        let Job { id, command, scope, kind, .. } = job;
        let JobKind::JumbleScramble { seed, length, retry_bound } = kind else { return };
        let key = (scope, command);
        let made = match (&self.twists, &self.jumbled) {
            (Some(twists), Some(jumbled)) => {
                let (twists, base, start) = (twists.clone(), jumbled.digest.clone(), jumbled.derived.state().clone());
                let progress = Progress::default();
                match draw_jumble(&twists, start, base, seed, length, retry_bound, &progress, &mut |_, _| true) {
                    Ok(Some(staged)) => Ok(Arc::new(staged)),
                    Ok(None) => Err(Error::new(code::BY_USER, "the scramble was stopped")),
                    Err(error) => Err(error),
                }
            }
            _ => Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, "a jumble scramble needs Jumble on")),
        };
        self.land_jumble_scramble(id, &key, made);
    }

    fn land_jumble_scramble(&mut self, id: u64, key: &Key, made: Result<Arc<StagedJumble>, Error>) {
        let staged = match made {
            Ok(staged) => staged,
            Err(error) => {
                self.settle(key, Status::Failed(error));
                self.generation += 1;
                return;
            }
        };
        if self.recovery.is_some() {
            let err = Error::new(code::READ_ONLY_RECOVERY, "the session is in read-only recovery");
            self.settle(key, Status::Failed(err));
            self.generation += 1;
            return;
        }
        if let Err(error) = self.check_jumble_draft_empty() {
            self.settle(key, Status::Failed(error));
            self.generation += 1;
            return;
        }
        let summary = staged.record.summary();
        let result = digest(&summary);
        let write =
            RecordWrite { name: JUMBLE_SCRAMBLE_RECORD.to_owned(), value: Some(staged.record.to_record_value()) };
        let writes = match self.checked_writes(JUMBLE_SCRAMBLE_ROW, &result, Cow::Owned(vec![write])) {
            Ok(writes) => writes,
            Err(error) => {
                self.settle(key, Status::Failed(error));
                self.generation += 1;
                return;
            }
        };
        let request = self.receipts.get(key).map(|record| record.request.clone()).unwrap_or_default();
        let meta = Meta {
            caller: Caller::Shell,
            command: key.1.clone(),
            row: JUMBLE_SCRAMBLE_ROW.to_owned(),
            request,
            confirm: false,
            stored: None,
        };
        let adoption = self.workspace_adoption(meta, id, writes, None);
        let status = match self.transact(adoption) {
            Ok((_, status)) => status,
            Err(error) => Status::Failed(error),
        };
        if matches!(status, Status::Completed(_)) {
            self.staged_jumble = Some(staged);
            self.jumble_scramble_results.insert(id, summary);
        } else {
            self.settle(key, status);
        }
        self.generation += 1;
    }

    pub(super) fn end_scrambling(&mut self, reason: CancelReason) {
        let Some(at) = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Scrambling(_))) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        self.settle_job(&job, Status::Cancelled(reason));
        self.generation += 1;
    }

    pub(super) fn scramble_current(&self, s: &Scrambling) -> bool {
        self.scramble_basis_current(&s.basis)
    }

    fn scramble_basis_current(&self, basis: &ScrambleBasis) -> bool {
        self.jumbled.is_some() && *basis == self.scramble_basis() && self.check_jumble_draft_empty().is_ok()
    }

    fn scramble_basis(&self) -> ScrambleBasis {
        ScrambleBasis {
            session: self.revision.session.clone(),
            epoch: self.revision.epoch,
            state: self.revision.state,
            digest: self.state_digest().to_owned(),
            menu: self.twists.as_ref().map(pin),
        }
    }

    /// Validates a stored `TransactionKind::Workspace` for `jumble.scramble` during journal replay.
    pub(super) fn replay_jumble_scramble(&self, stored: &Transaction) -> Result<(), Error> {
        let unadmitted =
            |detail: &str| Error::new(code::UNADMITTED_JOURNAL_ACTION, format!("{}: {detail}", stored.event));
        let (Some(twists), Some(_)) = (&self.twists, &self.jumbled) else {
            return Err(unadmitted("a jumble scramble outside Jumble on under a pinned menu"));
        };
        if self.check_jumble_draft_empty().is_err() {
            return Err(unadmitted("a jumble scramble while the draft was not empty"));
        }
        let [RecordWrite { name, value: Some(value) }] = stored.records.as_slice() else {
            return Err(unadmitted("a jumble scramble must write only `jumble/scramble`"));
        };
        if name != JUMBLE_SCRAMBLE_RECORD {
            return Err(unadmitted("a jumble scramble must write `jumble/scramble`"));
        }
        let Some(rec) = JumbleRecord::from_record(value) else {
            return Err(unadmitted("a damaged jumble scramble record"));
        };
        if rec.base != self.state_digest() || rec.menu != pin(twists) {
            return Err(unadmitted("a jumble scramble record does not match the head or menu"));
        }
        if stored.result.as_deref() != Some(digest(&rec.summary()).as_str()) {
            return Err(unadmitted("a jumble scramble result digest does not match its record"));
        }
        Ok(())
    }

    /// Refuses a write of `parts` by `row` that would bring a scramble and turns of the solver's together.
    pub(super) fn keeps_apart(&self, row: &str, parts: &[Value]) -> Result<(), Error> {
        let held = phases(self);
        let full: Vec<&str> = held.iter().filter(|(_, parts)| !parts.is_empty()).map(|(phase, _)| *phase).collect();
        let standing = held.iter().any(|(_, parts)| parts.iter().any(|part| part.get(SCRAMBLED).is_some()));
        if parts.is_empty() || full.is_empty() || !(standing || row == SCRAMBLE_ROW) {
            return Ok(());
        }
        let (last, first) = full.split_last().expect("a full phase");
        let named = if first.is_empty() { (*last).to_owned() } else { format!("{} and {last}", first.join(", ")) };
        let detail = match (standing, first.is_empty()) {
            (true, _) => format!("{named} holds a scramble, which stays apart from other turns; clear {named} first"),
            (_, true) => format!("a scramble needs an empty draft, and {named} holds turns; clear it first"),
            (_, false) => format!("a scramble needs an empty draft, and {named} hold turns; clear them first"),
        };
        Err(Error::new(code::NAMED_OBJECT_INVALID, detail))
    }

    /// Whether a part of the entry `entry` may be undone: not of a scramble or a reset.
    pub(crate) fn may_undo_part(&self, entry: u64) -> Result<(), Error> {
        if self.reset_at(entry) {
            return Err(form("a reset is undone only as a whole"));
        }
        if self.marks.of(entry).is_some() {
            return Err(form("a return is undone only as a whole"));
        }
        // What the head is inside stands on the undo stack or, after a move to its step, in the present solve. What made a
        // practice copy does neither.
        let here =
            self.lines.tree.solve_of(entry) == Some(self.lines.tree.solve()) && !self.practice_start().contains(&entry);
        if !here && !self.undo.contains(&entry) {
            return Err(self.nothing_to_undo());
        }
        match self.scramble_at(entry) {
            Some(_) => Err(form("a scramble is undone only as a whole: a part of it is another scramble")),
            None => Ok(()),
        }
    }

    /// Refuses `word` for a macro when it has turns of a scramble that this session staged, forwards or undone: [`RUN`] in a
    /// row, or the whole word when that is one turn shorter. Two turns are nobody's. Chance gives a word of 1,000 turns
    /// four in a row of a scramble of 1,000 about once in three million. It asks what is saved now; a replay does not, since a
    /// macro of before stays what it was.
    pub(super) fn no_scramble(&self, word: &[i64]) -> Result<(), Error> {
        let run = word.len().min(RUN);
        if run + 1 < RUN {
            return Ok(());
        }
        // A half-turn is the same turn both ways, and a scramble writes it without a sign.
        let plain = |word: &[i64]| -> Vec<i64> {
            word.iter().map(|&turn| if turn % 2 == 0 { turn } else { turn.abs() }).collect()
        };
        let ways = [plain(word), plain(&solving::undone(word))];
        let held: BTreeSet<&[i64]> = ways.iter().flat_map(|way| way.windows(run)).collect();
        let shares = |made: &Scramble| letters(made.seed, made.length).windows(run).any(|turns| held.contains(turns));
        match self.staged_scrambles().any(shares) {
            true => {
                let detail = "the word has turns of a scramble, which are not saved as a macro";
                Err(Error::new(code::NAMED_OBJECT_INVALID, detail))
            }
            false => Ok(()),
        }
    }

    /// Whether a recording leaves `invocation` out: the staging of a scramble, its preview and its commit are not the
    /// solver's work.
    pub(super) fn scrambles(&self, invocation: &Invocation) -> bool {
        match invocation.row.as_str() {
            SCRAMBLE_ROW | JUMBLE_SCRAMBLE_ROW => true,
            "operation.preview" => {
                (invocation.args.get("draft") == Some(&draft_ref()) && self.staged_scramble().is_some())
                    || invocation.args.get("draft") == Some(&jumble_scramble_draft())
            }
            "operation.execute" => {
                let id = nat(invocation.args.get("preview"));
                let shown = self.preview().filter(|preview| Some(preview.id) == id);
                shown.is_some_and(|preview| matches!(preview.origin, Some(Origin::Scramble(_))))
            }
            JUMBLE_WORD_ROW => {
                let id = nat(invocation.args.get(PREVIEW));
                let shown = self.word_preview().filter(|preview| Some(preview.id) == id);
                shown.is_some_and(|preview| matches!(preview.origin, Some(Origin::Scramble(_))))
                    || invocation.args.get("letters") == Some(&jumble_scramble_letters())
            }
            _ => false,
        }
    }
}
