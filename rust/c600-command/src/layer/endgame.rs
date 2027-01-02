//! The last buffer (K2 P6.26; the owner's rulings of 2 and 3 October 2026; draft): the four constructions of 0.4's
//! `endgame_library.py`, for the values that the solver names.
//!
//! | Family | Values | Stars | In its orbit, and nowhere else there |
//! |---|---|---|---|
//! | `placement-star` | x, q | S(x, q) | carries A to B, B to x and x to A |
//! | `transfer` | x, q | S(x, q) S(x, 1)⁻¹ | turns the piece at B by q and the piece at x by q⁻¹ |
//! | `buffer-a` | x, q | S(x, 1) S(x, q) S(x, 1) | turns the piece at A by q and the piece at B by q⁻¹ |
//! | `final-b` | x, q, y, r | the commutator of two transfers | turns the piece at B by q r q⁻¹ r⁻¹ |
//!
//! A and B are the two buffers of the orbit, x and y two other positions of it, and S(x, q) the star of the kernel's
//! execution tree whose third piece stands at x, turned by q. A star is `{"kind": "star", "orbit", "node", "sign"}`, as every
//! draft takes it, and the kernel expands it.
//!
//! **An element** q is a list: the number i in it stands for the sticker that the turning carries to sticker `q[i]`. The
//! stickers of a position have a fixed order, its **frame** ([`FRAMES`]): the star's own at A and B, and that of the first node
//! of the tree at every other position. 0.4 had the same order (`transported_frames.py`), and the kernel's tree holds it,
//! so nothing is stored a second time; `tests/endgame.rs` compares it with the digests of 0.4.
//!
//! **Whose choice it is.** The solver names the family and every value, and such a construction is the solver's own macro
//! (owner, 3 October 2026). [`CommandLayer::endgame_choices`] lists every element of the group at a position, in the order of
//! their numbers, which says nothing else: none is marked, left out, or said to fit. No function here reads the state, the
//! target or a role, so the same values have the same answer at every moment. What a construction would do to the puzzle
//! as it stands, and whether the locks let it, is what `operation.preview` says of its stars.
//!
//! - `endgame.choices {family, position}`: `completed` with the digest of what the host reads by the same arguments.
//! - `endgame.check {family, parameters}`: a job. The kernel plays the whole word, and the answer says what it does in the
//!   whole puzzle ([`checked`]). It fails where the word does not do what its family says. The newest ask takes the place of one that still runs.
//! - `endgame.configure {family, parameters}`: keeps the values of one family in `endgame/<family>`, one step of the desk's
//!   history. It keeps no word and no result of a check.
//!
//! All three are the solver's hand alone, with Jumble off. What the host reads beside them ([`CommandLayer::endgame_choices`],
//! [`CommandLayer::endgame_word`], [`CommandLayer::endgame_values`]) speaks of the model and the kept values alone, and answers
//! with Jumble on too. A commit or a reset ends a check that still runs, as it ends every job. The kept values come
//! along into a practice copy with the macros ([`super::things`]).

use std::sync::atomic::{AtomicBool, Ordering};

use super::computing::Stop;
use super::*;

pub const CONFIGURE: &str = "endgame.configure";
pub const CHOICES: &str = "endgame.choices";
pub const CHECK: &str = "endgame.check";
/// The prefix of the records that keep the values, `endgame/<family>`.
pub const PREFIX: &str = "endgame/";
/// The rows that write under it.
pub(super) const WRITERS: [&str; 1] = [CONFIGURE];
/// The name of the order of the stickers at each position, as 0.4 gave it.
pub const FRAMES: &str = "retained-first-frame-v1";
/// The most letters of a page of a construction's word ([`CommandLayer::endgame_word`]).
pub const LETTERS: usize = 8_000;

pub(super) fn row(id: &str) -> bool {
    matches!(id, CONFIGURE | CHOICES | CHECK)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    PlacementStar,
    Transfer,
    BufferA,
    FinalB,
}

impl Family {
    /// In the order of 0.4's library.
    pub const ALL: [Family; 4] = [Family::PlacementStar, Family::Transfer, Family::BufferA, Family::FinalB];

