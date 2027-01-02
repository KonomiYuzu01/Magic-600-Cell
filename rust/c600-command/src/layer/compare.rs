//! What the engine says of the solver's own macros (K2 P6.22 and P6.23; H-08; U3-083, U5-021, U6-031/2; draft): two of them
//! side by side, and whether saved ones still are what their records say. All three rows are queries that run as jobs.
//!
//! - `macro.compare {macros}` of two macros: the turns, the effect by orbit and the sockets of each, and whether the two do
//!   the same ([`compared`]). `same_effect` is only true when each sticker of the whole puzzle goes the same way, which the
//!   kernel found by playing both words; equal orbits, counts or turns say less, and each has a name of its own.
//! - `macro.library.check {macros}`, for up to [`MACROS`] of them: whether each word still has the effect that its record
//!   names ([`judged`]). A record keeps no list of moved stickers. It names its effect by the model and by the digest and the
//!   number of its turns, which give one effect and no other. So a check reads the turns that stand, holds them against
//!   that digest, and has the kernel play them.
//! - `macro.reference.check {macro, transform}`: whether a variant ([`super::variants`]) still is what the macro that its source
//!   pins and the transform that is asked about give ([`claimed`]).
//!
//! **Three answers and no fourth.** A check says `passed`, `failed` or `unchecked` of each macro, the last two with the
//! reason. What this file cannot judge, a word of the twist menu, another model or a source that no longer stands, is
//! `unchecked` and never one of the others. No answer sums up several macros but by the three counts, and a check that passed
//! says nothing about what the macro is good for.
//!
//! **Whose choice it is.** The solver names every macro. Nothing here reads the state, a target or a role, and nothing orders,
//! marks or recommends: two macros stand in the order in which they were named, and the orbits in that of their numbers.
//!
//! **One version.** Each row takes the macro that stands at the version it names, and no answer outlives it: once one of
//! the macros or of their lists of sockets has another version, [`CommandLayer::macro_checked`] has no answer.
//!
//! All three are the solver's hand alone, with Jumble off. The newest ask of a row takes the place of one that still runs;
//! the other two rows run beside it, one after the other. A commit leaves them as they are, since a turn changes nothing
//! that they read; a session that begins anew ends them, as it ends every job.

use std::sync::atomic::{AtomicBool, Ordering};

use c600_jumble::{levels, rigid, Context};
use c600_kernel::{Effect, Kernel};

use super::computing::Stop;
use super::library::{of_this_puzzle, read_macro, MacroRevisionRef};
use super::sockets::Socket;
use super::variants::{Variant, TRANSFORM};
use super::*;
use crate::macros::OTHER_CONTRACTS;

pub const COMPARE: &str = "macro.compare";
pub const LIBRARY: &str = "macro.library.check";
pub const VARIANT: &str = "macro.reference.check";
/// The most macros of one `macro.library.check`. A longer shelf is asked about in parts, and each answer counts its own.
pub const MACROS: usize = 1_000;

pub(super) fn row(id: &str) -> bool {
    matches!(id, COMPARE | LIBRARY | VARIANT)
}

/// Reads the form of H-08's `MacroRevisionRefs`: one macro or more, each at its version.
pub(crate) fn references(value: &Value) -> Option<Vec<MacroRevisionRef>> {
    let named: Vec<_> = value.as_array()?.iter().map(MacroRevisionRef::from_json).collect::<Option<_>>()?;
    (!named.is_empty()).then_some(named)
}

/// A macro as it stood when the row was pressed. It shares the record's value, so no turn is copied for it.
struct Subject {
    reference: MacroRevisionRef,
    value: Arc<RecordValue>,
    sockets: Vec<Socket>,
}

impl Subject {
    /// The name that its record has.
    fn name(&self) -> &str {
        &self.reference.record[MACRO_PREFIX.len()..]
    }
}

