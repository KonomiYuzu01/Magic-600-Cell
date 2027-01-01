//! The records of the round of the ADR changes (owner, 31 December 2026), each with its one reader and its one writer, so
//! that the packages that fill the seats, the window's readings and a log mean the same by them.
//!
//! | Record | Payload |
//! | --- | --- |
//! | `goal/<n>` | `{"name", "done", "from", "to"}` |
//! | `branch/<line>` | `{"name", "dropped"}` |
//! | `stretch/<n>` | `{"name", "line", "first", "last"}` |
//! | `lock/<n>` | `{"name", "on", "holds": {"places", "pieces", "groups", "orbits"}}`, null once it is taken away |
//! | `block/current`, `block/home` | `{"members": [{"place", "piece", "mode", "slots"}]}` |
//! | `plan/<solve>` | `{"order", "orbits": {"<orbit>": {"note", "tool", "buffers", "aside"}}, "tomorrow", "told"}` |
//! | `box/<file>` | `{"shelf", "pinned"}` |
//!
//! Every member is always there: one that is not set is null, and a list with nothing in it is empty. A payload with
//! another member, without one or with one of another kind is refused whole ([`Kept::read`]), so that nothing of a
//! later form is left out in silence. The readers check the form alone. Whether a number names something of this solve
//! is for the package that uses it, and nobody fills in what the solver has not set.

use super::*;

/// One record of the round: what stands in it, and the prefix of its name.
pub trait Kept: Sized {
    const PREFIX: &'static str;
    /// The payload as the record keeps it.
    fn to_payload(&self) -> Value;
    /// Reads [`Kept::to_payload`]'s form strictly; `None` for any other value.
    fn from_payload(payload: &Value) -> Option<Self>;

    /// Reads the record `name`: a payload of another form is refused with `KN2:input.named_object_invalid`.
    fn read(name: &str, payload: &Value) -> Result<Self, Error> {
        Self::from_payload(payload).filter(|_| name.starts_with(Self::PREFIX)).ok_or_else(|| {
            Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("the record `{name}` has a form that this version cannot read"),
            )
        })
    }
}

/// A goal that the solver named: `done` is their own word for when it is reached, `from` the action after which it began,
/// and `to` the action that it ended with, none while it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub name: String,
    pub done: Option<String>,
    pub from: u64,
    pub to: Option<u64>,
}

/// What the solver says of a line of the tree. It is written only when a line is named, hidden or shown again, so a line
/// without a record has no name and is not hidden.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    pub name: Option<String>,
    pub dropped: bool,
}

/// A marked stretch of a line, from the action `first` to the action `last`. Without both the mark is taken away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub name: Option<String>,
    pub line: u64,
    pub first: Option<u64>,
    pub last: Option<u64>,
}

/// A layer of locks, closed while it is `on`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub name: String,
    pub on: bool,
    pub holds: Holds,
}

/// What a layer holds. A group is a stored set or a block by its record's name, and is read when it is judged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub places: Vec<u64>,
    pub pieces: Vec<u64>,
    pub groups: Vec<String>,
    pub orbits: Vec<u64>,
}

/// One of the solver's two blocks: the places with the pieces that belong there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub members: Vec<BlockMember>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockMember {
    pub place: u64,
    pub piece: u64,
    pub mode: BlockMode,
    /// Where the stickers of the piece stand when it is turned right, in the order of its home slots, for a piece that was
    /// listed as it stood. `None` when that is at home, or when the mode does not ask.
    pub slots: Option<Vec<u64>>,
}

/// The rows' `mode`: the piece stands at the place, or stands there turned as it belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMode {
    Position,
    Exact,
}

/// The solver's own plan of a solve. `order` holds only the orbits that the solver placed, in their order: an empty one
/// means that nothing was ordered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub order: Vec<u64>,
    pub orbits: BTreeMap<u64, OrbitPlan>,
    pub tomorrow: Option<String>,
    /// Whether the sheet after a finished orbit is to come; none while the solver has not said it.
    pub told: Option<bool>,
}