    pub fn name(self) -> &'static str {
        match self {
            Family::PlacementStar => "placement-star",
            Family::Transfer => "transfer",
            Family::BufferA => "buffer-a",
            Family::FinalB => "final-b",
        }
    }

    /// Reads H-08's `FamilyId`.
    pub(crate) fn named(value: &Value) -> Option<Family> {
        let name = value.as_str()?;
        Family::ALL.into_iter().find(|family| family.name() == name)
    }

    /// The names of its values, in the order in which the solver names them.
    fn values(self) -> &'static [&'static str] {
        match self {
            Family::FinalB => &["x", "q", "y", "r"],
            _ => &["x", "q"],
        }
    }
}

/// Whether `value` has the form of H-08's `ExactFamilyParameters`: positions for `x` and `y` and lists of numbers for `q` and
/// `r`. Which of them a family takes, and whether they name something, is checked after the forms.
pub(crate) fn is_parameters(value: &Value) -> bool {
    let place = |value: &Value| value.as_i64().is_some_and(|n| (0..c600_kernel::PIECES as i64).contains(&n));
    value.as_object().is_some_and(|fields| {
        fields.iter().all(|(name, value)| match name.as_str() {
            "x" | "y" => place(value),
            "q" | "r" => element(value).is_some(),
            _ => false,
        })
    })
}

/// An element of a position's orientation group: where it carries each sticker of the frame.
type Element = Vec<usize>;

fn element(value: &Value) -> Option<Element> {
    value.as_array()?.iter().map(|n| usize::try_from(n.as_i64()?).ok()).collect()
}

fn numbers(values: impl IntoIterator<Item = usize>) -> Value {
    Value::Array(values.into_iter().map(|n| Value::Int(n as i64)).collect())
}

/// First `a`, then `b`.
fn then(a: &[usize], b: &[usize]) -> Element {
    a.iter().map(|&i| b[i]).collect()
}

