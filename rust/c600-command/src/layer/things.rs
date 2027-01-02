//! The solver's things in a practice copy (wiring round 2, W4): the macros with their notes, tiles and sockets, the values
//! of the last buffer's constructions, the word that is their reference, the saved sets and filters with the applied filter, the grip map, the arrangement
//! of the window by hand and the places of the scripts in the box.
//!
//! [`CommandLayer::things`] reads them from the solve as they stand, without copying a word, and [`Shell::bring`] writes
//! them into the copy before the way to the solve's state.
//!
//! What must never happen:
//! - **A name means another thing than in the solve.** Each record comes with the value, the block and the version that it
//!   has there. A stored filter names a set by its content and by the action that wrote it, a variant names a macro by its
//!   version, and both still name the same thing. The action of the solve stands beside the record ([`Was`]) and never in
//!   the place of the copy's own action, which has the same number. An entry of the solve's history is none of the copy's,
//!   and the library says so ([`CommandLayer::macro_library`]).
//! - **Somebody else's word becomes the solver's.** A record keeps its provenance block, and the parts of the block come
//!   along from the solve, so that the copy admits and refuses what the solve does.
//! - **Something comes that no row could have written.** A thing that does not read as its kind stays behind and is told
//!   ([`Left`]). The replay checks each one again, and it takes none but from the shell, in a practice copy and directly
//!   behind the action that began it.
//! - **A step takes it back.** The write stands in no history.
//!
//! - **The box of the copy names a script that is not there.** The host copies the files and says which of them stay
//!   ([`Things::without`]).
//!
//! One write holds the records and, beside them, `session/things/<n>`, which says what each one was in the solve.
//! More than [`ROOM`] of blocks go into several writes.

use super::kept::{Boxed, Kept};
use super::*;
use crate::documents::SCRIPT_SUFFIX;
use crate::filter::FilterRecordView;
use crate::shell::Shell;
use crate::workspace::WorkspaceRecord;

/// The name under which the shell writes them. It is no row of H-08's table: nobody presses it.
pub const ROW: &str = "session.practice.things";
/// The prefix of the records that say what the things were in the solve: `session/things/<n>`, from 1.
pub const PREFIX: &str = "session/things/";
/// How many bytes of blocks and names one write holds, a quarter of a frame of the journal: a block has every quotation mark
/// of its text marked there.
const ROOM: usize = 4 << 20;
/// What the journal writes of a record beside its name, and more: the digest of its value.
const ENTRY: usize = 128;

/// Which of the solver's things come along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds {
    pub macros: bool,
    pub filters: bool,
    pub keys: bool,
    pub layouts: bool,
    pub scripts: bool,
}

/// A kind of things, in the order in which they are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Macro,
    MacroNote,
    MacroSockets,
    /// The values of one construction of the last buffer ([`endgame`]), which count as a macro of the solver's.
    LastBuffer,
    /// The word that the solver keeps as their reference ([`reference`]), which counts as a macro of theirs too.
    Reference,
    Set,
    SavedFilter,
    AppliedFilter,
    GripMap,
    Arrangement,
    /// The place of a `.6cs` file in the box.
    Script,
    /// The place of another file in the box: a log or a notebook.
    BoxedFile,
    /// The filter in the editor, which no row has applied or saved.
    StagedFilter,
    /// A place that the solver marked (`session.checkpoint.save`).
    MarkedPlace,
}

impl Kind {
    /// The kind of the record `name`; `None` for a record that stays in the solve.
    fn of(name: &str) -> Option<Kind> {
        Some(match name {
            SLOT_MAP_RECORD => Kind::GripMap,
            HAND => Kind::Arrangement,
            filter::FILTER_APPLY_RECORD => Kind::AppliedFilter,
            filter::FILTER_DRAFT_RECORD => Kind::StagedFilter,
            reference::RECORD => Kind::Reference,
            _ if name.starts_with(MACRO_PREFIX) => Kind::Macro,
            _ if name.starts_with(NOTE_PREFIX) => Kind::MacroNote,
            _ if name.starts_with(sockets::PREFIX) => Kind::MacroSockets,
            _ if name.starts_with(endgame::PREFIX) => Kind::LastBuffer,
            _ if name.starts_with(SAVED_SET_PREFIX) => Kind::Set,
            _ if name.starts_with(filter::FILTER_SAVED_PREFIX) => Kind::SavedFilter,
            _ if name.starts_with(marks::MARK_PREFIX) => Kind::MarkedPlace,
            _ if name.starts_with(BOX_PREFIX) && name.ends_with(SCRIPT_SUFFIX) => Kind::Script,
            _ if name.starts_with(BOX_PREFIX) => Kind::BoxedFile,
            _ => return None,
        })
    }

