//! What a log says of a solve that ever had Jumble on (W13): the required extension [`NAME`], and the engine that turns its
//! steps again ([`Jumbling`]).
//!
//! - Each crossing, each turn with Jumble on and each exit is a node of the move history, in its place on its line: a
//!   workspace action whose `what` is [`ON`], [`TURN`] or [`OFF`]. The extension says what each of them did, in the order of
//!   the history. A node without its row or a row without its node is a damage, so that no step gets lost unsaid.
//! - The identity block names the jumbled puzzle with the digests of the pinned menu. A log has one, as its session has.
//! - A rotation record of the journal stands in the extension once and whole, and the turns name it by its place. Its exact
//!   numbers are FP.6's `{"q5": ["a", "b", "d"]}` there; [`Jumble::rotations`] has them as the journal does.
//! - It is required (FP.10): who does not know it would take the steps with Jumble on for words about the solve, and the state
//!   after them for the one before. An earlier build refuses the log.
//!
//! [`read`] judges the form: whether the rows, the nodes and their lines fit. What the steps do only an engine knows, and this
//! crate has none: it has no path to big numbers. Without an engine under the same menu a compile binds no state.

use std::collections::{BTreeSet, HashMap};

use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel, Puzzle, Refusal, Snapshot};

use crate::log::{identity_value, read_identity, MoveAction, MoveEntry};
use crate::problem::Problem;
use crate::solve::Parts;
use crate::wire::{digest_ref, is_sha256, nat, object, text_or_null, Fields};

/// The extension's name.
pub const NAME: &str = "solve.jumble";
/// The `what` of the node of a crossing to Jumble on, of a turn or a word with Jumble on, and of an exit.
pub const ON: &str = "jumble.on";
pub const TURN: &str = "jumble.turn";
pub const OFF: &str = "jumble.off";

/// How an exit's certificate can show ν = 0. The source is no part of what an exit is: the same exit made again can have
/// another one.
const NU_SOURCES: [&str; 3] = ["identity_labels", "retained_witness", "supplied"];

/// The steps of a solve with Jumble on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jumble {
    /// The jumbled puzzle under its pinned menu.
    pub identity: IdentityBlock,
    /// Each rotation record once, as the journal has it, in the order of its first use.
    pub rotations: Vec<Value>,
    /// In the order of their nodes.
    pub steps: Vec<JumbleStep>,
    /// The digest of the poses at the saved step while Jumble is on there. [`crate::Saved::state`] is then of the labels from
    /// before the crossing.
    pub saved: Option<String>,
}

/// What the node `entry` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumbleStep {
    pub entry: String,
    pub act: JumbleAct,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumbleAct {
    On(On),
    Turn(Turn),
    Off(Off),
}

/// A crossing, with its witness: the retained turns that lead to it from the solved puzzle or from an exit's poses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct On {
    /// The node of the exit that the witness starts from, or `None` for the solved puzzle.
    pub from: Option<String>,
    /// How many turns the witness has, and the digest of their signed primitives.
    pub letters: u64,
    pub word: String,
    /// The labels before it and the poses after it.
    pub pre: String,
    pub post: String,
}

/// A turn with Jumble on, or a word of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// The places of its rotations in [`Jumble::rotations`], in the order of the turns.
    pub rotations: Vec<u64>,
    /// The digest of the literal word.
    pub literal: String,
    /// As a commit's ([`crate::Commit`]).
    pub origin: String,
    pub note: String,
    pub assistance: String,
    /// What a scramble says of itself. Its base is [`Turn::pre`].
    pub scramble: Option<Scrambled>,
    /// The poses before and after it.
    pub pre: String,
    pub post: String,
}

/// A scramble with Jumble on: turns of the standard puzzle and then menu turns, drawn from a seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scrambled {
    pub generator: String,
    pub lattice_length: u64,
    pub length: u64,
    pub seed: u64,
}

/// An exit at a label checkpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Off {
    /// The node of the crossing that it ends.
    pub on: String,
    /// The jumbling journal from the solved puzzle to the exit: how many turns, and their digest.
    pub letters: u64,
    pub word: String,
    /// The certificate of the exit's record.
    pub certificate: Value,
    /// The poses before it and the labels after it.
    pub pre: String,
    pub post: String,
}

/// The engine of the jumbled puzzle under one pinned menu, which whoever compiles a log gives to it.
pub trait Jumbling {
    /// A turn of the pinned menu.
    type Twist: Clone;
    /// The poses at a step, and whatever the engine has to know of the way that led to them.
    type Poses;