/// What the solver planned for an orbit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrbitPlan {
    pub note: Option<String>,
    pub tool: Option<PlanTool>,
    /// The places of buffer A and buffer B, as far as the solver planned them; none where neither is.
    pub buffers: Option<[Option<u64>; 2]>,
    pub aside: bool,
}

/// The tool that the solver planned for an orbit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanTool {
    /// A saved macro at one version: `{"record": "macro/ring", "version": 2}`.
    Macro { record: String, version: u64 },
    /// A module: one of the solver's own with its version, `{"module": "cycles@3"}`, or a shipped one, `{"module":
    /// "words"}`.
    Module { module: String },
}

/// Where a file of the solve lies in its box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Boxed {
    pub shelf: Option<Shelf>,
    pub pinned: Option<bool>,
}

/// The five shelves of a solve's box (ADR-D01.79).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    /// The plans and the notes.
    Notes,
    Tools,
    Results,
    Trials,
    Pictures,
}

impl BlockMode {
    const NAMES: [(BlockMode, &'static str); 2] = [(BlockMode::Position, "position"), (BlockMode::Exact, "exact")];

    pub fn name(self) -> &'static str {
        named(&Self::NAMES, self)
    }

    pub fn from_name(name: &str) -> Option<BlockMode> {
        of_name(&Self::NAMES, name)
    }
}

impl Shelf {
    const NAMES: [(Shelf, &'static str); 5] = [
        (Shelf::Notes, "notes"),
        (Shelf::Tools, "tools"),
        (Shelf::Results, "results"),
        (Shelf::Trials, "trials"),
        (Shelf::Pictures, "pictures"),
    ];

    pub fn name(self) -> &'static str {
        named(&Self::NAMES, self)
    }