/// A variant and what it is held against.
struct Claim {
    subject: Subject,
    /// The macro that its source pins.
    of: MacroRevisionRef,
    /// The transform that was asked about, in the form of a source, and whether the source names just that one.
    transform: Value,
    named: bool,
    rotation: u16,
    /// The turns of the source, and the word that the rotation carries to the variant; or why they cannot be had.
    from: Result<[Vec<i64>; 2], Error>,
    exact: Option<Arc<Context>>,
}

enum Work {
    Compare([Subject; 2]),
    Library(Vec<Subject>),
    Variant(Box<Claim>),
}

/// The records that an answer rests on, each with its version.
type Basis = Vec<(String, u64)>;

// ----- the job -----

/// The layer's half of a job.
pub(super) struct Checking {
    row: &'static str,
    stop: Stop,
    basis: Basis,
    /// The computation, until somebody takes it.
    job: Option<MacroCheckJob>,
}

impl Checking {
    pub(super) fn row(&self) -> &'static str {
        self.row
    }

    pub(super) fn runs(&self) -> bool {
        self.job.is_none()
    }
}

/// The newest answer of a row, with its job and what it rests on.
pub(super) struct Answered {
    job: u64,
    answer: Value,
    basis: Basis,
}

/// The computation of one job: it reads the model and the macros that it holds, and nothing else.
pub struct MacroCheckJob {
    stopped: Arc<AtomicBool>,
    kernel: Arc<Kernel>,
    work: Work,
}

/// What a computation gave, for [`CommandLayer::finish_macro_check`].
pub struct BuiltMacroCheck {
    stopped: Arc<AtomicBool>,
    made: Result<Value, Error>,
}

impl MacroCheckJob {
    /// The answer for a computation that never came back: the job fails with `KN5:resource_limit.engine_lost`.
    pub fn lost(&self, detail: &str) -> BuiltMacroCheck {
        BuiltMacroCheck { stopped: Arc::clone(&self.stopped), made: Err(Error::new(code::ENGINE_LOST, detail)) }
    }

    /// Computes the answer. One that was let go of stops before its next turn.
    pub fn run(self) -> BuiltMacroCheck {
        let given_up = self.lost("the check was given up");
        let player = Player { kernel: &self.kernel, stopped: &self.stopped };
        let made = match &self.work {
            Work::Compare(two) => compared(&player, two),
            Work::Library(macros) => shelf(&player, macros),
            Work::Variant(claim) => claimed(&player, claim),
        };
        match made.transpose() {
            Some(made) => BuiltMacroCheck { made, ..given_up },
            None => given_up,
        }
    }
}

/// Plays words of the solver's for one job.
struct Player<'a> {
    kernel: &'a Kernel,
    stopped: &'a AtomicBool,
}