    /// The block that a log must name.
    fn identity(&self) -> IdentityBlock;
    /// The turn of a rotation record, which must be the item of the menu that the record says.
    fn twist(&self, rotation: &Value) -> Result<Self::Twist, Refusal>;
    /// The poses that the signed primitives `letters` lead to from the solved puzzle, or from an exit's poses. Their labels
    /// must have the digest `labels`.
    fn enter(&self, from: Option<&Self::Poses>, letters: &[i32], labels: &str) -> Result<Self::Poses, Refusal>;
    /// The poses after `word`, and the digest of the literal word.
    fn turn(&self, poses: &Self::Poses, word: &[Self::Twist]) -> Result<(Self::Poses, String), Refusal>;
    fn digest<'p>(&self, poses: &'p Self::Poses) -> &'p str;
    /// The exit from these poses, which must be a label checkpoint.
    fn leave(&self, kernel: &Kernel, poses: &Self::Poses) -> Result<Left, Refusal>;
}

/// What an exit leaves behind.
#[derive(Clone, Debug)]
pub struct Left {
    pub state: Snapshot,
    /// As in [`Off`].
    pub letters: u64,
    pub word: String,
    pub certificate: Value,
}

/// No engine.
pub(crate) enum NoEngine {}

impl Jumbling for NoEngine {
    type Twist = ();
    type Poses = ();
    fn identity(&self) -> IdentityBlock {
        match *self {}
    }
    fn twist(&self, _: &Value) -> Result<(), Refusal> {
        match *self {}
    }
    fn enter(&self, _: Option<&()>, _: &[i32], _: &str) -> Result<(), Refusal> {
        match *self {}
    }
    fn turn(&self, _: &(), _: &[()]) -> Result<((), String), Refusal> {
        match *self {}
    }
    fn digest<'p>(&self, _: &'p ()) -> &'p str {
        match *self {}
    }
    fn leave(&self, _: &Kernel, _: &()) -> Result<Left, Refusal> {
        match *self {}
    }
}

/// Whether two certificates are of one exit: the same in all but how they show ν, which both say in a known way.
pub(crate) fn same_certificate(said: &Value, made: &Value) -> bool {
    let apart = |certificate: &Value| {
        let mut fields = certificate.as_object()?.clone();
        let source = fields.remove("nu_source")?;
        source.as_str().is_some_and(|source| NU_SOURCES.contains(&source)).then_some(fields)
    };
    apart(said).zip(apart(made)).is_some_and(|(said, made)| said == made)
}

/// What a node does to the mode, by its `what`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    On,
    Turn,
    Off,
}

impl Kind {
    pub(crate) fn of(action: &MoveAction) -> Option<Kind> {
        let MoveAction::Workspace(step) = action else { return None };
        match step.what.as_str() {
            ON => Some(Kind::On),
            TURN => Some(Kind::Turn),
            OFF => Some(Kind::Off),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::On => "on",
            Kind::Turn => "turn",
            Kind::Off => "off",
        }
    }
}

impl JumbleAct {
    fn kind(&self) -> Kind {
        match self {
            JumbleAct::On(_) => Kind::On,
            JumbleAct::Turn(_) => Kind::Turn,
            JumbleAct::Off(_) => Kind::Off,
        }
    }

    /// The digests before and after the step: of the labels with Jumble off, and of the poses with Jumble on.
    pub fn states(&self) -> [&str; 2] {
        match self {
            JumbleAct::On(On { pre, post, .. })
            | JumbleAct::Turn(Turn { pre, post, .. })
            | JumbleAct::Off(Off { pre, post, .. }) => [pre, post],
        }
    }
}

/// Whether a step with Jumble on, a crossing or an exit is among `entries`.
pub fn stands_in<'a>(entries: impl IntoIterator<Item = &'a MoveEntry>) -> bool {
    entries.into_iter().any(|entry| Kind::of(&entry.action).is_some())
}

// ----- exact numbers -----

/// A number of Q(√5) as the journal writes it, `[a, b, d]`, in FP.6's wrapper.
fn wrapped(value: &Value) -> Option<Value> {
    let triple = value.as_array().filter(|triple| triple.len() == 3)?;
    let digits = triple.iter().map(|number| match number {
        Value::Int(n) => Some(Value::String(n.to_string())),
        Value::Number(lexeme) if integer(lexeme) => Some(Value::String(lexeme.clone())),
        _ => None,
    });
    Some(json::object([("q5", Value::Array(digits.collect::<Option<_>>()?))]))
}