fn inverse(a: &[usize]) -> Element {
    let mut back = vec![0; a.len()];
    a.iter().enumerate().for_each(|(i, &j)| back[j] = i);
    back
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

/// A position beside the buffers, with its stickers in their fixed order and the star for each element of its group.
struct Place {
    orbit: usize,
    position: i64,
    frame: Vec<i32>,
    stars: BTreeMap<Element, usize>,
}

impl Place {
    fn of(kernel: &Kernel, position: i64) -> Result<Place, Error> {
        let orbit = usize::try_from(position).ok().and_then(|at| kernel.position_orbits().get(at));
        let orbit = orbit.ok_or_else(|| invalid(format!("no position {position}")))?;
        let orbit = usize::try_from(*orbit).map_err(|_| invalid("the centre of a cell does not move"))?;
        let nodes = kernel.setup_nodes(orbit as i64, position)?;
        let frame_of = |node: usize| kernel.star_frame(orbit, node).expect("the tree has its nodes");
        let first = *nodes.first().ok_or_else(|| {
            invalid(format!("position {position} is a buffer of O{orbit}: name another position of the orbit"))
        })?;
        let frame = frame_of(first).to_vec();
        let mut stars = BTreeMap::new();
        for node in nodes {
            let at = |slot: &i32| frame.iter().position(|held| held == slot);
            let element: Option<Element> = frame_of(node).iter().map(at).collect();
            if element.is_none_or(|element| stars.insert(element, node).is_some()) {
                let detail = format!("the stars of O{orbit} do not give each turning at position {position} once");
                return Err(Error::new(CERTIFICATE, detail));
            }
        }
        Ok(Place { orbit, position, frame, stars })
    }

    /// The position `name` and the element `turn` of `parameters`.
    fn named(kernel: &Kernel, parameters: &Value, name: &str, turn: &str) -> Result<(Place, Element), Error> {
        let form = || Error::new(code::ARGUMENT_FORM, format!("`{name}` is a position and `{turn}` a list of numbers"));
        let place = Place::of(kernel, parameters.get(name).and_then(Value::as_i64).ok_or_else(form)?)?;
        let element = parameters.get(turn).and_then(element).ok_or_else(form)?;
        if !place.stars.contains_key(&element) {
            let detail = format!("`{turn}` is no element of the orientation group of O{}", place.orbit);
            return Err(invalid(detail));
        }
        Ok((place, element))
    }

    fn star(&self, element: &[usize], sign: i64) -> (usize, i64) {
        (self.stars[element], sign)
    }

    fn identity(&self) -> Element {
        (0..self.frame.len()).collect()
    }

    /// The two stars of a transfer by `element`.
    fn transfer(&self, element: &[usize]) -> [(usize, i64); 2] {
        [self.star(element, 1), self.star(&self.identity(), -1)]
    }
}

/// One construction with every value named.
struct Construction {
    family: Family,
    orbit: usize,
    parameters: Value,
    /// What `final-b` turns the piece at B by.
    result: Option<Element>,
    /// The nodes of its stars with their signs.
    stars: Vec<(usize, i64)>,
    /// What it does in its orbit: where each sticker that it carries elsewhere goes.
    expected: BTreeMap<i32, i32>,
}

impl Construction {
    fn of(kernel: &Kernel, family: &Value, parameters: &Value) -> Result<Construction, Error> {
        let family = Family::named(family).ok_or_else(|| {
            let names = Family::ALL.map(Family::name).join("`, `");
            Error::new(code::ARGUMENT_FORM, format!("a family is one of `{names}`"))
        })?;
        let values = family.values();
        let named = parameters
            .as_object()
            .is_some_and(|fields| fields.len() == values.len() && values.iter().all(|name| fields.contains_key(*name)));
        if !named {
            let detail = format!("`{}` takes exactly the values {}", family.name(), values.join(", "));
            return Err(Error::new(code::ARGUMENT_FORM, detail));
        }
        let (x, q) = Place::named(kernel, parameters, "x", "q")?;
        let [a, b] = kernel.buffer_frames(x.orbit).expect("the orbit has a tree");
        let turned = |frame: &[i32], by: &[usize]| by.iter().map(|&i| frame[i]).collect::<Vec<_>>();
        let (one, mut expected, mut result) = (x.identity(), BTreeMap::new(), None);
        let mut carries = |from: &[i32], to: &[i32]| {
            expected.extend(from.iter().copied().zip(to.iter().copied()).filter(|(from, to)| from != to));
        };
        let stars = match family {
            Family::PlacementStar => {
                let third = turned(&x.frame, &q);
                carries(a, b);
                carries(b, &third);
                carries(&third, a);
                vec![x.star(&q, 1)]
            }
            Family::Transfer => {
                carries(&x.frame, &turned(&x.frame, &inverse(&q)));
                carries(b, &turned(b, &q));
                x.transfer(&q).to_vec()
            }
            Family::BufferA => {
                carries(a, &turned(a, &q));
                carries(b, &turned(b, &inverse(&q)));
                vec![x.star(&one, 1), x.star(&q, 1), x.star(&one, 1)]
            }
            Family::FinalB => {
                let (y, r) = Place::named(kernel, parameters, "y", "r")?;
                if y.orbit != x.orbit || y.position == x.position {
                    return Err(invalid("`x` and `y` are two positions of one orbit"));
                }
                let by = then(&then(&then(&q, &r), &inverse(&q)), &inverse(&r));
                carries(b, &turned(b, &by));
                result = Some(by);
                let (first, second) = (x.transfer(&q), y.transfer(&r));
                let undone = |transfer: [(usize, i64); 2]| transfer.map(|(node, sign)| (node, -sign)).into_iter().rev();
                first.into_iter().chain(second).chain(undone(first)).chain(undone(second)).collect()
            }
        };
        Ok(Construction { family, orbit: x.orbit, parameters: parameters.clone(), result, stars, expected })
    }

    /// Its stars, as a draft takes them.
    fn stars(&self) -> Value {
        let star = |&(node, sign): &(usize, i64)| {
            json::object([
                ("kind", Value::String("star".into())),
                ("node", Value::Int(node as i64)),
                ("orbit", Value::Int(self.orbit as i64)),
                ("sign", Value::Int(sign)),
            ])
        };
        Value::Array(self.stars.iter().map(star).collect())
    }

    fn recipe(&self, kernel: &Kernel) -> Result<Recipe, Error> {
        Ok(kernel.recipe(&self.stars())?)
    }
}

/// What the kernel says of `of`, from the whole word. The member `recipe` is its stars, which `operation.preview` takes as
/// `{"recipe": [...]}`; its letters come in pages ([`CommandLayer::endgame_word`]), and `literal` is their digest. `support` is
/// every orbit that it moves, `collateral` those beside its own, and `pairs` where each sticker of its own orbit goes that
/// it carries elsewhere. Of `checks`, `effect` is that these pairs are what the family says, without which there is no
/// answer; `places_kept` that every piece of the orbit stays at its place, turned or not; and `nothing_moves` that it does
/// nothing at all in its orbit.
fn checked(kernel: &Kernel, of: &Construction) -> Result<Value, Error> {
    let effect = kernel.effect(&of.recipe(kernel)?).map_err(kernel_error)?;
    let (places, orbits) = (kernel.slot_positions(), kernel.position_orbits());
    let place = |slot: i32| places[slot as usize];
    let pairs = effect.source().iter().copied().zip(effect.destination().iter().copied());
    let own: BTreeMap<i32, i32> = pairs.filter(|(from, _)| orbits[place(*from) as usize] == of.orbit as i32).collect();
    if own != of.expected {
        let detail = format!("the word of `{}` does not do in O{} what the family says", of.family.name(), of.orbit);
        return Err(Error::new(CERTIFICATE, detail));
    }
    let text = |s: &str| Value::String(s.to_owned());
    let beside: Vec<_> = effect.support.iter().filter(|row| row.orbit != of.orbit as i32).cloned().collect();
    let pair = |(from, to): (&i32, &i32)| Value::Array(vec![Value::Int((*from).into()), Value::Int((*to).into())]);
    let buffers = kernel.orbit_buffers(of.orbit).expect("the orbit has a tree");
    Ok(json::object([
        ("buffers", numbers(buffers)),
        (
            "checks",
            json::object([
                ("effect", Value::Bool(true)),
                ("nothing_moves", Value::Bool(own.is_empty())),
                ("places_kept", Value::Bool(own.iter().all(|(from, to)| place(*from) == place(*to)))),
            ]),
        ),
        ("collateral", rows_json(&beside)),
        ("family", text(of.family.name())),
        ("frames", text(FRAMES)),
        ("literal", text(&effect.expansion_sha256)),
        ("model", text(&kernel.identity().model_id)),
        ("moved_pieces", Value::Int(effect.moved_pieces as i64)),
        ("moved_stickers", Value::Int(effect.moved_stickers() as i64)),
        ("net_sha256", text(&effect.net_sha256)),
        ("orbit", Value::Int(of.orbit as i64)),
        ("pairs", Value::Array(own.iter().map(pair).collect())),
        ("parameters", of.parameters.clone()),
        ("recipe", of.stars()),
        ("result", of.result.clone().map_or(Value::Null, numbers)),
        ("support", rows_json(&effect.support)),
        ("turns", Value::Int(effect.primitive_count as i64)),
    ]))
}

// ----- the job of a check -----

/// The layer's half of a check.
pub(super) struct Checking {
    stop: Stop,
    /// The computation, until somebody takes it.
    job: Option<EndgameJob>,
}

impl Checking {
    pub(super) fn runs(&self) -> bool {
        self.job.is_none()
    }
}

/// The computation of one check: it reads the model and the values, and nothing else.
pub struct EndgameJob {
    stopped: Arc<AtomicBool>,
    kernel: Arc<Kernel>,
    of: Construction,
}

/// What a computation gave, for [`CommandLayer::finish_endgame_job`].
pub struct BuiltEndgame {
    stopped: Arc<AtomicBool>,
    made: Result<Value, Error>,
}

impl EndgameJob {
    /// The answer for a computation that never came back: the check fails with `KN5:resource_limit.engine_lost`.
    pub fn lost(&self, detail: &str) -> BuiltEndgame {
        BuiltEndgame { stopped: Arc::clone(&self.stopped), made: Err(Error::new(code::ENGINE_LOST, detail)) }
    }

    /// Computes the check, unless the layer let go of it.
    pub fn run(self) -> BuiltEndgame {
        if self.stopped.load(Ordering::Relaxed) {
            return self.lost("the check was given up");
        }
        BuiltEndgame { made: checked(&self.kernel, &self.of), stopped: self.stopped }
    }
}

/// The value of the record of `family` that keeps `parameters`.
fn kept(family: Family, parameters: &Value) -> (String, RecordValue) {
    let name = format!("{PREFIX}{}", family.name());
    let payload = json::object([("parameters", parameters.clone())]);
    let provenance = format!("{CONFIGURE}/{name}/{}", digest(&payload));
    (name, RecordValue { payload, provenance })
}

/// The values that the row wrote as `held` of the record `name`, and `None` for anything else.
pub(super) fn read(name: &str, held: &RecordValue) -> Option<(Family, Value)> {
    let family = Family::named(&Value::String(name.strip_prefix(PREFIX)?.to_owned()))?;
    let parameters = held.payload.get("parameters").filter(|parameters| is_parameters(parameters))?;
    (kept(family, parameters) == (name.to_owned(), held.clone())).then(|| (family, parameters.clone()))
}

impl<S: Store> CommandLayer<S> {
    /// The turns are those of 600-cell-Full.
    pub(super) fn endgame_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The checks of the arguments of a row of this file, which every moment answers alike.
    pub(super) fn check_endgame(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            CHOICES => self.endgame_choices(args).map(|_| ()),
            CONFIGURE | CHECK => self.construction(args).map(|_| ()),
            _ => Ok(()),
        }
    }

    fn construction(&self, args: &Value) -> Result<Construction, Error> {
        let given = |name: &str| args.get(name).unwrap_or(&Value::Null);
        Construction::of(&self.kernel, given("family"), given("parameters"))
    }

    /// `{"family", "position"}` asks what the solver can name there: `{"family", "values", "orbit", "position", "buffers",
    /// "frames", "frame", "elements"}`. `values` are the names of what the family takes, `frame` the stickers of the position
    /// in their fixed order, and `elements` every element of its orientation group once, in rising order of their numbers.
    /// The list is the same for `x` and `y` of each family, and for every position of an orbit.
    pub fn endgame_choices(&self, asked: &Value) -> Result<Value, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, "the choices are those of one family at one position");
        let fields = asked.as_object().filter(|fields| fields.len() == 2).ok_or_else(form)?;
        let family = fields.get("family").and_then(Family::named).ok_or_else(form)?;
        let position = fields.get("position").and_then(Value::as_i64).ok_or_else(form)?;
        let place = Place::of(&self.kernel, position)?;
        let buffers = self.kernel.orbit_buffers(place.orbit).expect("the orbit has a tree");
        let text = |s: &str| Value::String(s.to_owned());
        Ok(json::object([
            ("buffers", numbers(buffers)),
            ("elements", Value::Array(place.stars.keys().map(|element| numbers(element.iter().copied())).collect())),
            ("family", text(family.name())),
            ("frame", numbers(place.frame.iter().map(|&slot| slot as usize))),
            ("frames", text(FRAMES)),
            ("orbit", Value::Int(place.orbit as i64)),
            ("position", Value::Int(position)),
            ("values", Value::Array(family.values().iter().map(|name| text(name)).collect())),
        ]))
    }

    /// A page of the turns of a construction: `{"family", "parameters", "limit", "after"}` asks for up to `limit` letters, 1 to
    /// [`LETTERS`], after the first `after`. The answer is `{"letters", "next", "turns"}`: `next` is the `after` of the next
    /// page, or null, and `turns` the number of all of them.
    pub fn endgame_word(&self, asked: &Value) -> Result<Value, Error> {
        let detail = "a page of a construction takes its family and values, a limit and a turn to go on after";
        let form = || Error::new(code::ARGUMENT_FORM, detail);
        let fields = asked.as_object().filter(|fields| fields.len() == 4).ok_or_else(form)?;
        let whole = |name: &str| usize::try_from(fields.get(name)?.as_i64()?).ok();
        let limit = whole("limit").filter(|limit| (1..=LETTERS).contains(limit)).ok_or_else(form)?;
        let after = whole("after").ok_or_else(form)?;
        let letters = self.kernel.letters(&self.construction(asked)?.recipe(&self.kernel)?)?;
        let rest = letters.get(after..).filter(|rest| !rest.is_empty()).ok_or_else(form)?;
        let end = after + rest.len().min(limit);
        let next = if end < letters.len() { Value::Int(end as i64) } else { Value::Null };
        Ok(json::object([
            ("letters", Value::Array(letters[after..end].iter().map(|&letter| Value::Int(letter.into())).collect())),
            ("next", next),
            ("turns", Value::Int(letters.len() as i64)),
        ]))
    }

    /// The values that the solver keeps, `{"values": [{"family", "parameters"}, ...]}` in the order of [`Family::ALL`].
    pub fn endgame_values(&self) -> Value {
        let own = |family: Family| {
            let name = format!("{PREFIX}{}", family.name());
            let (_, parameters) = read(&name, self.record(&name)?)?;
            Some(json::object([("family", Value::String(family.name().to_owned())), ("parameters", parameters)]))
        };
        json::object([("values", Value::Array(Family::ALL.into_iter().filter_map(own).collect()))])
    }

    /// The answer of check `job` while it is the newest one. It speaks of no state, so nothing makes it old.
    pub fn endgame_checked(&self, job: u64) -> Option<&Value> {
        self.endgame.as_ref().filter(|(id, _)| *id == job).map(|(_, answer)| answer)
    }

    pub(super) fn endgame_row(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let args = &invocation.args;
        match invocation.row.as_str() {
            CHOICES => {
                let result = ResultRef { job: None, digest: digest(&self.endgame_choices(args)?) };
                let revision = self.revision.clone();
                let done = Completion { kind: CompletionKind::Query, revision, result: Some(result) };
                Ok((None, Status::Completed(done)))
            }
            CHECK => {
                let of = self.construction(args)?;
                self.exclusive_free()?;
                self.end_endgame(CancelReason::Superseded(invocation.command.clone()));
                let (id, stopped) = (self.next_job(), Arc::default());
                let stop = Stop(Arc::clone(&stopped));
                let job = Some(EndgameJob { stopped, kernel: Arc::clone(&self.kernel), of });
                let kind = JobKind::Endgame(Box::new(Checking { stop, job }));
                let (command, scope) = (invocation.command.clone(), caller.scope());
                self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
                self.generation += 1;
                Ok((Some(id), Status::Running(id)))
            }
            _ => {
                let of = self.construction(args)?;
                let (name, value) = kept(of.family, &of.parameters);
                let adoption = self.plan_record(Meta::of(caller, invocation, request), name, value);
                self.transact(adoption)
            }
        }
    }

    /// Hands out the check that waits, for the host to run it on a worker and to report it with
    /// [`CommandLayer::finish_endgame_job`].
    pub fn take_endgame_job(&mut self) -> Option<EndgameJob> {
        let job = self.jobs.iter_mut().find_map(|job| match &mut job.kind {
            JobKind::Endgame(check) => check.job.take(),
            _ => None,
        })?;
        self.generation += 1;
        Some(job)
    }

    /// Takes in what a worker computed and settles the check's receipt, which is the answer. The result of a check that
    /// ended meanwhile changes nothing (`None`).
    pub fn finish_endgame_job(&mut self, built: BuiltEndgame) -> Option<Receipt> {
        let of = |job: &Job| matches!(&job.kind, JobKind::Endgame(own) if Arc::ptr_eq(&own.stop.0, &built.stopped));
        let job = self.jobs.iter().position(of).and_then(|at| self.jobs.remove(at))?;
        let status = match built.made {
            Ok(answer) => {
                let result = ResultRef { job: Some(job.id), digest: digest(&answer) };
                self.endgame = Some((job.id, answer));
                let revision = self.revision.clone();
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result: Some(result) })
            }
            Err(error) => Status::Failed(error),
        };
        self.settle_job(&job, status);
        self.generation += 1;
        self.receipts.get(&(job.scope, job.command)).map(|record| record.receipt.clone())
    }

    /// Ends the check that waits or runs, if there is one.
    fn end_endgame(&mut self, reason: CancelReason) {
        let Some(at) = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Endgame(_))) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        self.settle_job(&job, Status::Cancelled(reason));
        self.generation += 1;
    }

    /// Whether the stored write of `value` to `name`, by the row or in its form, is one that the row makes.
    pub(super) fn replay_endgame(&self, stored: &Transaction, name: &str, value: &RecordValue) -> Result<(), String> {
        let ours = matches!(stored.caller, Caller::Shell) && stored.row == CONFIGURE && !stored.confirm;
        let family = |family: Family| Value::String(family.name().to_owned());
        let fits = read(name, value).is_some_and(|(of, values)| {
            Construction::of(&self.kernel, &family(of), &values).is_ok() && self.endgame_gate().is_ok()
        });
        match ours && fits {
            true => Ok(()),
            false => Err(format!("a write of `{name}` by `{}` that keeps no values of a construction", stored.row)),
        }
    }
}