    fn comes(self, kinds: Kinds) -> bool {
        match self {
            Kind::Macro | Kind::MacroNote | Kind::MacroSockets | Kind::LastBuffer | Kind::Reference => kinds.macros,
            // A filter names sets, and a program calls them by their names.
            Kind::Set | Kind::SavedFilter | Kind::AppliedFilter => kinds.filters,
            Kind::GripMap => kinds.keys,
            Kind::Arrangement => kinds.layouts,
            Kind::Script => kinds.scripts,
            // They stay whatever the solver chooses, and are told ([`reads`]).
            Kind::BoxedFile | Kind::StagedFilter | Kind::MarkedPlace => true,
        }
    }
}

/// Whether the write of this file keeps records of this name.
pub(super) fn keeps(name: &str) -> bool {
    name.starts_with(PREFIX) || Kind::of(name).is_some()
}

/// What a record was in the solve that it comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Was {
    version: u64,
    /// The action of that solve that wrote it, by which a stored filter names it. In a copy of a copy it is still the
    /// action of the first solve.
    pub(super) order: u64,
    /// When that was, as a note of the solve says it.
    pub(super) saved: Option<String>,
}

impl Was {
    fn to_json(&self) -> Value {
        let number = |n: u64| Value::Int(n as i64);
        let saved = self.saved.clone().map_or(Value::Null, Value::String);
        json::object([("order", number(self.order)), ("saved", saved), ("version", number(self.version))])
    }

    /// Reads [`Was::to_json`]'s form and no other.
    fn from_json(value: &Value) -> Option<Was> {
        let number = |key: &str| nat(value.get(key)).filter(|&n| n > 0 && n < i64::MAX as u64);
        let saved = value.get("saved")?.as_str().map(str::to_owned);
        let was = Was { version: number("version")?, order: number("order")?, saved };
        (was.to_json() == *value).then_some(was)
    }
}

/// What the record `session/things/<n>` of a write says: the solve's name and what each of the other records was there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Index {
    from: String,
    was: BTreeMap<String, Was>,
}

impl Index {
    fn value(&self) -> RecordValue {
        let was = self.was.iter().map(|(name, was)| (name.clone(), was.to_json())).collect();
        let payload = json::object([("from", Value::String(self.from.clone())), ("things", Value::Object(was))]);
        let provenance = format!("{ROW}/{}", digest(&payload));
        RecordValue { payload, provenance }
    }

    /// Reads [`Index::value`]'s form and no other.
    fn read(value: &RecordValue) -> Option<Index> {
        let things = value.payload.get("things")?.as_object()?;
        let was = things.iter().map(|(name, was)| Some((name.clone(), Was::from_json(was)?))).collect::<Option<_>>()?;
        let index = Index { from: value.payload.get("from")?.as_str()?.to_owned(), was };
        (index.value() == *value).then_some(index)
    }

    /// The index of `transaction`, if it is a write of this file.
    pub(super) fn of(transaction: &Transaction) -> Option<Index> {
        let mut records = transaction.records.iter().filter(|_| transaction.row == ROW);
        Index::read(records.find(|write| write.name.starts_with(PREFIX))?.value.as_ref()?)
    }

    pub(super) fn version(&self, name: &str) -> Option<u64> {
        Some(self.was.get(name)?.version)
    }

    pub(super) fn was(&self, name: &str) -> Option<&Was> {
        self.was.get(name)
    }
}

/// A record of the solve, shared with it.
#[derive(Clone, Debug)]
struct Thing {
    kind: Kind,
    name: String,
    value: Arc<RecordValue>,
    was: Was,
}