/// Whether `text` is an integer in its one decimal form.
fn integer(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.bytes().all(|b| b.is_ascii_digit()) && (text == "0" || digits.starts_with(|c| ('1'..='9').contains(&c)))
}

/// The same back. Whether the number is in its lowest terms the engine says.
fn unwrapped(value: &Value, at: &str) -> Result<Value, Problem> {
    let message = "an exact number is {\"q5\": [\"a\", \"b\", \"d\"]} with integers as texts and d above 0";
    let texts = || {
        let fields = value.as_object().filter(|fields| fields.len() == 1)?;
        let triple = fields.get("q5")?.as_array().filter(|triple| triple.len() == 3)?;
        let texts = triple.iter().map(|number| number.as_str().filter(|text| integer(text)));
        texts.collect::<Option<Vec<_>>>().filter(|texts| texts[2] != "0" && !texts[2].starts_with('-'))
    };
    let texts = texts().ok_or_else(|| Problem::format(at, message))?;
    // As the reader of the journal has them: what has no room in 64 bits stays a text of digits.
    let number = |text: &str| text.parse().map_or_else(|_| Value::Number(text.to_owned()), Value::Int);
    Ok(Value::Array(texts.into_iter().map(number).collect()))
}

/// `record` with `each` of its exact numbers: the entries of the matrix, and the squared distance of a drag.
fn with_numbers<E>(
    record: &Value,
    mut each: impl FnMut(&Value, &str) -> Result<Value, E>,
    wrong: impl Fn(&str) -> E,
) -> Result<Value, E> {
    let four = |value: &Value| value.as_array().filter(|items| items.len() == 4).map(<[Value]>::to_vec);
    let mut fields = record.as_object().cloned().ok_or_else(|| wrong(""))?;
    let rows = fields.get("matrix").and_then(four).ok_or_else(|| wrong(".matrix"))?;
    let rows = rows.iter().enumerate().map(|(i, row)| {
        let row = four(row).ok_or_else(|| wrong(".matrix"))?;
        let row = row.iter().enumerate().map(|(j, number)| each(number, &format!(".matrix[{i}][{j}]")));
        row.collect::<Result<_, E>>().map(Value::Array)
    });
    let matrix = Value::Array(rows.collect::<Result<_, E>>()?);
    fields.insert("matrix".to_owned(), matrix);
    if let Some(Value::Object(choice)) = fields.get_mut("choice") {
        if let Some(distance) = choice.get_mut("distance2") {
            *distance = each(distance, ".choice.distance2")?;
        }
    }
    Ok(Value::Object(fields))
}

// ----- the extension -----

pub(crate) fn write(parts: &Parts) -> Option<Value> {
    let jumble = parts.jumble.as_ref()?;
    // A record that is none has no form, and the reader of what was written says so.
    let rotation = |record| with_numbers(record, |number, _| wrapped(number).ok_or(()), |_| ()).unwrap_or(Value::Null);
    Some(object(vec![
        ("identity", identity_value(&jumble.identity)),
        ("rotations", Value::Array(jumble.rotations.iter().map(rotation).collect())),
        ("saved", jumble.saved.as_deref().map_or(Value::Null, poses)),
        ("steps", Value::Array(jumble.steps.iter().map(step_value).collect())),
    ]))
}

fn poses(digest: &str) -> Value {
    digest_ref("poses", digest)
}