impl Player<'_> {
    /// What `letters` do together, or `None` once nobody waits for it. A letter that is no turn of the puzzle is an error.
    fn plays(&self, letters: &[i64]) -> Result<Option<Effect>, Error> {
        let step = |turns: &[i64]| {
            let moves = turns.iter().copied().map(Value::Int).collect();
            json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(moves))])
        };
        let recipe = self.kernel.recipe(&Value::Array(letters.chunks(WORD_CHUNK).map(step).collect()))?;
        let played = self.kernel.play_while(recipe, &mut || !self.stopped.load(Ordering::Relaxed));
        Ok(played.map_err(kernel_error)?.map(c600_kernel::Played::into_effect))
    }
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn object(members: Vec<(&'static str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

fn or_null(value: Option<Value>) -> Value {
    value.unwrap_or(Value::Null)
}

/// Where each sticker goes that a word carries elsewhere, by the numbers of the stickers.
type Pairs = Vec<(i32, i32)>;

fn pairs(effect: &Effect) -> Pairs {
    effect.source().iter().copied().zip(effect.destination().iter().copied()).collect()
}

/// Whether `second` carries back every sticker that `first` carries elsewhere, and no other.
fn undoes(first: &Pairs, second: &Pairs) -> bool {
    let mut back: Pairs = first.iter().map(|&(from, to)| (to, from)).collect();
    back.sort_unstable();
    back == *second
}

/// The answer of `macro.compare`, `{"macros": [macro, macro], "same_effect", "undoes", "same_turns", "orbits": [{"orbit",
/// "same", "undoes"}, ...]}`.
///
/// A macro is `{"macro", "name", "turns", "literal", "net_sha256", "moved_pieces", "moved_stickers", "support", "sockets"}`, in
/// the order in which the solver named the two. `same_effect` says that both carry every sticker of the puzzle to the same
/// place, `undoes` that the one carries back what the other carries away, and `same_turns` that the words are the same
/// letter by letter. `orbits` has each orbit that one of them moves, in rising order, with the first two for its stickers alone:
/// what holds in one orbit says nothing of the others.
fn compared(player: &Player<'_>, two: &[Subject; 2]) -> Result<Option<Value>, Error> {
    let mut played = Vec::with_capacity(2);
    for subject in two {
        let read = read_macro(&subject.value)?;
        of_this_puzzle(&read, player.kernel)?;
        let Some(effect) = player.plays(&read.letters)? else { return Ok(None) };
        played.push((read, effect));
    }
    let [(one, first), (other, second)] = &played[..] else { unreachable!("two were played") };
    let row = |subject: &Subject, read: &Macro, effect: &Effect| {
        json::object([
            ("literal", text(&read.literal)),
            ("macro", subject.reference.to_json()),
            ("moved_pieces", Value::Int(effect.moved_pieces as i64)),
            ("moved_stickers", Value::Int(effect.moved_stickers() as i64)),
            ("name", text(subject.name())),
            ("net_sha256", text(&effect.net_sha256)),
            ("sockets", Value::Array(subject.sockets.iter().map(Socket::to_json).collect())),
            ("support", rows_json(&effect.support)),
            ("turns", Value::Int(read.length as i64)),
        ])
    };
    let whole = [pairs(first), pairs(second)];
    let (places, orbits) = (player.kernel.slot_positions(), player.kernel.position_orbits());
    let inside = |orbit: i32| {
        let of = |(from, _): &&(i32, i32)| orbits[places[*from as usize] as usize] == orbit;
        whole.each_ref().map(|pairs| pairs.iter().filter(of).copied().collect::<Pairs>())
    };
    let moved: BTreeSet<i32> = first.support.iter().chain(&second.support).map(|row| row.orbit).collect();
    let by_orbit = moved.into_iter().map(|orbit| {
        let [one, other] = inside(orbit);
        json::object([
            ("orbit", Value::Int(orbit.into())),
            ("same", Value::Bool(one == other)),
            ("undoes", Value::Bool(undoes(&one, &other))),
        ])
    });
    Ok(Some(json::object([
        ("macros", Value::Array(vec![row(&two[0], one, first), row(&two[1], other, second)])),
        ("orbits", Value::Array(by_orbit.collect())),
        ("same_effect", Value::Bool(whole[0] == whole[1])),
        ("same_turns", Value::Bool(one.letters == other.letters)),
        ("undoes", Value::Bool(undoes(&whole[0], &whole[1]))),
    ])))
}

/// What a check says of one macro.
#[derive(Clone, Debug)]
enum Verdict {
    Passed,
    Failed(Error),
    Unchecked(Error),
}

impl Verdict {
    fn name(&self) -> &'static str {
        match self {
            Verdict::Passed => "passed",
            Verdict::Failed(_) => "failed",
            Verdict::Unchecked(_) => "unchecked",
        }
    }

    /// `{"status", "code", "reason"}`, the last two null of one that passed.
    fn told(&self) -> [(&'static str, Value); 3] {
        let why = match self {
            Verdict::Passed => None,
            Verdict::Failed(why) | Verdict::Unchecked(why) => Some(why),
        };
        let code = why.map(|why| text(why.code));
        [("code", or_null(code)), ("reason", or_null(why.map(|why| text(&why.detail)))), ("status", text(self.name()))]
    }
}

/// The word and the effect of a macro, as far as they are known, with what the check says of it.
struct Judged {
    verdict: Verdict,
    read: Option<Macro>,
    effect: Option<Effect>,
}

/// Whether the word of `subject` still has the effect that its record names. It `passed` when the turns that stand are
/// those of the record's digest and number, under the record's own name, and the kernel played all of them as one word of its
/// model. A record that gives no such word `failed`. `None` once nobody waits for it.
fn judged(player: &Player<'_>, subject: &Subject) -> Result<Option<Judged>, Error> {
    let without = |verdict, read| Ok(Some(Judged { verdict, read, effect: None }));
    let wrong = |code, detail: &str| Verdict::Failed(Error::new(code, detail));
    let read = match Macro::read(&subject.value.payload) {
        Ok(read) => read,
        Err(why) if why == OTHER_CONTRACTS => {
            return without(Verdict::Unchecked(Error::new(code::KEY_CONTRACT_MISMATCH, why)), None)
        }
        Err(why) => return without(wrong(code::NAMED_OBJECT_INVALID, why), None),
    };
    if let Err(error) = of_this_puzzle(&read, player.kernel) {
        return without(Verdict::Unchecked(error), Some(read));
    }
    if read.name != subject.name() {
        return without(wrong(code::NAMED_OBJECT_INVALID, "the record of the macro has another name"), Some(read));
    }
    let effect = match player.plays(&read.letters) {
        Ok(Some(effect)) => effect,
        Ok(None) => return Ok(None),
        Err(error) => return without(Verdict::Failed(error), Some(read)),
    };
    let same = effect.expansion_sha256 == read.literal && effect.primitive_count as u64 == read.length;
    let verdict = match same {
        true => Verdict::Passed,
        false => wrong(CERTIFICATE, "the turns that were played are not the ones that the record names"),
    };
    Ok(Some(Judged { verdict, read: Some(read), effect: Some(effect) }))
}

impl Judged {
    /// The members that both checks say of a macro. What is not known is null.
    fn told(&self, subject: &Subject) -> Vec<(&'static str, Value)> {
        let (read, effect) = (self.read.as_ref(), self.effect.as_ref());
        let mut told = vec![
            ("literal", or_null(read.map(|read| text(&read.literal)))),
            ("macro", subject.reference.to_json()),
            ("name", text(subject.name())),
            ("net_sha256", or_null(effect.map(|effect| text(&effect.net_sha256)))),
            ("support", or_null(effect.map(|effect| rows_json(&effect.support)))),
            ("turns", or_null(read.map(|read| Value::Int(read.length as i64)))),
        ];
        told.extend(self.verdict.told());
        told
    }
}

/// The answer of `macro.library.check`, `{"macros": [macro, ...], "passed", "failed", "unchecked"}`: each macro in the order
/// in which it was named, `{"macro", "name", "status", "code", "reason", "turns", "literal", "net_sha256", "support"}`, and how many
/// there are of each status.
fn shelf(player: &Player<'_>, macros: &[Subject]) -> Result<Option<Value>, Error> {
    let (mut rows, mut counts) = (Vec::with_capacity(macros.len()), BTreeMap::new());
    for subject in macros {
        let Some(judged) = judged(player, subject)? else { return Ok(None) };
        *counts.entry(judged.verdict.name()).or_insert(0) += 1;
        rows.push(object(judged.told(subject)));
    }
    let count = |status: &'static str| (status, Value::Int(counts.get(status).copied().unwrap_or(0)));
    Ok(Some(json::object([("macros", Value::Array(rows)), count("passed"), count("failed"), count("unchecked")])))
}

/// The answer of `macro.reference.check`: the members of [`Judged::told`] with `of`, the macro that the source pins;
/// `transform`, what was asked about, in the form of a source; `named`, whether the source names just that transform;
/// `expected_turns`, how many turns the two give; and `same_turns` and `same_effect`, whether the variant has those turns, and
/// whether it does what they do. What is not known is null.
///
/// It `passed` when the turns are the same, and of a turned copy when its effect also is the source's, carried by the
/// rotation. A variant with other turns `failed`, also where they do the same: then `same_effect` says so. Where the source
/// does not stand as it is pinned any more, nobody can say, and the variant is `unchecked`.
fn claimed(player: &Player<'_>, claim: &Claim) -> Result<Option<Value>, Error> {
    let Some(mut judged) = judged(player, &claim.subject)? else { return Ok(None) };
    let (mut expected_turns, mut same_turns, mut same_effect) = (None, None, None);
    if let (Verdict::Passed, Some(read), Some(effect)) = (&judged.verdict, &judged.read, &judged.effect) {
        let theirs = match expected(claim).and_then(|word| Ok((player.plays(&word)?, word))) {
            Ok((None, _)) => return Ok(None),
            Ok((Some(effect), word)) => Ok((effect, word)),
            Err(error) => Err(error),
        };
        judged.verdict = match theirs {
            Err(error) => Verdict::Unchecked(error),
            Ok((theirs, word)) => {
                let (turns, does) = (word == read.letters, pairs(&theirs) == pairs(effect));
                expected_turns = Some(Value::Int(word.len() as i64));
                (same_turns, same_effect) = (Some(Value::Bool(turns)), Some(Value::Bool(does)));
                let carried = if turns { carried(player, claim, effect)? } else { Some(true) };
                let Some(carried) = carried else { return Ok(None) };
                let failed = |detail: &str| Verdict::Failed(Error::new(CERTIFICATE, detail));
                match (turns, carried) {
                    (true, true) => Verdict::Passed,
                    (true, false) => failed("the copy does something else than the macro that it was made from"),
                    (false, _) => failed("the turns of the macro are not those that its source and the transform give"),
                }
            }
        };
    }
    let mut told = judged.told(&claim.subject);
    told.extend([
        ("expected_turns", or_null(expected_turns)),
        ("named", Value::Bool(claim.named)),
        ("of", claim.of.to_json()),
        ("same_effect", or_null(same_effect)),
        ("same_turns", or_null(same_turns)),
        (TRANSFORM, claim.transform.clone()),
    ]);
    Ok(Some(object(told)))
}

/// The turns that the source and the transform of `claim` give.
fn expected(claim: &Claim) -> Result<Vec<i64>, Error> {
    let [_, word] = claim.from.as_ref().map_err(Error::clone)?;
    match (&claim.exact, claim.rotation) {
        (_, 0) => Ok(word.clone()),
        (Some(exact), rotation) => {
            rigid::copy_word(exact, word, rotation).map_err(|error| Error::new(CERTIFICATE, error.0))
        }
        (None, _) => Err(Error::new(code::ROW_NOT_BUILT, "a turned copy needs the host's pinned twist menu")),
    }
}

/// Whether `copy` is the effect of the source of `claim`, carried by its rotation, which the kernel and the exact model say
/// apart from the turns. Without a rotation there is nothing to carry.
fn carried(player: &Player<'_>, claim: &Claim, copy: &Effect) -> Result<Option<bool>, Error> {
    let (Ok([source, _]), Some(exact), 1..) = (&claim.from, &claim.exact, claim.rotation) else {
        return Ok(Some(true));
    };
    let broken = |error: c600_jumble::state::EngineError| Error::new(CERTIFICATE, error.0);
    let Some(original) = player.plays(source)? else { return Ok(None) };
    let tables = levels::tables(exact).map_err(broken)?;
    rigid::is_copy(exact, &tables, &original, copy, claim.rotation).map_err(broken).map(Some)
}

// ----- the layer -----

impl<S: Store> CommandLayer<S> {
    /// The turns are those of 600-cell-Full.
    pub(super) fn compare_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The checks of the arguments of a row of this file, which read no turn.
    pub(super) fn check_compare(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            COMPARE | LIBRARY => self.subjects(id, args).map(drop),
            VARIANT => self.variant_of(args).map(drop),
            _ => Ok(()),
        }
    }

    fn subject(&self, reference: MacroRevisionRef) -> Result<Subject, Error> {
        let value = Arc::clone(self.macro_at(&reference)?);
        let sockets = self.macro_sockets(&reference.record);
        Ok(Subject { reference, value, sockets })
    }

    /// The macros that `args` name, each once and at the version that stands.
    fn subjects(&self, id: &str, args: &Value) -> Result<Vec<Subject>, Error> {
        let (most, detail) = match id {
            COMPARE => (2, "two macros are compared, each at its version".to_owned()),
            _ => (MACROS, format!("a check takes 1 to {MACROS} macros, each once and at its version")),
        };
        let named = args.get("macros").and_then(references).filter(|named| {
            let records: BTreeSet<&str> = named.iter().map(|one| &*one.record).collect();
            records.len() == named.len() && named.len() <= most && (id != COMPARE || named.len() == 2)
        });
        let named = named.ok_or_else(|| Error::new(code::ARGUMENT_FORM, detail))?;
        named.into_iter().map(|reference| self.subject(reference)).collect()
    }

    /// The variant that `args` name, what its source says, and what it is asked about as. The transform is one that
    /// `macro.variant.create` takes, or that of its own source, as the library tells it ([`LibraryMacro::origin`]).
    fn variant_of(&self, args: &Value) -> Result<(Subject, Variant, Variant), Error> {
        let form = |detail: &str| Error::new(code::ARGUMENT_FORM, detail);
        let reference = args.get("macro").and_then(MacroRevisionRef::from_json);
        let reference = reference.ok_or_else(|| form("a macro is named by its record and its version"))?;
        let subject = self.subject(reference)?;
        let source = subject.value.payload.get("source").and_then(Variant::read);
        let source = source.ok_or_else(|| {
            let detail = format!("`{}` names no macro that it was made from", subject.name());
            Error::new(code::NAMED_OBJECT_INVALID, detail)
        })?;
        let asked = args.get(TRANSFORM).ok_or_else(|| form("a check of a variant takes a transform"))?;
        let claimed = match asked == source.transform() {
            true => source.clone(),
            false => self.transformed(source.of().clone(), asked)?,
        };
        Ok((subject, source, claimed))
    }

    /// Queues the job of `invocation`, in the place of an older one of the same row.
    pub(super) fn compare_row(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
    ) -> Result<(Option<u64>, Status), Error> {
        self.compare_gate()?;
        let args = &invocation.args;
        let (row, work, more) = match invocation.row.as_str() {
            COMPARE => {
                let two = self.subjects(COMPARE, args)?.try_into().ok().expect("the form has two");
                (COMPARE, Work::Compare(two), Vec::new())
            }
            LIBRARY => (LIBRARY, Work::Library(self.subjects(LIBRARY, args)?), Vec::new()),
            _ => {
                let (subject, source, claimed) = self.variant_of(args)?;
                let (claim, records) = self.claim(subject, &source, &claimed);
                (VARIANT, Work::Variant(Box::new(claim)), records)
            }
        };
        self.exclusive_free()?;
        self.end_macro_check(row, CancelReason::Superseded(invocation.command.clone()));
        let macro_of = |subject: &Subject| subject.reference.record.clone();
        let mut rests_on = match &work {
            Work::Compare(two) => two.iter().map(|one| format!("{}{}", sockets::PREFIX, one.name())).collect(),
            Work::Library(_) | Work::Variant(_) => Vec::new(),
        };
        match &work {
            Work::Compare(two) => rests_on.extend(two.iter().map(macro_of)),
            Work::Library(macros) => rests_on.extend(macros.iter().map(macro_of)),
            Work::Variant(claim) => rests_on.extend([macro_of(&claim.subject)].into_iter().chain(more)),
        }
        let basis =
            rests_on.into_iter().map(|name| (self.version_of(&name), name)).map(|(n, name)| (name, n)).collect();
        let (id, stopped) = (self.next_job(), Arc::default());
        let stop = Stop(Arc::clone(&stopped));
        let job = Some(MacroCheckJob { stopped, kernel: Arc::clone(&self.kernel), work });
        let kind = JobKind::Macros(Box::new(Checking { row, stop, basis, job }));
        let (command, scope) = (invocation.command.clone(), caller.scope());
        self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// What is held against `subject`, whose source is `source`, when it is asked about as `claimed`, and the records that
    /// this reads.
    fn claim(&self, subject: Subject, source: &Variant, claimed: &Variant) -> (Claim, Vec<String>) {
        let words =
            || Ok([self.parts_word(&[source.of().to_json()], false)?.0, self.parts_word(claimed.items(), false)?.0]);
        let claim = Claim {
            subject,
            of: MacroRevisionRef { record: source.of().record.clone(), version: source.of().version },
            transform: claimed.transform().clone(),
            named: claimed.transform() == source.transform(),
            rotation: claimed.rotation(),
            from: words(),
            exact: self.twists.as_ref().map(|twists| Arc::clone(&twists.context)),
        };
        let records = claimed.items().iter().filter_map(|item| item.get("record")?.as_str().map(str::to_owned));
        (claim, records.collect())
    }

    fn version_of(&self, record: &str) -> u64 {
        self.records.get(record).map_or(0, |held| held.version)
    }

    /// The answer of `job`, with its row, while it is the newest one of the row and everything that it rests on stands at the
    /// version that it was made from.
    pub fn macro_checked(&self, job: u64) -> Option<(&'static str, &Value)> {
        let (row, newest) = self.macro_checks.iter().find(|(_, newest)| newest.job == job)?;
        let stands = newest.basis.iter().all(|(record, version)| self.version_of(record) == *version);
        stands.then_some((*row, &newest.answer))
    }

    /// Hands out the oldest job that waits, while none of them is computed, for the host to run it on a worker and to report
    /// it with [`CommandLayer::finish_macro_check`].
    pub fn take_macro_check(&mut self) -> Option<MacroCheckJob> {
        let mut own = self.jobs.iter_mut().filter_map(|job| match &mut job.kind {
            JobKind::Macros(check) => Some(&mut check.job),
            _ => None,
        });
        // One that is computed stands before those that wait.
        let job = own.next()?.take()?;
        self.generation += 1;
        Some(job)
    }

    /// Takes in what a worker computed and settles the job's receipt, which is the answer. The result of a job that
    /// ended meanwhile changes nothing (`None`).
    pub fn finish_macro_check(&mut self, built: BuiltMacroCheck) -> Option<Receipt> {
        let of = |job: &Job| matches!(&job.kind, JobKind::Macros(own) if Arc::ptr_eq(&own.stop.0, &built.stopped));
        let job = self.jobs.iter().position(of).and_then(|at| self.jobs.remove(at))?;
        let JobKind::Macros(check) = &job.kind else { unreachable!("the position names such a job") };
        let status = match built.made {
            Ok(answer) => {
                let result = ResultRef { job: Some(job.id), digest: digest(&answer) };
                let (row, basis) = (check.row, check.basis.clone());
                self.macro_checks.insert(row, Answered { job: job.id, answer, basis });
                let revision = self.revision.clone();
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result: Some(result) })
            }
            Err(error) => Status::Failed(error),
        };
        self.settle_job(&job, status);
        self.generation += 1;
        self.receipts.get(&(job.scope, job.command)).map(|record| record.receipt.clone())
    }

    /// Ends the job of `row` that waits or runs, if there is one.
    fn end_macro_check(&mut self, row: &str, reason: CancelReason) {
        let of = |job: &Job| matches!(&job.kind, JobKind::Macros(check) if check.row == row);
        let Some(at) = self.jobs.iter().position(of) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        self.settle_job(&job, Status::Cancelled(reason));
        self.generation += 1;
    }
}