/// The solver's things as they stood in a solve when the copy was asked for. It holds the solve's values themselves, so
/// reading them copies no word, and a worker can write them.
#[derive(Clone, Debug)]
pub struct Things {
    from: String,
    model: String,
    things: Vec<Thing>,
    /// What else stays ([`Things::without`]).
    stay: Vec<Left>,
    /// How many there are of the kinds that the solver leaves out.
    out: BTreeMap<Kind, usize>,
    /// Every part block that the solve keeps.
    blocks: Arc<BTreeMap<String, String>>,
}

/// A thing that stays in the solve, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub kind: Kind,
    /// Its name as the solver knows it.
    pub name: String,
    pub why: String,
}

/// What came into a copy and what did not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brought {
    pub came: BTreeMap<Kind, usize>,
    /// What the solver left out.
    pub out: BTreeMap<Kind, usize>,
    pub left: Vec<Left>,
    /// The answers to the writes, in their order. Each one is the action behind the one before it.
    pub receipts: Vec<Receipt>,
}

impl Brought {
    pub fn came(&self, kind: Kind) -> usize {
        self.came.get(&kind).copied().unwrap_or(0)
    }
}

impl Things {
    /// The saved sets among them that can be read.
    pub fn sets(&self) -> Vec<SavedSet> {
        let sets = self.things.iter().filter(|thing| thing.kind == Kind::Set);
        let read = sets.filter_map(|thing| SavedSet::from_payload(&thing.value.payload).ok());
        read.map(|stored| stored.set).collect()
    }

    /// Whether one of them is a saved set or a saved filter with the name `name`: a filter finds both by it.
    pub fn named(&self, name: &str) -> bool {
        let names = |thing: &Thing| {
            matches!(thing.kind, Kind::Set | Kind::SavedFilter) && shown(thing.kind, &thing.name) == name
        };
        self.things.iter().any(names)
    }

    /// The scripts among them, each by the name of its file.
    pub fn scripts(&self) -> impl Iterator<Item = &str> {
        let scripts = self.things.iter().filter(|thing| thing.kind == Kind::Script);
        scripts.map(|thing| &thing.name[BOX_PREFIX.len()..])
    }

    /// The same without the scripts that `stay`, each by the name of its file with the reason.
    pub fn without(&self, stay: &BTreeMap<String, String>) -> Things {
        let mut less = self.clone();
        less.things.retain(|thing| thing.kind != Kind::Script || !stay.contains_key(&thing.name[BOX_PREFIX.len()..]));
        let left = |(name, why): (&String, &String)| Left { kind: Kind::Script, name: name.clone(), why: why.clone() };
        less.stay.extend(stay.iter().map(left));
        less
    }

    /// Whether these are the things `others`, each of the same version and value. Where a thing comes from is no matter.
    pub fn same(&self, others: &Things) -> bool {
        let of = |thing: &Thing| (thing.name.clone(), thing.was.version, thing.value.clone());
        self.things.iter().map(of).eq(others.things.iter().map(of))
    }

    /// Those that a copy can take, and the others with the reasons.
    fn sorted(&self) -> (Vec<&Thing>, Vec<Left>) {
        let (mut come, mut left) = (Vec::new(), self.stay.clone());
        let mut macros = BTreeSet::new();
        for thing in &self.things {
            let whole = reads(thing.kind, &thing.name, &thing.value, &self.model).and_then(|()| match thing.kind {
                Kind::MacroNote | Kind::MacroSockets if !macros.contains(of_macro(thing.kind, &thing.name)) => {
                    Err("the macro that it belongs to does not come along".to_owned())
                }
                _ => Ok(()),
            });
            match whole {
                Ok(()) => {
                    if thing.kind == Kind::Macro {
                        macros.insert(&thing.name[MACRO_PREFIX.len()..]);
                    }
                    come.push(thing);
                }
                Err(why) => left.push(Left { kind: thing.kind, name: shown(thing.kind, &thing.name), why }),
            }
        }
        (come, left)
    }
}