fn labels(digest: &str) -> Value {
    digest_ref("labels", digest)
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn step_value(step: &JumbleStep) -> Value {
    let mut fields = vec![("entry", text(&step.entry)), ("kind", text(step.act.kind().name()))];
    match &step.act {
        JumbleAct::On(on) => fields.extend([
            ("from", text_or_null(on.from.as_deref())),
            ("letters", nat(on.letters)),
            ("word", digest_ref("recipe_expansion", &on.word)),
            ("pre", labels(&on.pre)),
            ("post", poses(&on.post)),
        ]),
        JumbleAct::Turn(turn) => fields.extend([
            ("rotations", Value::Array(turn.rotations.iter().map(|&at| Value::Int(at as i64)).collect())),
            ("literal", text(&turn.literal)),
            ("origin", text(&turn.origin)),
            ("note", text(&turn.note)),
            ("assistance", text(&turn.assistance)),
            ("scramble", turn.scramble.as_ref().map_or(Value::Null, scramble_value)),
            ("pre", poses(&turn.pre)),
            ("post", poses(&turn.post)),
        ]),
        JumbleAct::Off(off) => fields.extend([
            ("on", text(&off.on)),
            ("letters", nat(off.letters)),
            ("word", text(&off.word)),
            ("certificate", off.certificate.clone()),
            ("pre", poses(&off.pre)),
            ("post", labels(&off.post)),
        ]),
    }
    object(fields)
}

fn scramble_value(scramble: &Scrambled) -> Value {
    object(vec![
        ("generator", text(&scramble.generator)),
        ("lattice_length", nat(scramble.lattice_length)),
        ("length", nat(scramble.length)),
        ("seed", nat(scramble.seed)),
    ])
}

/// Reads the extension's value and checks it against the move history `entries`, whose structure was checked before.
pub(crate) fn read(value: &Value, at: &str, entries: &[MoveEntry], parts: &mut Parts) -> Result<(), Problem> {
    let mut f = Fields::of(value, at)?;
    let identity_at = f.path("identity");
    let identity = read_identity(f.value("identity")?, &identity_at)?;
    if identity.puzzle != Puzzle::Jumbling {
        return Err(Problem::format(identity_at, "the steps with Jumble on are of the jumbled puzzle"));
    }
    let rotations_at = f.path("rotations");
    let rotations = f.array("rotations")?.iter().enumerate().map(|(i, record)| {
        let at = format!("{rotations_at}[{i}]");
        let wrong = |field: &str| Problem::format(format!("{at}{field}"), "no rotation record with a 4 by 4 matrix");
        with_numbers(record, |number, field| unwrapped(number, &format!("{at}{field}")), wrong)
    });
    let rotations = rotations.collect::<Result<Vec<_>, _>>()?;
    let saved = f.digest_or_null("saved", "poses")?;
    let steps_at = f.path("steps");
    let steps = f.array("steps")?.iter().enumerate();
    let steps = steps.map(|(i, step)| read_step(step, &format!("{steps_at}[{i}]")));
    let steps = steps.collect::<Result<Vec<_>, _>>()?;
    f.finish()?;
    let jumble = Jumble { identity, rotations, steps, saved };
    used(&jumble, at)?;
    fits(&jumble, at, entries)?;
    parts.jumble = Some(jumble);
    Ok(())
}

fn hex(f: &mut Fields<'_>, key: &'static str) -> Result<String, Problem> {
    let at = f.path(key);
    let digest = f.text(key)?;
    is_sha256(&digest).then_some(digest).ok_or_else(|| Problem::format(at, "a SHA-256 is 64 lowercase hex digits"))
}

fn read_step(value: &Value, at: &str) -> Result<JumbleStep, Problem> {
    let mut f = Fields::of(value, at)?;
    let entry = f.text("entry")?;
    let kind_at = f.path("kind");
    let act = match f.text("kind")?.as_str() {
        "on" => JumbleAct::On(On {
            from: f.text_or_null("from")?,
            letters: f.nat("letters")?,
            word: f.digest("word", "recipe_expansion")?,
            pre: f.digest("pre", "labels")?,
            post: f.digest("post", "poses")?,
        }),
        "turn" => {
            let at = f.path("rotations");
            let place = |place: &Value| place.as_i64().and_then(|place| u64::try_from(place).ok());
            let rotations = f.array("rotations")?.iter().map(place).collect::<Option<Vec<_>>>();
            let rotations = rotations.filter(|places| !places.is_empty());
            let message = "a turn names one rotation or more by their places";
            JumbleAct::Turn(Turn {
                rotations: rotations.ok_or_else(|| Problem::format(at, message))?,
                literal: hex(&mut f, "literal")?,
                origin: f.text("origin")?,
                note: f.text("note")?,
                assistance: f.text("assistance")?,
                scramble: read_scramble(&mut f)?,
                pre: f.digest("pre", "poses")?,
                post: f.digest("post", "poses")?,
            })
        }
        "off" => JumbleAct::Off(Off {
            on: f.text("on")?,
            letters: f.nat("letters")?,
            word: hex(&mut f, "word")?,
            certificate: f.value("certificate")?.clone(),
            pre: f.digest("pre", "poses")?,
            post: f.digest("post", "labels")?,
        }),
        _ => return Err(Problem::format(kind_at, "a step is on, turn or off")),
    };
    f.finish()?;
    Ok(JumbleStep { entry, act })
}

fn read_scramble(f: &mut Fields<'_>) -> Result<Option<Scrambled>, Problem> {
    let at = f.path("scramble");
    let value = f.value("scramble")?;
    if value == &Value::Null {
        return Ok(None);
    }
    let mut f = Fields::of(value, &at)?;
    let scramble = Scrambled {
        generator: f.text("generator")?,
        lattice_length: f.nat("lattice_length")?,
        length: f.nat("length")?,
        seed: f.nat("seed")?,
    };
    f.finish()?;
    Ok(Some(scramble))
}

/// One form for one content: each rotation record once, in the order of its first use, and none that no turn names.
fn used(jumble: &Jumble, at: &str) -> Result<(), Problem> {
    let mut named = 0;
    for (i, step) in jumble.steps.iter().enumerate() {
        let JumbleAct::Turn(turn) = &step.act else { continue };
        let at = |field: &str| format!("{at}.steps[{i}].{field}");
        for &place in &turn.rotations {
            if place > named || place >= jumble.rotations.len() as u64 {
                return Err(Problem::format(at("rotations"), "the rotations stand in the order of their first use"));
            }
            named = named.max(place + 1);
        }
        let turns = |made: &Scrambled| made.lattice_length.checked_add(made.length);
        if turn.scramble.as_ref().is_some_and(|made| turns(made) != Some(turn.rotations.len() as u64)) {
            return Err(Problem::format(at("scramble"), "a scramble has as many turns as it says"));
        }
    }
    if named != jumble.rotations.len() as u64 {
        return Err(Problem::format(format!("{at}.rotations"), "no turn names this rotation"));
    }
    let mut seen = BTreeSet::new();
    match jumble.rotations.iter().position(|record| !seen.insert(record.canonical())) {
        Some(twice) => Err(Problem::format(format!("{at}.rotations[{twice}]"), "a rotation record stands here once")),
        None => Ok(()),
    }
}

/// Where a node stands: the crossing whose episode it is in, while Jumble is on, and the last exit on its way.
#[derive(Clone, Copy, Default)]
struct Mode<'a> {
    on: Option<&'a str>,
    exit: Option<&'a str>,
}