    pub fn from_name(name: &str) -> Option<Shelf> {
        of_name(&Self::NAMES, name)
    }
}

fn named<T: Copy + PartialEq>(names: &[(T, &'static str)], one: T) -> &'static str {
    names.iter().find(|(own, _)| *own == one).expect("every one has a name").1
}

fn of_name<T: Copy>(names: &[(T, &'static str)], name: &str) -> Option<T> {
    names.iter().find(|(_, own)| *own == name).map(|(one, _)| *one)
}

// ----- the writer's parts -----

fn words(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(i64::try_from(n).expect("a number of this solve"))
}

fn or_null<T>(value: &Option<T>, write: impl Fn(&T) -> Value) -> Value {
    value.as_ref().map_or(Value::Null, write)
}

fn numbers(list: &[u64]) -> Value {
    Value::Array(list.iter().map(|&n| number(n)).collect())
}

// ----- the reader's parts -----

/// The members of an object that has exactly those that `names` says.
struct Members<'a>(&'a BTreeMap<String, Value>);

impl<'a> Members<'a> {
    fn of(value: &'a Value, names: &[&str]) -> Option<Members<'a>> {
        let members = value.as_object()?;
        (members.len() == names.len() && names.iter().all(|name| members.contains_key(*name)))
            .then_some(Members(members))
    }

    fn read<T>(&self, name: &str, read: impl Fn(&'a Value) -> Option<T>) -> Option<T> {
        read(self.0.get(name)?)
    }

    fn maybe<T>(&self, name: &str, read: impl Fn(&'a Value) -> Option<T>) -> Option<Option<T>> {
        match self.0.get(name)? {
            Value::Null => Some(None),
            value => read(value).map(Some),
        }
    }

    fn list<T>(&self, name: &str, read: impl Fn(&'a Value) -> Option<T>) -> Option<Vec<T>> {
        self.0.get(name)?.as_array()?.iter().map(read).collect()
    }
}

fn as_text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn as_number(value: &Value) -> Option<u64> {
    value.as_i64().and_then(|n| u64::try_from(n).ok())
}

fn as_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        _ => None,
    }
}

// ----- the seven records -----

impl Kept for Goal {
    const PREFIX: &'static str = goals::PREFIX;

    fn to_payload(&self) -> Value {
        json::object([
            ("name", words(&self.name)),
            ("done", or_null(&self.done, |done| words(done))),
            ("from", number(self.from)),
            ("to", or_null(&self.to, |to| number(*to))),
        ])
    }

    fn from_payload(payload: &Value) -> Option<Goal> {
        let of = Members::of(payload, &["name", "done", "from", "to"])?;
        Some(Goal {
            name: of.read("name", as_text)?,
            done: of.maybe("done", as_text)?,
            from: of.read("from", as_number)?,
            to: of.maybe("to", as_number)?,
        })
    }
}

impl Kept for Branch {
    const PREFIX: &'static str = branches::PREFIX;

    fn to_payload(&self) -> Value {
        json::object([("name", or_null(&self.name, |name| words(name))), ("dropped", Value::Bool(self.dropped))])
    }

    fn from_payload(payload: &Value) -> Option<Branch> {
        let of = Members::of(payload, &["name", "dropped"])?;
        Some(Branch { name: of.maybe("name", as_text)?, dropped: of.read("dropped", as_bool)? })
    }
}

impl Kept for Stretch {
    const PREFIX: &'static str = crate::recording::STRETCH_PREFIX;

    fn to_payload(&self) -> Value {
        json::object([
            ("name", or_null(&self.name, |name| words(name))),
            ("line", number(self.line)),
            ("first", or_null(&self.first, |first| number(*first))),
            ("last", or_null(&self.last, |last| number(*last))),
        ])
    }

    fn from_payload(payload: &Value) -> Option<Stretch> {
        let of = Members::of(payload, &["name", "line", "first", "last"])?;
        Some(Stretch {
            name: of.maybe("name", as_text)?,
            line: of.read("line", as_number)?,
            first: of.maybe("first", as_number)?,
            last: of.maybe("last", as_number)?,
        })
    }
}

impl Kept for Lock {
    const PREFIX: &'static str = locks::PREFIX;

    fn to_payload(&self) -> Value {
        let Holds { places, pieces, groups, orbits } = &self.holds;
        let holds = json::object([
            ("places", numbers(places)),
            ("pieces", numbers(pieces)),
            ("groups", Value::Array(groups.iter().map(|group| words(group)).collect())),
            ("orbits", numbers(orbits)),
        ]);
        json::object([("name", words(&self.name)), ("on", Value::Bool(self.on)), ("holds", holds)])
    }

    fn from_payload(payload: &Value) -> Option<Lock> {
        let of = Members::of(payload, &["name", "on", "holds"])?;
        Some(Lock {
            name: of.read("name", as_text)?,
            on: of.read("on", as_bool)?,
            holds: of.read("holds", Holds::read)?,
        })
    }
}

impl Holds {
    fn read(value: &Value) -> Option<Holds> {
        let of = Members::of(value, &["places", "pieces", "groups", "orbits"])?;
        Some(Holds {
            places: of.list("places", as_number)?,
            pieces: of.list("pieces", as_number)?,
            groups: of.list("groups", as_text)?,
            orbits: of.list("orbits", as_number)?,
        })
    }
}

impl Kept for Block {
    const PREFIX: &'static str = locks::BLOCK_PREFIX;

    fn to_payload(&self) -> Value {
        let member = |member: &BlockMember| {
            json::object([
                ("place", number(member.place)),
                ("piece", number(member.piece)),
                ("mode", words(member.mode.name())),
                ("slots", or_null(&member.slots, |slots| numbers(slots))),
            ])
        };
        json::object([("members", Value::Array(self.members.iter().map(member).collect()))])
    }

    fn from_payload(payload: &Value) -> Option<Block> {
        let member = |value: &Value| {
            let of = Members::of(value, &["place", "piece", "mode", "slots"])?;
            Some(BlockMember {
                place: of.read("place", as_number)?,
                piece: of.read("piece", as_number)?,
                mode: of.read("mode", |mode| BlockMode::from_name(mode.as_str()?))?,
                slots: of.maybe("slots", |slots| slots.as_array()?.iter().map(as_number).collect())?,
            })
        };
        Some(Block { members: Members::of(payload, &["members"])?.list("members", member)? })
    }
}

impl Kept for Plan {
    const PREFIX: &'static str = plan::PREFIX;

    fn to_payload(&self) -> Value {
        let orbits = self.orbits.iter().map(|(orbit, plan)| (orbit.to_string(), plan.write())).collect();
        json::object([
            ("order", numbers(&self.order)),
            ("orbits", Value::Object(orbits)),
            ("tomorrow", or_null(&self.tomorrow, |line| words(line))),
            ("told", or_null(&self.told, |told| Value::Bool(*told))),
        ])
    }

    fn from_payload(payload: &Value) -> Option<Plan> {
        let of = Members::of(payload, &["order", "orbits", "tomorrow", "told"])?;
        // One orbit has one name: its number without a sign or a zero in front.
        let orbit = |(name, plan): (&String, &Value)| {
            let orbit = name.parse::<u64>().ok().filter(|orbit| orbit.to_string() == *name)?;
            Some((orbit, OrbitPlan::read(plan)?))
        };
        Some(Plan {
            order: of.list("order", as_number)?,
            orbits: of.read("orbits", |orbits| orbits.as_object()?.iter().map(orbit).collect())?,
            tomorrow: of.maybe("tomorrow", as_text)?,
            told: of.maybe("told", as_bool)?,
        })
    }
}

impl OrbitPlan {
    pub(super) fn write(&self) -> Value {
        json::object([
            ("note", or_null(&self.note, |note| words(note))),
            ("tool", or_null(&self.tool, PlanTool::write)),
            (
                "buffers",
                or_null(&self.buffers, |pair| Value::Array(pair.map(|side| or_null(&side, |&n| number(n))).into())),
            ),
            ("aside", Value::Bool(self.aside)),
        ])
    }

    fn read(value: &Value) -> Option<OrbitPlan> {
        let of = Members::of(value, &["note", "tool", "buffers", "aside"])?;
        Some(OrbitPlan {
            note: of.maybe("note", as_text)?,
            tool: of.maybe("tool", PlanTool::read)?,
            buffers: of.maybe("buffers", planned_pair)?,
            aside: of.read("aside", as_bool)?,
        })
    }
}

/// The two places of a plan: one side may be null, not both, and they differ. A log has the same form
/// (`c600_log::solve`).
pub(super) fn planned_pair(value: &Value) -> Option<[Option<u64>; 2]> {
    let side = |side: &Value| match side {
        Value::Null => Some(None),
        side => as_number(side).map(Some),
    };
    let [a, b] = value.as_array()? else { return None };
    let pair = [side(a)?, side(b)?];
    (pair[0] != pair[1]).then_some(pair)
}

impl PlanTool {
    pub(super) fn write(&self) -> Value {
        match self {
            PlanTool::Macro { record, version } => {
                json::object([("record", words(record)), ("version", number(*version))])
            }
            PlanTool::Module { module } => json::object([("module", words(module))]),
        }
    }

    pub(super) fn read(value: &Value) -> Option<PlanTool> {
        if let Some(of) = Members::of(value, &["module"]) {
            let module = of.read("module", as_text)?;
            // `name` or `name@version`, the version from 1 and without a zero in front.
            let (name, version) = module.split_once('@').map_or((module.as_str(), None), |(name, v)| (name, Some(v)));
            let counted = |v: &str| v.parse::<u64>().is_ok_and(|n| n > 0 && n.to_string() == v);
            return (!name.is_empty() && version.is_none_or(counted)).then_some(PlanTool::Module { module });
        }
        let of = Members::of(value, &["record", "version"])?;
        let record =
            of.read("record", as_text).filter(|r| r.strip_prefix(MACRO_PREFIX).is_some_and(|n| !n.is_empty()))?;
        Some(PlanTool::Macro { record, version: of.read("version", as_number).filter(|version| *version > 0)? })
    }
}

impl Kept for Boxed {
    const PREFIX: &'static str = BOX_PREFIX;

    fn to_payload(&self) -> Value {
        json::object([
            ("shelf", or_null(&self.shelf, |shelf| words(shelf.name()))),
            ("pinned", or_null(&self.pinned, |pinned| Value::Bool(*pinned))),
        ])
    }

    fn from_payload(payload: &Value) -> Option<Boxed> {
        let of = Members::of(payload, &["shelf", "pinned"])?;
        Some(Boxed {
            shelf: of.maybe("shelf", |shelf| Shelf::from_name(shelf.as_str()?))?,
            pinned: of.maybe("pinned", as_bool)?,
        })
    }
}