/// The name of the macro that the note or the list of sockets `name` belongs to.
fn of_macro(kind: Kind, name: &str) -> &str {
    &name[if kind == Kind::MacroNote { NOTE_PREFIX.len() } else { sockets::PREFIX.len() }..]
}

/// The name of a thing as the solver knows it.
fn shown(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Macro => name[MACRO_PREFIX.len()..].to_owned(),
        Kind::MacroNote | Kind::MacroSockets => of_macro(kind, name).to_owned(),
        Kind::LastBuffer => name[endgame::PREFIX.len()..].to_owned(),
        Kind::Set => name[SAVED_SET_PREFIX.len()..].to_owned(),
        Kind::SavedFilter => filter::decode_saved_filter_name(name).unwrap_or_else(|| name.to_owned()),
        Kind::MarkedPlace => name[marks::MARK_PREFIX.len()..].to_owned(),
        Kind::Script | Kind::BoxedFile => name[BOX_PREFIX.len()..].to_owned(),
        Kind::AppliedFilter | Kind::GripMap | Kind::Arrangement | Kind::StagedFilter | Kind::Reference => String::new(),
    }
}

/// Whether `value` is one that the rows of its kind write into the record `name`, or why it is not. A saved filter of
/// another program or model is one that cannot be used in the solve either, and it stays so.
fn reads(kind: Kind, name: &str, value: &RecordValue, model: &str) -> Result<(), String> {
    let well = |well: bool, why: &str| if well { Ok(()) } else { Err(why.to_owned()) };
    match kind {
        Kind::Macro => {
            let read = Macro::read(&value.payload)?;
            well(macro_record(&read.name) == name, "its record has another name")?;
            let block =
                value.provenance == crate::macros::MACRO_PROVENANCE || crate::store::block_reads(&value.provenance);
            well(block, "what it says of its maker cannot be read")
        }
        Kind::MacroNote => well(macro_notes::read(name, value).is_some(), "it is not a note that the solver wrote"),
        Kind::MacroSockets => well(sockets::read(name, value).is_some(), "it is not a list of sockets"),
        // Whether they name something is checked where they are used, as in the solve.
        Kind::LastBuffer => well(endgame::read(name, value).is_some(), "they are not the values of a construction"),
        // A macro in it that did not come along, or another version of it, is said where the word is read.
        Kind::Reference => well(reference::read(name, value).is_some(), "it is not a word that the solver kept"),
        Kind::Set => {
            let set = crate::sets::preflight_saved_set(&value.payload, &name[SAVED_SET_PREFIX.len()..], model);
            set.map(|_| ()).map_err(|error| error.detail)
        }
        Kind::SavedFilter | Kind::AppliedFilter => {
            let view = filter::preflight_filter_record(name, &value.payload, &value.provenance, model);
            match view.map_err(|why| why.to_string())? {
                FilterRecordView::Saved(_) | FilterRecordView::Definition(_) => Ok(()),
                FilterRecordView::Unusable(_) if kind == Kind::SavedFilter => Ok(()),
                FilterRecordView::Unusable(why) => Err(why.to_string()),
                _ => Err("it only names a count of the session in which it was applied".to_owned()),
            }
        }
        Kind::GripMap => well(
            value.provenance == SLOT_MAP_PROVENANCE && SlotMap::from_payload(&value.payload).is_some(),
            "it is not a map of the grips",
        ),
        Kind::Arrangement => {
            well(value.provenance == HAND && hand_data(&value.payload), "it is not an arrangement of the window")
        }
        Kind::Script => {
            let well_named = name.len() > BOX_PREFIX.len() + SCRIPT_SUFFIX.len();
            let placed = Boxed::from_payload(&value.payload).is_some_and(|at| shelves::value_of(name, &at) == *value);
            well(well_named && placed, "it has no place in the box")
        }
        Kind::BoxedFile => Err("a practice copy takes only the scripts of the box".to_owned()),
        Kind::StagedFilter => Err("it stands in the editor of the solve and is not saved".to_owned()),
        Kind::MarkedPlace => Err("it names a turn of the solve, which the copy does not have".to_owned()),
    }
}