/// Checks that the steps are those of the history's nodes, each once and in their order, and that each can stand where its
/// node stands: no turn of the standard puzzle while Jumble is on, and no turn of the jumbled one while it is off.
fn fits(jumble: &Jumble, at: &str, entries: &[MoveEntry]) -> Result<(), Problem> {
    let mut steps = jumble.steps.iter().enumerate();
    let mut modes: HashMap<&str, Mode<'_>> = HashMap::new();
    let mut head = Mode::default();
    for (i, entry) in entries.iter().enumerate() {
        let wrong = |message: &str| Err(Problem::format(format!("payload.log.history.moves[{i}]"), message));
        let id = entry.id.as_str();
        if let MoveAction::Cursor(cursor) = &entry.action {
            head = cursor.to.as_deref().and_then(|to| modes.get(to)).copied().unwrap_or_default();
            continue;
        }
        let parent = entry.action.parent().flatten();
        let mut mode = parent.and_then(|parent| modes.get(parent)).copied().unwrap_or_default();
        let kind = Kind::of(&entry.action);
        let turns = matches!(entry.action, MoveAction::Commit(_) | MoveAction::PartialUndo(_));
        if (turns || kind == Some(Kind::On)) && mode.on.is_some() {
            return wrong("Jumble is on here, so this step cannot follow");
        }
        if matches!(kind, Some(Kind::Turn | Kind::Off)) && mode.on.is_none() {
            return wrong("Jumble is off here, so this step cannot follow");
        }
        if let Some(kind) = kind {
            let Some((n, step)) = steps.next().filter(|(_, step)| step.entry == id && step.act.kind() == kind) else {
                return wrong("the extension `solve.jumble` does not say what this step did");
            };
            let at = |field: &str| format!("{at}.steps[{n}].{field}");
            match &step.act {
                JumbleAct::On(on) if on.from.as_deref() != mode.exit => {
                    return Err(Problem::format(at("from"), "a crossing starts from the last exit on its way"));
                }
                JumbleAct::Off(off) if Some(off.on.as_str()) != mode.on => {
                    return Err(Problem::format(at("on"), "an exit ends the crossing on its way"));
                }
                _ => {}
            }
            match kind {
                Kind::On => mode.on = Some(id),
                Kind::Turn => {}
                Kind::Off => mode = Mode { on: None, exit: Some(id) },
            }
        }
        modes.insert(id, mode);
        head = mode;
    }
    if let Some((n, _)) = steps.next() {
        return Err(Problem::format(format!("{at}.steps[{n}].entry"), "no node of the move history has this step"));
    }
    if jumble.saved.is_some() != head.on.is_some() {
        let message = "the saved poses are there while Jumble is on at the saved step, and only then";
        return Err(Problem::format(format!("{at}.saved"), message));
    }
    Ok(())
}