/// The blocks of the parts of `roots` that `kept` has, however deep.
fn parts<'b>(roots: impl Iterator<Item = &'b str>, kept: &'b BTreeMap<String, String>) -> BTreeMap<&'b str, &'b str> {
    let mut found = BTreeMap::new();
    let mut pending: Vec<&str> = roots.collect();
    while let Some(block) = pending.pop() {
        for part in crate::assistance::listed(block) {
            let Some((digest, part)) = kept.get_key_value(&part) else { continue };
            if found.insert(&**digest, &**part).is_none() {
                pending.push(part);
            }
        }
    }
    found
}

impl<S: Store> CommandLayer<S> {
    /// The solver's things of the `kinds` as they stand now, for a practice copy of this solve. It reads the names and
    /// shares the values, and [`Things::sorted`] judges them in the copy.
    pub fn things(&self, kinds: Kinds) -> Things {
        let mut out = BTreeMap::new();
        let thing = |(name, held): (&String, &WorkspaceRecord)| {
            let (kind, value) = (Kind::of(name)?, held.value.clone()?);
            if !kind.comes(kinds) {
                *out.entry(kind).or_insert(0) += 1;
                return None;
            }
            let origin = self.origins.get(name)?;
            let note = || self.ledger.notes.get(&origin.order).map(|note| note.utc.clone());
            let saved = match &origin.was {
                _ if kind != Kind::Macro => None,
                Some(was) => was.saved.clone(),
                None => note(),
            };
            let was = Was { version: held.version, order: origin.named(), saved };
            Some(Thing { kind, name: name.clone(), value, was })
        };
        let mut things: Vec<Thing> = self.records.iter().filter_map(thing).collect();
        things.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
        Things {
            from: self.revision.session.clone(),
            model: self.revision.identity.clone(),
            things,
            stay: Vec::new(),
            out,
            blocks: self.blocks.clone(),
        }
    }

    /// How many writes of this file the session has, if it is a practice copy in which nothing but them stands behind the
    /// action that began it.
    fn brought(&self) -> Option<u64> {
        let writes = self.records.range(PREFIX.to_owned()..).take_while(|(name, _)| name.starts_with(PREFIX)).count();
        (self.is_practice() && self.order == 1 + writes as u64).then_some(writes as u64)
    }

    /// Refuses a session that is no practice copy at its beginning.
    fn brings(&self) -> Result<(), Error> {
        if let Some(error) = &self.recovery {
            return Err(error.clone());
        }
        let detail = "a practice copy takes the things of its solve only where it begins";
        self.brought().map(|_| ()).ok_or_else(|| Error::new(code::ARGUMENT_FORM, detail))
    }

    /// The contract of a write of this file, live and on replay.
    pub(super) fn check_things(&self, writes: &[RecordWrite]) -> Result<(), String> {
        let before = self.brought().ok_or("a practice copy takes the things of its solve only where it begins")?;
        let number = format!("{PREFIX}{}", before + 1);
        let (own, things): (Vec<_>, Vec<_>) = writes.iter().partition(|write| write.name == number);
        let index = match own[..] {
            [RecordWrite { value: Some(value), .. }] => Index::read(value),
            _ => None,
        };
        let index = index.ok_or("the things do not say what they were in their solve")?;
        let names: BTreeSet<&str> = things.iter().map(|write| &*write.name).collect();
        if names.len() != things.len() || !names.iter().copied().eq(index.was.keys().map(String::as_str)) {
            return Err("the things are not those that the write names".to_owned());
        }
        for RecordWrite { name, value } in things {
            let (Some(kind), Some(value)) = (Kind::of(name), value) else {
                return Err(format!("`{name}` is none of the solver's things"));
            };
            if self.records.contains_key(name) {
                return Err(format!("`{name}` stands in the copy already"));
            }
            reads(kind, name, value, &self.revision.identity).map_err(|why| format!("`{name}`: {why}"))?;
            if matches!(kind, Kind::MacroNote | Kind::MacroSockets) {
                let of = macro_record(of_macro(kind, name));
                if !names.contains(&*of) && self.record(&of).is_none() {
                    return Err(format!("`{name}` belongs to no macro"));
                }
            }
        }
        Ok(())
    }

    /// Whether `stored` is a write that [`Shell::bring`] makes.
    pub(super) fn replay_things(&self, stored: &Transaction) -> Result<(), String> {
        let of_start = matches!(stored.caller, Caller::Shell) && stored.command.starts_with("start/");
        if !of_start || stored.confirm || stored.history != Some(Stands::Nowhere) {
            return Err("a write of the solver's things that does not begin a practice copy".to_owned());
        }
        if stored.result.as_deref() != Some(&*digest_of(&stored.records)) {
            return Err("the result of the solver's things is not their digest".to_owned());
        }
        self.check_things(&stored.records)
    }

    /// Writes `things` as one action with the command ID `command`.
    fn bring(&mut self, command: String, from: &str, things: &[&Thing], blocks: Vec<String>) -> Result<Receipt, Error> {
        let number = 1 + self.brought().unwrap_or(0);
        let was = things.iter().map(|thing| (thing.name.clone(), thing.was.clone())).collect();
        let index = Index { from: from.to_owned(), was };
        let first = RecordWrite { name: format!("{PREFIX}{number}"), value: Some(index.value()) };
        let written = things
            .iter()
            .map(|thing| RecordWrite { name: thing.name.clone(), value: Some(RecordValue::clone(&thing.value)) });
        let mut records: Vec<RecordWrite> = std::iter::once(first).chain(written).collect();
        // An action has its records in the order of their names.
        records.sort_by(|a, b| a.name.cmp(&b.name));
        let result = digest_of(&records);
        let writes = self.checked_writes(ROW, &result, Cow::Owned(records))?;
        let request = json::object([
            ("command", Value::String(command.clone())),
            ("result", Value::String(result)),
            ("row", Value::String(ROW.to_owned())),
            ("session", Value::String(self.revision.session.clone())),
        ]);
        let request = digest(&request);
        let meta = Meta {
            caller: Caller::Shell,
            command: command.clone(),
            row: ROW.to_owned(),
            request: request.clone(),
            confirm: false,
            stored: None,
        };
        let job = self.next_job();
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.blocks = blocks;
        let (job, status) = self.transact(adoption)?;
        match status {
            Status::Completed(_) => Ok(Receipt { command, request, job, status }),
            Status::Failed(error) | Status::Refused(error) => Err(error),
            _ => Err(Error::new(code::COMMIT_FATE, "the store cannot say whether the solver's things landed")),
        }
    }
}

fn digest_of(records: &[RecordWrite]) -> String {
    digest(&Value::Array(records.iter().map(RecordWrite::to_json).collect()))
}

impl Shell {
    /// Writes the solver's `things` into the practice copy `layer`, directly behind the action that began it.
    pub fn bring<S: Store>(&mut self, layer: &mut CommandLayer<S>, things: &Things) -> Result<Brought, Error> {
        layer.brings()?;
        let (come, left) = things.sorted();
        let mut came = BTreeMap::new();
        for thing in &come {
            *came.entry(thing.kind).or_insert(0) += 1;
        }
        let (mut rest, mut receipts) = (&come[..], Vec::new());
        while !rest.is_empty() {
            // The parts are those of the whole write, so each one is counted once.
            let (mut room, mut blocks) = (ROOM, BTreeMap::new());
            let fits = rest.iter().take_while(|thing| {
                let mut new = parts(std::iter::once(&*thing.value.provenance), &things.blocks);
                new.retain(|digest, _| !blocks.contains_key(digest));
                let needs = new.values().map(|block| block.len()).sum::<usize>() + thing.name.len() + ENTRY;
                let fits = room == ROOM || needs <= room;
                room = room.saturating_sub(needs);
                blocks.extend(new.into_iter().filter(|_| fits));
                fits
            });
            let (now, later) = rest.split_at(fits.count());
            let blocks = blocks.into_values().map(str::to_owned).collect();
            receipts.push(layer.bring(self.command_id(), &things.from, now, blocks)?);
            rest = later;
        }
        Ok(Brought { came, out: things.out.clone(), left, receipts })
    }
}
