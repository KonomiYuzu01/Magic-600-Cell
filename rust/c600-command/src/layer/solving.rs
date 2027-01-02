//! The solver owns one target and three independently undoable phase records. `solving/target` binds the
//! two picks to a mechanical head. `solving/draft/{prepare,core,cleanup}` are separate so an edit journals
//! only its own phase. `solving/draft` is a virtual record for preview, never a fourth, possibly stale copy.
//!
//! Parts are ordered. A turn or typed word keeps its literal signed letters, including inverses. A kept
//! word stores only its RecordRead (name, version and digest). This leaves room for saved revisions without
//! duplicating their letters or detaching them from admission. The phase is a list of instructions, not a
//! generic word. Like the grip map it has a reserved writer, and every referenced word still goes through
//! the ordinary record reader at preview. Even absent phases enter the read set. A saved macro is a part of
//! the same kind (P4-04, [`super::library`]): its pin, and its letters read again at each preview. A scramble is the
//! only part of the whole draft ([`super::scramble`]): its letters, and what it says of itself. A way of the program's
//! table is a part with its letters and `way`, which says so ([`super::setups::TableWay`]).
//!
//! `operation.cleanup.from_prepare` writes Cleanup as what undoes Prepare: Prepare's parts from the last to the first,
//! each undone. Letters are written out. A kept word or a macro stays named by the same pin with `"inverse": true`, so
//! the draft still says whose word it is ([`undoing`]); such a part is read as its record's letters, undone. A way of the
//! table keeps its `way` for the same reason.
//!
//! The solver may commit a beginning of the draft: its first turns. `{"making": {"take": k}, "of": n}` as the word of
//! `operation.phase.edit` says so before that commit, in the record `solving/draft/making` with the state that the puzzle
//! has then. It stands in no history. When the next state is the commit of just these turns, they are no steps of the
//! draft any more, and what follows them stands in Core ([`CommandLayer::follow_draft`]). The journal alone says it, so a
//! kill at any place between the two leaves the whole draft or the rest of it, and an undo of the commit brings the whole
//! back. A mark that no such commit follows says nothing.
//!
//! Where the beginning ends inside a word, its other turns stand there one by one, and their letters do not say whose they
//! are. So the draft remembers the word that each was cut from ([`Cut`]), and the rest of a program's word stays the
//! program's ([`CommandLayer::whose`]). That follows from the journal too: the rows that go on from what stands say which
//! turns stay, and no record holds the mark.
//!
//! While Cleanup is what undoes Prepare it stays so: a row that writes Prepare writes Cleanup with it, as one action and one
//! step of the desk's history ([`CommandLayer::solving_writes`]). A Cleanup that is anything else, or that is empty, stays
//! as it is.
//!
//! `operation.phase.edit` also takes the whole draft at once, `{"row": {"there": [...], "act": [...]}, "of": n}`: Prepare,
//! Core, and Cleanup as what undoes Prepare. A part that stands in the draft is named by its place, counted from 0 through
//! the three phases, and so keeps its pin, its way and its direction. A new one is `{"letters": [...]}` or `{"macro": ref}`.
//! `of` is the count of the workspace records that the places were read at ([`CommandLayer::whole_draft`]).
//!
//! A commit of the draft empties it (owner, 31 December 2026, Q5.3): what it holds is still to be done. No record is
//! written for that, since the draft's records are the solver's own steps. [`Drafted`] derives it from the actions, so an
//! undo of the commit brings the steps back. The steps stand in the history of the desk and the commits in that of the
//! moves (ADR-D01.14), and either goes back without the other: the draft is as the newest one that still stands left
//! it. So an undo of a commit leaves a draft that the solver has gone on with since as it is. `operation.phase.edit` of
//! the word `{"record": "solving/draft"}` takes the same steps into the draft again and undoes nothing: it writes its
//! phase as it is, and names the draft as its writer. Where a beginning had been committed before them the records hold its
//! turns too, so then it writes Core as what was left ([`CommandLayer::made_last`]).

use super::library::{MACRO_ADD_ROW, MACRO_REPLACE_ROW};
use super::scramble::{Scramble, SCRAMBLE_ROW};
use super::setups::{keeping_ways, result_of, TableWay};
use super::*;
use crate::Shell;

/// The frozen row carries IDs only. The window must send picks through
/// [`Shell::set_picked_target`] so both picture revisions are checked at dispatch.
pub const TARGET_ROW: &str = "target.current.set";
pub const APPEND_ROW: &str = "operation.phase.append_twist";
pub const EDIT_ROW: &str = "operation.phase.edit";
pub const FROM_PREPARE_ROW: &str = "operation.cleanup.from_prepare";

pub(super) const TARGET: &str = "solving/target";
pub const DRAFT: &str = "solving/draft";
/// The beginning of the names of the records of the three phases.
pub(super) const PHASE_PREFIX: &str = "solving/draft/";
pub(super) const PREPARE: &str = "solving/draft/prepare";
pub(super) const CORE: &str = "solving/draft/core";
pub(super) const CLEANUP: &str = "solving/draft/cleanup";
/// How much of the draft the solver is about to commit ([the module](self)). It is no phase.
const MAKING: &str = "solving/draft/making";
const PHASES: [(&str, &str); 3] = [("Prepare", PREPARE), ("Core", CORE), ("Cleanup", CLEANUP)];

/// The member of a phase's part that says that its letters are a scramble.
pub(super) const SCRAMBLED: &str = "scramble";
/// The member of a phase's part that says that its named word is played backwards.
pub(super) const INVERSE: &str = "inverse";

pub(super) fn row(id: &str) -> bool {
    matches!(id, TARGET_ROW | APPEND_ROW | EDIT_ROW | SCRAMBLE_ROW | FROM_PREPARE_ROW)
        || matches!(id, MACRO_ADD_ROW | MACRO_REPLACE_ROW)
}

pub(super) fn reserved(name: &str) -> bool {
    matches!(name, TARGET | DRAFT) || name.starts_with(PHASE_PREFIX)
}

/// The phase whose record `name` is.
pub(super) fn phase_named(name: &str) -> Option<&'static str> {
    PHASES.iter().find(|(_, record)| *record == name).map(|(phase, _)| *phase)
}

/// Whether `name` is the record of one of the three phases.
pub(super) fn phase(name: &str) -> bool {
    phase_named(name).is_some()
}

fn form(detail: &str) -> Error {
    Error::new(code::ARGUMENT_FORM, detail)
}

fn invalid(detail: &str) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

/// The `draft` operand for operation.preview.
pub fn draft_ref() -> Value {
    json::object([("record", text(DRAFT))])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentTarget {
    pub piece: i64,
    pub destination: i64,
    pub current: bool,
}

/// One phase of the draft as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftPhase {
    /// `Prepare`, `Core` or `Cleanup`.
    pub phase: &'static str,
    /// The phase's record, which `macro.save` takes as `{"record": record}`.
    pub record: &'static str,
    /// The parts in order: `{"letters": [...]}`, a way of the table's `{"letters", "way"}`, or a kept word's or macro's
    /// `{"record", "digest", "version"}`.
    pub parts: Vec<Value>,
    /// The phase's turns, or why it gives none.
    pub word: Result<Vec<i64>, Error>,
}

/// What the draft shows of its three records after its commits ([the module](self)). A phase is empty from the commit of the
/// draft on until a later step writes it.
#[derive(Clone, Debug, Default)]
pub(super) struct Drafted {
    /// The commits of the draft, by their order, also those that an undo took back.
    taken: BTreeMap<u64, Taken>,
    /// The steps that wrote a phase, in the same way, and what stood after each.
    steps: BTreeMap<u64, Left>,
    /// Those of both that an undo took back.
    undone: BTreeSet<u64>,
    /// The newest commit of the draft that stands, and the newest step.
    last: Option<u64>,
    step: Option<u64>,
    /// As the newer one of the two left the draft.
    left: Left,
}

/// What stands in the draft where its records do not say it.
#[derive(Clone, Debug, Default)]
struct Left {
    /// The phases that are empty, whatever their records hold.
    emptied: [bool; 3],
    /// What stands in Core, whatever its record holds, since a beginning of the draft was committed.
    rest: Option<Arc<[Value]>>,
    /// The parts of the three phases while one of them is a turn that was cut from a word.
    cut: Option<Arc<[Vec<Stood>; 3]>>,
}

/// A part of the draft, and the word that it was cut from when a beginning ended inside that.
type Stood = (Value, Option<Cut>);

/// A part as it is asked whose it is ([`CommandLayer::whose`]).
type Asked<'a> = (&'a Value, Option<&'a Cut>);

/// The word that a turn of the draft was cut from, and its place there: none in a word that was played backwards, and none
/// once the turn is undone, since what undoes a word is another word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cut {
    of: Whole,
    at: Option<usize>,
}

/// A word that a beginning ended in: one that was kept, by the block that it had then, or letters that the solver entered,
/// which may have been handed out.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Whole {
    Kept(Arc<str>),
    Entered(Arc<[i64]>),
}

/// A commit of the draft: the step that the draft was at, the phases that held its steps, how many turns they were, the
/// opening, and what it found and left.
#[derive(Clone, Debug)]
struct Taken {
    step: Option<u64>,
    held: [bool; 3],
    turns: usize,
    epoch: u64,
    scramble: bool,
    found: Left,
    left: Left,
}

impl Drafted {
    /// The draft as the newest of its commits and steps that still stand left it.
    fn settle(&mut self) {
        let stands = |order: &&u64| !self.undone.contains(order);
        self.last = self.taken.keys().rev().find(stands).copied();
        self.step = self.steps.keys().rev().find(stands).copied();
        self.left = match (self.last, self.step) {
            (Some(last), step) if Some(last) > step => self.taken[&last].left.clone(),
            (_, Some(step)) => self.steps[&step].clone(),
            _ => Left::default(),
        };
    }
}

/// What a practice copy takes over of the solver's draft ([`CommandLayer::carried_draft`]). Empty for an empty draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarriedDraft {
    /// The letters of Prepare, Core and Cleanup.
    pub words: [Vec<i64>; 3],
    /// The arguments of [`SCRAMBLE_ROW`] when the draft is a scramble, which that row draws again.
    pub scramble: Option<Value>,
    /// The arguments of [`super::setups::USE`] that put the draft's way of the table around Core again. The copy refuses
    /// them where the solver would have to name the place anew; the letters stand there all the same.
    pub way: Option<Value>,
    /// The lines of the copy's list of words that the solver is not known to have made ([`Store::hand_out`]).
    pub handed: Vec<u8>,
}

impl Shell {
    /// A pick is an ID and the revision of the picture it came from. The frozen row carries only IDs.
    /// Check both pictures and send under the same mutable borrow, without queuing an unbound ID pair.
    pub fn set_picked_target<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        piece: Option<(i64, &Revision)>,
        destination: Option<(i64, &Revision)>,
    ) -> Result<Receipt, Error> {
        let (Some((piece, from)), Some((destination, to))) = (piece, destination) else {
            return Err(form("select both a piece and a destination"));
        };
        let now = layer.revision();
        if from != now || to != now {
            return Err(Error::new(code::REVISION_CHANGED, "the pick belongs to another revision"));
        }
        let args = json::object([("piece", Value::Int(piece)), ("destination", Value::Int(destination))]);
        self.invoke(layer, TARGET_ROW, args)
    }
}

/// Read only a literal `word[+1, -12]` (notation 3.4). The notation crate reads signed generators and
/// produces the display echo. Its turns can coalesce, so never recover letters from the echo.
pub fn typed_word(input: &str) -> Result<(Vec<i64>, String), Error> {
    let bad = || form("expected a complete word of signed generators");
    let body = input
        .trim()
        .strip_prefix("word")
        .and_then(|s| s.trim_start().strip_prefix('['))
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(bad)?;
    if body.trim().is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let letters = body.split(',').map(|s| s.trim().parse::<i32>().map_err(|_| bad())).collect::<Result<Vec<_>, _>>()?;
    let turns = c600_names::turns(&letters).map_err(|_| bad())?;
    Ok((letters.into_iter().map(i64::from).collect(), c600_names::word_text(&turns)))
}

pub(super) fn literal(letters: Vec<i64>) -> Value {
    json::object([("letters", Value::Array(letters.into_iter().map(Value::Int).collect()))])
}

pub(super) fn parts(record: &RecordValue) -> Option<&[Value]> {
    record.payload.get("parts")?.as_array()
}

/// The word that undoes `letters`: from the last to the first, each turned back. A number that is no letter of the kernel
/// gives one that is none either.
pub(super) fn undone(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|letter| letter.wrapping_neg()).collect()
}

/// The part that undoes `item`, or none of a scramble, which is only undone as a whole.
pub(super) fn undoing(item: &Value) -> Option<Value> {
    if let Some(letters) = entered(item) {
        return Some(literal(undone(&letters)));
    }
    if let Some(way) = TableWay::of(item) {
        return Some(way.part(undone(&spelled(item)?)));
    }
    let mut pin = item.as_object().filter(|fields| fields.contains_key("record"))?.clone();
    if pin.remove(INVERSE).is_none() {
        pin.insert(INVERSE.to_owned(), Value::Bool(true));
    }
    Some(Value::Object(pin))
}

/// The parts that undo `items`, which stand in Prepare.
fn cleanup_of(items: &[Value]) -> Result<Vec<Value>, Error> {
    if items.is_empty() {
        return Err(invalid("Prepare is empty, so there is nothing that Cleanup could undo"));
    }
    let undone = items.iter().rev().map(undoing).collect::<Option<_>>();
    undone.ok_or_else(|| invalid("Prepare holds a scramble, which Cleanup does not undo"))
}

/// Cleanup where it follows a Prepare of `items`: nothing undoes nothing.
fn following(items: &[Value]) -> Result<Vec<Value>, Error> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    cleanup_of(items)
}

/// The parts of each phase of `layer`'s draft, with the phase's name.
pub(super) fn phases<S: Store>(layer: &CommandLayer<S>) -> [(&'static str, &[Value]); 3] {
    PHASES.map(|(phase, name)| (phase, layer.in_draft(name)))
}

/// The letters that the solver entered as the part `item`, which names no record and is no scramble and no way of the
/// table.
pub(super) fn entered(item: &Value) -> Option<Vec<i64>> {
    if item.get(SCRAMBLED).is_some() || item.get("way").is_some() {
        return None;
    }
    spelled(item)
}

/// The letters that the part `item` spells out, whoever they are from.
pub(super) fn spelled(item: &Value) -> Option<Vec<i64>> {
    item.get("letters")?.as_array()?.iter().map(Value::as_i64).collect()
}

/// Whether the phase in `value` has a part that the solver entered.
pub(super) fn has_letters(value: &RecordValue) -> bool {
    parts(value).is_some_and(|items| items.iter().any(|item| entered(item).is_some()))
}

fn names_macro(item: &Value) -> bool {
    item.get("record").and_then(Value::as_str).is_some_and(|name| name.starts_with(MACRO_PREFIX))
}

pub(super) fn phase_value(row: &str, name: &str, parts: Vec<Value>) -> RecordValue {
    let payload = json::object([("parts", Value::Array(parts))]);
    // Bind the reserved writer and phase to the literal content. A replay needs no menu or text parser.
    let provenance = format!("{row}/{name}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

/// The word of `args` that is the whole draft at once ([the module](self)).
fn whole<'a>(id: &str, args: &'a Value) -> Option<&'a Value> {
    args.get("word").filter(|word| id == EDIT_ROW && word.get("row").is_some())
}

/// The word of `args` that says how much of the draft the solver is about to commit ([the module](self)).
fn making<'a>(id: &str, args: &'a Value) -> Option<&'a Value> {
    args.get("word").filter(|word| id == EDIT_ROW && word.get("making").is_some())
}

/// The mark of a commit of the first `take` turns at the state `at`.
fn mark(take: usize, at: u64) -> RecordValue {
    let payload = json::object([("at", Value::Int(at as i64)), ("take", Value::Int(take as i64))]);
    let provenance = format!("{EDIT_ROW}/{MAKING}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

/// The marks that `next`, all steps of the row after an edit of the whole of it, have from `stood`, the steps before it. The
/// journal says what stands then, not which step the solver named by its place, so a step that stood is that step: what is
/// the same at both ends, and then each that has an equal one between them, in their order. All the others are typed. Where
/// one of several equal turns beside each other was taken out nobody can say which, and the one that is the least likely to be
/// the solver's stays ([`others_sign`]).
fn still_cut(stood: &[Stood], next: &[&Value]) -> Vec<Option<Cut>> {
    let (head, tail) = ends(stood, next);
    let (from, to) = (stood.len() - tail, next.len() - tail);
    let mut free: Vec<&Stood> = stood[head..from].iter().collect();
    let mut marks: Vec<Option<Cut>> = stood[..head].iter().map(|(_, cut)| cut.clone()).collect();
    marks.extend(next[head..to].iter().map(|item| {
        let at = free.iter().position(|(stood, _)| stood == *item)?;
        free.remove(at).1.clone()
    }));
    if let ([(out, cut @ Some(_))], true) = (&stood[head..from], head == to) {
        let beside = (0..head).rev().take_while(|&at| stood[at].0 == *out);
        let least = beside.min_by_key(|&at| others_sign(&marks[at])).map(|at| &mut marks[at]);
        least.filter(|mark| others_sign(mark) < others_sign(cut)).into_iter().for_each(|mark| *mark = cut.clone());
    }
    marks.extend(stood[from..].iter().map(|(_, cut)| cut.clone()));
    marks
}

/// How much the journal says that a turn with the mark `cut` is not the solver's: a kept word has somebody else's block, and
/// letters that were entered may have been handed out, which a replay does not know.
fn others_sign(cut: &Option<Cut>) -> usize {
    cut.as_ref().map_or(0, |cut| if matches!(cut.of, Whole::Kept(_)) { 2 } else { 1 })
}

/// How many steps are the same in `stood` and `next` from the first one on, and of the others from the last one back.
fn ends(stood: &[Stood], next: &[&Value]) -> (usize, usize) {
    let head = stood.iter().zip(next).take_while(|((stood, _), next)| stood == **next).count();
    let back = stood[head..].iter().rev().zip(next[head..].iter().rev());
    (head, back.take_while(|((stood, _), next)| stood == **next).count())
}

/// Whether `value` is a phase that the solver took back into the draft after its commit.
fn taken_back(value: &RecordValue) -> bool {
    value
        .provenance
        .strip_prefix(EDIT_ROW)
        .and_then(|rest| rest.strip_prefix('/')?.strip_prefix(DRAFT))
        .is_some_and(|rest| rest.strip_prefix('/').is_some_and(|digest| !digest.contains('/')))
}

impl<S: Store> CommandLayer<S> {
    /// The parts that stand in the draft in the phase of the record `name`: what the record holds, or nothing since the
    /// commit of its steps.
    pub(super) fn in_draft(&self, name: &str) -> &[Value] {
        self.read_draft(name).unwrap_or_default()
    }

    /// The same, or why the record is no phase.
    pub(super) fn read_draft(&self, name: &str) -> Result<&[Value], Error> {
        let at = PHASES.iter().position(|(_, record)| *record == name);
        if let Some(rest) = self.drafted.left.rest.as_deref().filter(|_| name == CORE) {
            return Ok(rest);
        }
        let held = self.record(name).filter(|_| !at.is_some_and(|at| self.drafted.left.emptied[at]));
        held.map_or(Ok(&[]), |value| parts(value).ok_or_else(|| invalid("invalid phase")))
    }

    /// The phase of the record `name` as a record has it: the record itself, or what is left of the draft since a beginning
    /// of it was committed, which no record holds. `None` where nothing stands in it.
    pub(super) fn phase_as_record(&self, name: &str) -> Option<Cow<'_, RecordValue>> {
        if let Some(rest) = self.drafted.left.rest.as_deref().filter(|_| name == CORE) {
            return Some(Cow::Owned(phase_value(EDIT_ROW, CORE, rest.to_vec())));
        }
        self.record(name).filter(|_| !matches!(self.read_draft(name), Ok([]))).map(Cow::Borrowed)
    }

    /// The record that takes the steps of the newest commit of the draft into it again, with its parts: that of the phase
    /// `name` as it is, which says so for every phase that held steps. Where a beginning had been committed before, the
    /// records hold its turns too, so there it is Core with what was left.
    fn made_last(&self, name: &'static str) -> (&'static str, &[Value]) {
        match self.drafted.last.and_then(|last| self.drafted.taken[&last].found.rest.as_deref()) {
            Some(rest) => (CORE, rest),
            None => (name, self.record(name).and_then(parts).unwrap_or_default()),
        }
    }

    /// The parts that the word with the digest `literal` was committed from: the draft as it stands, or its records as they
    /// are, which an older build committed again from where they were. Since a beginning was committed the records hold its
    /// turns too, so then they say nothing.
    pub(super) fn committed_phases(&self, literal: &str) -> Option<[&[Value]; 3]> {
        let made = |held: &[&[Value]; 3]| {
            let words: Result<Vec<_>, _> = held.iter().map(|items| self.read_phase(items, None)).collect();
            words.is_ok_and(|words| crate::macros::literal_digest(Alphabet::Full, &words.concat()) == literal)
        };
        let records = || PHASES.map(|(_, name)| self.record(name).and_then(parts).unwrap_or_default());
        let held = PHASES.map(|(_, name)| self.in_draft(name));
        [Some(held), self.drafted.left.rest.is_none().then(records)].into_iter().flatten().find(made)
    }

    /// What the draft keeps when its first `take` turns are committed, and those turns. A part that they end inside leaves
    /// its other turns one by one: what it was as a whole it is no more. `None` where the draft has no such beginning, or is
    /// a scramble, which is committed as a whole.
    fn beginning(&self, take: usize) -> Option<(Vec<i64>, Vec<Stood>)> {
        let (mut begun, mut rest) = (Vec::new(), Vec::new());
        for (item, cut) in PHASES.iter().flat_map(|(_, name)| self.cut_from(name)) {
            if item.get(SCRAMBLED).is_some() {
                return None;
            }
            if begun.len() == take {
                rest.push((item.clone(), cut.cloned()));
                continue;
            }
            let mut turns = self.read_phase(std::slice::from_ref(item), None).ok()?;
            let over = turns.split_off(turns.len().min(take - begun.len()));
            let of = if over.is_empty() { None } else { self.cut_word(item) };
            let forward = item.get(INVERSE).is_none();
            let cut = |at: usize| of.clone().map(|of| Cut { of, at: forward.then_some(at) });
            rest.extend(over.into_iter().zip(turns.len()..).map(|(letter, at)| (literal(vec![letter]), cut(at))));
            begun.extend(turns);
        }
        (take > 0 && begun.len() == take && !rest.is_empty()).then_some((begun, rest))
    }

    /// The word that the part `item` is, for the turns that are cut from it: `None` where nobody else than the solver has a
    /// part in it, and for a way of the table, which is no way any more when it is taken apart ([`keeping_ways`]).
    fn cut_word(&self, item: &Value) -> Option<Whole> {
        match item.get("record").and_then(Value::as_str) {
            Some(name) => {
                let block = self.kept_blocks([name].into_iter()).pop().filter(|block| library::others(block))?;
                Some(Whole::Kept(block.into()))
            }
            None => entered(item).map(|letters| Whole::Entered(letters.into())),
        }
    }

    /// The parts that stand in the draft in the phase of the record `name`, each with the word that it was cut from where
    /// somebody else than the solver made that.
    fn whose(&self, name: &str) -> Vec<Asked<'_>> {
        // The turns of one word stand together, and a long word is asked for once.
        let mut last: Option<(&Whole, bool)> = None;
        let mut items = self.cut_from(name);
        for (_, mark) in &mut items {
            let Some(cut) = *mark else { continue };
            let made = match last {
                Some((of, made)) if *of == cut.of => made,
                _ => self.whole_maker(&cut.of).is_some(),
            };
            last = Some((&cut.of, made));
            *mark = mark.filter(|_| made);
        }
        items
    }

    /// The same, whoever made it: a replay does not know whose the letters are that the solver entered.
    fn cut_from(&self, name: &str) -> Vec<Asked<'_>> {
        let at = PHASES.iter().position(|(_, record)| *record == name);
        let cut = self.drafted.left.cut.as_deref().and_then(|cut| Some(&cut[at?]));
        let mark = |at: usize, item: &Value| {
            let stood = cut.and_then(|cut| cut.get(at)).filter(|(stood, _)| stood == item);
            stood.and_then(|(_, cut)| cut.as_ref())
        };
        self.in_draft(name).iter().enumerate().map(|(at, item)| (item, mark(at, item))).collect()
    }

    /// The draft's parts with their marks when the action `t`, which writes a phase, has written it. `None` where no mark is
    /// left.
    fn cut_after(&self, t: &Transaction) -> Option<Arc<[Vec<Stood>; 3]>> {
        let writes: Vec<_> = t.record.iter().chain(&t.records).collect();
        let wrote = |name: &str| {
            let value = writes.iter().find(|write| write.name == name)?.value.as_ref();
            Some(value.and_then(parts).unwrap_or_default())
        };
        if writes.iter().any(|write| write.value.as_ref().is_some_and(taken_back)) {
            // Every phase that held steps comes back with it, as its record stands now. The one that is written need be none of
            // them, and then its record holds what was committed before; an older build brought the turns of a beginning back.
            let taken = self.drafted.taken.get(&self.drafted.last?)?;
            let found = taken.found.cut.as_deref()?;
            return Some(Arc::new(std::array::from_fn(|at| {
                let items = self.record(PHASES[at].1).filter(|_| taken.held[at]).and_then(parts).unwrap_or_default();
                let marks = still_cut(&found[at], &items.iter().collect::<Vec<_>>());
                items.iter().cloned().zip(marks).collect()
            })));
        }
        let stood = self.drafted.left.cut.as_deref()?;
        let bare = |items: &[Value]| -> Vec<Stood> { items.iter().map(|item| (item.clone(), None)).collect() };
        let [mut there, mut act, mut back] = stood.clone();
        let (next, core, undone) = (wrote(PREPARE), wrote(CORE), wrote(CLEANUP));
        if t.row == EDIT_ROW && t.kind == TransactionKind::Workspace {
            // Only an edit of the whole row takes steps from one phase to another: with the turns that undid its bracket, or
            // without them, or without the whole bracket. Where several of these say it as well, the one that leaves the
            // most turns of somebody else's. A phase that it does not write keeps its steps.
            let steps: Vec<&Value> = [next, core].into_iter().flatten().flatten().collect();
            let (from, to) = (next.map_or(&[][..], |_| &there), core.map_or(&[][..], |_| &act));
            let before = [[from, to, &back].concat(), [from, to].concat(), to.to_vec()];
            let same = |stood: &Vec<Stood>| {
                let (head, tail) = ends(stood, &steps);
                head + tail
            };
            let most = before.iter().map(same).max()?;
            let marks = before.iter().rev().filter(|stood| same(stood) == most).map(|stood| still_cut(stood, &steps));
            let others = |marks: &Vec<Option<Cut>>| {
                [2, 1].map(|least| marks.iter().filter(|cut| others_sign(cut) >= least).count())
            };
            let marks = marks.max_by_key(others)?;
            let mut steps = steps.into_iter().cloned().zip(marks);
            if let Some(items) = next {
                there = steps.by_ref().take(items.len()).collect();
            }
            if core.is_some() {
                act = steps.collect();
            }
        } else {
            // A turn or a word goes behind what stands, and every other row puts its own in the place of it.
            let adds = matches!(&*t.row, APPEND_ROW | MACRO_ADD_ROW);
            for (phase, items) in [(&mut there, next), (&mut act, core)] {
                let Some(items) = items else { continue };
                let mut next = bare(items);
                if adds && phase.iter().map(|(item, _)| item).eq(&items[..items.len().saturating_sub(1)]) {
                    next.iter_mut().zip(phase.drain(..)).for_each(|(next, stood)| *next = stood);
                }
                *phase = next;
            }
        }
        if let Some(items) = undone {
            back = bare(items);
            let typed = t.row == EDIT_ROW && t.kind == TransactionKind::Record;
            if !typed
                && cleanup_of(&there.iter().map(|(item, _)| item.clone()).collect::<Vec<_>>()).as_deref() == Ok(items)
            {
                let of = |cut: &Cut| Cut { of: cut.of.clone(), at: None };
                back.iter_mut().zip(there.iter().rev()).for_each(|(back, (_, cut))| back.1 = cut.as_ref().map(of));
            }
        }
        let next = [there, act, back];
        next.iter().flatten().any(|(_, cut)| cut.is_some()).then(|| Arc::new(next))
    }

    /// What the commit `t` leaves of the draft when it is that of the beginning that the solver said before it.
    fn made_beginning(&self, t: &Transaction) -> Option<(usize, Vec<Stood>)> {
        let said = &self.record(MAKING)?.payload;
        let take = usize::try_from(said.get("take")?.as_i64()?).ok()?;
        let at = said.get("at")?.as_i64()?;
        if t.revision.state as i64 != at + 1 {
            return None;
        }
        let (begun, rest) = self.beginning(take)?;
        (crate::macros::literal_digest(Alphabet::Full, &begun) == t.literal).then_some((take, rest))
    }

    /// The mark that `word` asks for, at the state that the puzzle has now.
    fn beginning_mark(&self, word: &Value) -> Result<RecordValue, Error> {
        let only = |value: &Value, count: usize| value.as_object().is_some_and(|fields| fields.len() == count);
        let shape =
            || form("a beginning is {\"making\": {\"take\": its turns}, \"of\": the count of the workspace records}");
        let said = word.get("making").filter(|said| only(word, 2) && only(said, 1)).ok_or_else(shape)?;
        let take = said.get("take").and_then(Value::as_i64).ok_or_else(shape)?;
        if word.get("of").and_then(Value::as_i64).ok_or_else(shape)? != self.revision.workspace as i64 {
            return Err(Error::new(code::REVISION_CHANGED, "the steps changed after this row was read"));
        }
        let take = usize::try_from(take).ok().filter(|&take| self.beginning(take).is_some());
        let take = take.ok_or_else(|| invalid("the draft has no such beginning"))?;
        Ok(mark(take, self.revision.state))
    }

    /// Step 10 for the draft, when the records stand as the action leaves them.
    pub(super) fn follow_draft(&mut self, t: &Transaction) {
        if let Some(order) = t.steps_over() {
            if self.drafted.taken.contains_key(&order) || self.drafted.steps.contains_key(&order) {
                match t.kind {
                    TransactionKind::Undo => self.drafted.undone.insert(order),
                    _ => self.drafted.undone.remove(&order),
                };
                self.drafted.settle();
            }
            return;
        }
        let committed = matches!((t.kind, &*t.row), (TransactionKind::Commit, "operation.execute"));
        if let Some(held) = committed.then(|| self.committed_phases(&t.literal)).flatten() {
            let turns = held.iter().filter_map(|items| self.read_phase(items, None).ok()).map(|word| word.len()).sum();
            let scramble = held.concat().iter().any(|item| item.get(SCRAMBLED).is_some());
            let held = held.map(|items| !items.is_empty());
            let (step, epoch, found) = (self.drafted.step, t.revision.epoch, self.drafted.left.clone());
            let left = Left { emptied: [true; 3], rest: None, cut: None };
            self.drafted.taken.insert(t.order, Taken { step, held, turns, epoch, scramble, found, left });
        } else if let Some((turns, rest)) = committed.then(|| self.made_beginning(t)).flatten() {
            let held = PHASES.map(|(_, name)| !self.in_draft(name).is_empty());
            let (step, epoch, found) = (self.drafted.step, t.revision.epoch, self.drafted.left.clone());
            let cut = rest.iter().any(|(_, cut)| cut.is_some());
            let cut = cut.then(|| Arc::new([Vec::new(), rest.clone(), Vec::new()]));
            let rest = rest.into_iter().map(|(item, _)| item).collect();
            let left = Left { emptied: [true, false, true], rest: Some(rest), cut };
            self.drafted.taken.insert(t.order, Taken { step, held, turns, epoch, scramble: false, found, left });
        }
        let mut wrote = t.record.iter().chain(&t.records).filter(|write| phase(&write.name)).peekable();
        if wrote.peek().is_some() {
            let held = self.drafted.last.map_or([false; 3], |last| self.drafted.taken[&last].held);
            let cut = self.cut_after(t);
            let Left { mut emptied, mut rest, .. } = self.drafted.left.clone();
            for write in wrote {
                let back = write.value.as_ref().is_some_and(taken_back);
                rest = rest.filter(|_| write.name != CORE);
                for (at, (_, name)) in PHASES.iter().enumerate() {
                    // What is taken back has one phase as its writer, which need not be one that held steps.
                    emptied[at] &= !if back { held[at] } else { *name == write.name };
                }
            }
            self.drafted.steps.insert(t.order, Left { emptied, rest, cut });
        }
        if self.drafted.taken.contains_key(&t.order) || self.drafted.steps.contains_key(&t.order) {
            self.drafted.settle();
        }
    }

    /// The turns of the draft that the solver committed in this opening, while no step was drafted since and none of them
    /// was taken back: what they can take back into it. A scramble is drawn again by its own row.
    pub fn just_committed(&self) -> Option<usize> {
        let taken = self.drafted.taken.get(&self.drafted.last?)?;
        let fresh = self.drafted.left.emptied == [true; 3]
            && taken.step == self.drafted.step
            && taken.epoch == self.revision.epoch
            && !taken.scramble;
        fresh.then_some(taken.turns)
    }

    pub fn current_target(&self) -> Option<CurrentTarget> {
        let value = &self.record(TARGET)?.payload;
        Some(CurrentTarget {
            piece: value.get("piece")?.as_i64()?,
            destination: value.get("destination")?.as_i64()?,
            current: self.jumbled.is_none()
                && value.get("head")?.as_str()? == self.revision.head
                && value.get("digest")?.as_str()? == self.state_digest(),
        })
    }

    pub(super) fn target_value(&self, args: &Value) -> Result<RecordValue, Error> {
        if self.state_digest() != self.revision.digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the head no longer matches the picked state"));
        }
        let id =
            |key| args.get(key).and_then(Value::as_i64).ok_or_else(|| form("select both a piece and a destination"));
        let (piece, destination) = (id("piece")?, id("destination")?);
        let positions = self.positions(&[piece, destination])?;
        let (picked, home) = (&positions[0], &positions[1]);
        if picked.orbit != home.orbit || (picked.orbit < 0 && piece != destination) {
            return Err(invalid("the destination is outside the piece's orbit"));
        }
        if picked.position.is_none() || self.occupants(&[destination])?[0].is_none() {
            return Err(invalid("the piece or destination is off the lattice"));
        }
        // Session and identity are fixed by the journal. Epoch changes on reopen, the same head survives.
        let payload = json::object([
            ("piece", Value::Int(piece)),
            ("destination", Value::Int(destination)),
            ("head", text(&self.revision.head)),
            ("state", Value::Int(self.revision.state as i64)),
            ("digest", text(&self.revision.digest)),
        ]);
        Ok(RecordValue { payload, provenance: TARGET_ROW.into() })
    }

    pub(super) fn solving_gate(&self, id: &str) -> Result<(), Error> {
        if id == SCRAMBLE_ROW {
            return self.scramble_mode();
        }
        self.retained_mode()?;
        if id == APPEND_ROW && self.twists.is_none() {
            return Err(Error::new(code::ROW_NOT_BUILT, "appending a twist needs the host's pinned twist menu"));
        }
        Ok(())
    }

    fn edit_parts(&self, word: &Value) -> Result<Vec<Value>, Error> {
        let only = |key| word.get(key).filter(|_| word.as_object().is_some_and(|o| o.len() == 1));
        if let Some(input) = only("text").and_then(Value::as_str) {
            let letters = typed_word(input)?.0;
            return Ok(if letters.is_empty() { Vec::new() } else { vec![literal(letters)] });
        }
        if let Some(recipe) = only("recipe") {
            if recipe.as_array().is_some_and(|steps| steps.is_empty()) {
                return Ok(Vec::new());
            }
            let recipe = self.kernel.recipe(recipe)?;
            return Ok(vec![literal(self.kernel.letters(&recipe)?.into_iter().map(i64::from).collect())]);
        }
        if let Some(name) = only("record").and_then(Value::as_str) {
            if reserved(name) {
                return Err(invalid("a draft cannot refer to itself or its target"));
            }
            if name.starts_with(MACRO_PREFIX) {
                return Err(form("a macro is added with its version, by macro.add"));
            }
            let pin = RecordRead::of(name, self.records.get(name));
            if pin.digest.is_empty() {
                return Err(invalid("no such record"));
            }
            return Ok(vec![pin.to_json()]);
        }
        Err(form("a phase word needs exactly one text, recipe or record"))
    }

    /// The one part that `macro.add` appends: a macro's pin, or a word as `operation.phase.edit` takes it.
    pub(super) fn added_part(&self, operand: &Value) -> Result<Value, Error> {
        let empty = || Error::new(c600_kernel::codes::RECIPE_SHAPE, "the word has no turns to add");
        self.word_part(operand)?.ok_or_else(empty)
    }

    /// [`Self::added_part`], or `None` for a word without turns. Every shipped correction has turns that only Jumble has, so
    /// none goes into this draft.
    pub(super) fn word_part(&self, operand: &Value) -> Result<Option<Value>, Error> {
        if let Some(id) = operand.get("correction").filter(|_| operand.as_object().is_some_and(|o| o.len() == 1)) {
            let id = id.as_i64().filter(|&id| id >= 0).ok_or_else(|| form("a correction is named by its number"))?;
            let broken = |error: c600_jumble::state::EngineError| Error::new(code::STATE_HASH_MISMATCH, &error.0);
            let known = c600_jumble::corrections::catalogue().map_err(broken)?;
            known.lookup(u32::try_from(id).unwrap_or(u32::MAX))?;
            let detail = format!("correction {id} has turns that only Jumble has");
            return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, detail));
        }
        if operand.get("version").is_some() {
            return Ok(Some(self.macro_pin(operand)?.to_json()));
        }
        Ok(self.edit_parts(operand)?.pop())
    }

    fn solving_value(&self, id: &str, args: &Value) -> Result<(&'static str, RecordValue), Error> {
        self.solving_gate(id)?;
        if id == TARGET_ROW {
            return Ok((TARGET, self.target_value(args)?));
        }
        if let Some(word) = making(id, args) {
            return Ok((MAKING, self.beginning_mark(word)?));
        }
        if id == FROM_PREPARE_ROW {
            if args.get("draft") != Some(&draft_ref()) {
                return Err(form("Cleanup is made from the Prepare of the draft in the window"));
            }
            let items = cleanup_of(self.in_draft(PREPARE))?;
            self.keeps_apart(id, &items)?;
            self.phases(Some(&mut Vec::new()), &[(CLEANUP, &items)])?;
            return Ok((CLEANUP, phase_value(id, CLEANUP, items)));
        }
        let phase = args.get("phase").and_then(Value::as_str);
        let &(_, name) = PHASES
            .iter()
            .find(|(label, _)| Some(*label) == phase)
            .ok_or_else(|| form("phase must be Prepare, Core or Cleanup"))?;
        let items = if id == APPEND_ROW {
            let twists = self.twists.as_ref().expect("solving_gate checked the pin");
            let binding = twist::binding(args)?;
            let resolved = rotation::resolve(&twists.context, Some(&twists.menu), &binding)?;
            let letters = rotation::retained_word(&twists.context, &resolved)?;
            if letters.is_empty() {
                return Err(Error::new(c600_kernel::codes::RECIPE_SHAPE, "the menu's identity item moves no piece"));
            }
            let mut items = self.in_draft(name).to_vec();
            items.push(literal(letters));
            items
        } else if id == MACRO_ADD_ROW {
            let operand = args.get("macro").ok_or_else(|| form("macro.add needs a macro or a word"))?;
            let mut items = self.in_draft(name).to_vec();
            items.push(self.added_part(operand)?);
            items
        } else if id == MACRO_REPLACE_ROW {
            let reference = args.get("macro").ok_or_else(|| form("macro.replace needs a macro"))?;
            vec![self.macro_pin(reference)?.to_json()]
        } else if id == SCRAMBLE_ROW {
            vec![self.scramble_part(args)?]
        } else if args.get("word") == Some(&draft_ref()) {
            self.just_committed().ok_or_else(|| invalid("no steps of the draft were just committed"))?;
            let (name, items) = self.made_last(name);
            return Ok((name, phase_value(id, DRAFT, items.to_vec())));
        } else {
            let items = self.edit_parts(args.get("word").ok_or_else(|| form("a phase needs a word"))?)?;
            match items.first().map(entered) {
                Some(Some(letters)) => keeping_ways(&letters, self.in_draft(name)),
                _ => items,
            }
        };
        self.keeps_apart(id, &items)?;
        self.phases(Some(&mut Vec::new()), &[(name, &items)])?;
        Ok((name, phase_value(id, name, items)))
    }

    /// Whether Cleanup is what undoes Prepare now, so that it follows it.
    fn cleanup_follows(&self) -> bool {
        cleanup_of(self.in_draft(PREPARE)).as_deref() == Ok(self.in_draft(CLEANUP))
    }

    /// Everything that a row of this file writes in its one action, in the order in which a journal keeps the records.
    pub(super) fn solving_writes(&self, id: &str, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        if let Some(word) = whole(id, args) {
            return self.whole_draft(word);
        }
        let (name, value) = self.solving_value(id, args)?;
        let mut writes = vec![RecordWrite { name: name.to_owned(), value: Some(value.clone()) }];
        let edits = matches!(id, EDIT_ROW | APPEND_ROW | MACRO_ADD_ROW | MACRO_REPLACE_ROW) && !taken_back(&value);
        if name == PREPARE && edits && self.cleanup_follows() {
            let there = parts(&value).unwrap_or_default();
            let back = following(there)?;
            // The same Prepare once more has the same Cleanup, and a journal keeps no write that changes nothing beside another.
            if back != self.in_draft(CLEANUP) {
                self.phases(Some(&mut Vec::new()), &[(PREPARE, there), (CLEANUP, &back)])?;
                writes.insert(0, RecordWrite { name: CLEANUP.to_owned(), value: Some(phase_value(id, CLEANUP, back)) });
            }
        }
        Ok(writes)
    }

    /// What `word`, the whole draft as the window's row of steps has it ([the module](self)), writes: the phases that it
    /// changes. A way of the table that the solver took apart stays one where its letters still stand together.
    fn whole_draft(&self, word: &Value) -> Result<Vec<RecordWrite>, Error> {
        self.solving_gate(EDIT_ROW)?;
        let shape = || {
            form("a row is {\"row\": {\"there\": [...], \"act\": [...]}, \"of\": the count of the workspace records}")
        };
        let only = |value: &Value, count: usize| value.as_object().is_some_and(|fields| fields.len() == count);
        let row = word.get("row").filter(|row| only(word, 2) && only(row, 2)).ok_or_else(shape)?;
        let list = |field: &str| row.get(field).and_then(Value::as_array).ok_or_else(shape);
        let (there, act) = (list("there")?, list("act")?);
        if word.get("of").and_then(Value::as_i64).ok_or_else(shape)? != self.revision.workspace as i64 {
            return Err(Error::new(code::REVISION_CHANGED, "the steps changed after this row was read"));
        }
        let standing = PHASES.map(|(_, name)| self.in_draft(name)).concat();
        let place = |step: &Value| step.as_i64().and_then(|at| usize::try_from(at).ok());
        let named: BTreeSet<usize> = there.iter().chain(act).filter_map(place).collect();
        let apart = |(at, item): &(usize, &Value)| !named.contains(at) && TableWay::of(item).is_some();
        let ways: Vec<Value> = standing.iter().enumerate().filter(apart).map(|(_, item)| item.clone()).collect();
        let read = |steps: &[Value]| -> Result<Vec<Value>, Error> {
            let (mut items, mut typed): (Vec<Value>, Vec<Vec<i64>>) = (Vec::new(), Vec::new());
            let enter = |items: &mut Vec<Value>, typed: &mut Vec<Vec<i64>>| {
                let kept = keeping_ways(&typed.concat(), &ways);
                let whole = kept.iter().any(|item| TableWay::of(item).is_some());
                items.extend(if whole { kept } else { typed.drain(..).map(literal).collect() });
                typed.clear();
            };
            for step in steps {
                if let Some(letters) = entered(step).filter(|letters| only(step, 1) && !letters.is_empty()) {
                    typed.push(letters);
                    continue;
                }
                enter(&mut items, &mut typed);
                items.push(match (step, step.get("macro").filter(|_| only(step, 1))) {
                    (Value::Int(_), _) => {
                        let item = place(step).and_then(|at| standing.get(at));
                        item.cloned().ok_or_else(|| form("no step of the draft stands at that place"))?
                    }
                    (_, Some(reference)) => self.macro_pin(reference)?.to_json(),
                    _ => return Err(form("a step is a place in the draft, letters or a macro")),
                });
            }
            enter(&mut items, &mut typed);
            Ok(items)
        };
        let (there, act) = (read(there)?, read(act)?);
        let next = [following(&there)?, act, there];
        self.keeps_apart(EDIT_ROW, &next.concat())?;
        self.fits(true, &next)?;
        let changed =
            [CLEANUP, CORE, PREPARE].into_iter().zip(next).filter(|(name, items)| self.in_draft(name) != items);
        let writes: Vec<RecordWrite> = changed
            .map(|(name, items)| RecordWrite { name: name.to_owned(), value: Some(phase_value(EDIT_ROW, name, items)) })
            .collect();
        if writes.is_empty() {
            return Err(invalid("the steps stand like that already"));
        }
        Ok(writes)
    }

    /// Whether Cleanup, Core and Prepare, in this order, are a draft that the kernel takes. A part whose record changed since
    /// it was drafted is no reason to refuse: only so can the solver take out one of two such parts.
    fn fits(&self, admit: bool, [back, act, there]: &[Vec<Value>; 3]) -> Result<(), Error> {
        let standing = PHASES.map(|(_, name)| self.in_draft(name)).concat();
        let stale = |item: &Value| {
            let read = self.read_phase(std::slice::from_ref(item), None);
            read.is_err_and(|error| error.code == code::REVISION_CHANGED)
        };
        let stood =
            |item: &Value| standing.contains(item) || undoing(item).is_some_and(|item| standing.contains(&item));
        let sound = |items: &[Value]| -> Vec<Value> {
            items.iter().filter(|item| !(stood(item) && stale(item))).cloned().collect()
        };
        let (back, act, there) = (sound(back), sound(act), sound(there));
        let mut reads = Vec::new();
        self.phases(admit.then_some(&mut reads), &[(CLEANUP, &back), (CORE, &act), (PREPARE, &there)]).map(|_| ())
    }

    pub(super) fn write_solving(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let mut writes = self.solving_writes(&invocation.row, &invocation.args)?;
        let mut meta = Meta::of(caller, invocation, request);
        if writes.len() > 1 || whole(&invocation.row, &invocation.args).is_some() {
            let writes = self.checked_writes(&invocation.row, &result_of(&writes), Cow::Owned(writes))?;
            let job = self.next_job();
            let adoption = self.workspace_adoption(meta, job, writes, None);
            return self.transact(adoption);
        }
        let RecordWrite { name, value } = writes.remove(0);
        if name == MAKING {
            // No way back of the desk's history is this one: it changes no step.
            meta.stored = Some(Some(Stands::Nowhere));
        }
        let adoption = self.plan_record(meta, name, value.expect("a phase or the target"));
        self.transact(adoption)
    }

    /// A replay verifies the pins against the earlier records in the journal, before any host reader
    /// is installed. Live reads also require the host's admission and collect dependencies.
    pub(super) fn read_phase(
        &self,
        items: &[Value],
        mut reads: Option<&mut Vec<RecordRead>>,
    ) -> Result<Vec<i64>, Error> {
        let mut letters = Vec::new();
        for item in items {
            let (from, inverse) = (letters.len(), item.get(INVERSE) == Some(&Value::Bool(true)));
            if let Some(name) = item.get("record").and_then(Value::as_str) {
                let held = self.records.get(name);
                // Undo and redo advance versions. Pin content (including provenance)
                // but put the current version in each new preview's read set.
                let current = RecordRead::of(name, held);
                let version = item.get("version").and_then(Value::as_i64).unwrap_or(0);
                if reserved(name)
                    || item.as_object().is_none_or(|fields| fields.len() != 3 + usize::from(inverse))
                    || version <= 0
                    || version as u64 > current.version
                    || current.digest.is_empty()
                    || item.get("digest").and_then(Value::as_str) != Some(&current.digest)
                {
                    return Err(self.changed(name));
                }
                if name.starts_with(MACRO_PREFIX) {
                    let value = held.and_then(|r| r.value.as_ref()).ok_or_else(|| invalid("no such macro"))?;
                    letters.extend(self.macro_turns(value, reads.is_some())?);
                    if let Some(reads) = reads.as_deref_mut() {
                        reads.push(current);
                    }
                } else if let Some(reads) = reads.as_deref_mut() {
                    let resolved = self.resolve_record(item, name)?;
                    letters.extend(resolved.letters);
                    reads.extend(resolved.reads);
                } else {
                    letters.extend(
                        held.and_then(|r| r.value.as_deref())
                            .and_then(RecordValue::operation)
                            .ok_or_else(|| invalid("no such word"))?,
                    );
                }
            } else {
                let moves = item
                    .get("letters")
                    .and_then(Value::as_array)
                    .filter(|a| !a.is_empty())
                    .filter(|_| {
                        item.as_object().is_some_and(|o| o.len() == 1)
                            || Scramble::of_part(item).is_some()
                            || TableWay::of(item).is_some()
                    })
                    .ok_or_else(|| invalid("a phase part needs letters or a pinned record"))?;
                for m in moves {
                    letters.push(m.as_i64().ok_or_else(|| invalid("invalid phase letter"))?);
                }
            }
            if inverse {
                let word = undone(&letters.split_off(from));
                letters.extend(word);
            }
        }
        if letters.is_empty() && !items.is_empty() {
            return Err(invalid("a referenced word must contain turns"));
        }
        Ok(letters)
    }

    /// The turns of the phase in `value` for a replay, with the blocks of the kept words in it ([`Self::kept_blocks`]) and
    /// whether the phase is one word. A replay does not know the words that were handed out.
    pub(super) fn phase_word(&self, value: &RecordValue) -> Result<(Vec<i64>, Vec<String>, bool), Error> {
        self.parts_word(parts(value).ok_or_else(|| invalid("invalid phase"))?, false)
    }

    /// The same of what stands in the draft in the phase of the record `name`, for the solver: a word that was handed out and
    /// that the solver entered counts as a kept one, and so does a word that turns of the draft were cut from.
    pub(super) fn drafted_word(&self, name: &str) -> Result<(Vec<i64>, Vec<String>, bool), Error> {
        self.asked_word(self.read_draft(name)?, &self.whose(name), true)
    }

    /// The same of the parts `items`, for the solver with `admit`, else for a replay.
    pub(super) fn parts_word(&self, items: &[Value], admit: bool) -> Result<(Vec<i64>, Vec<String>, bool), Error> {
        self.asked_word(items, &items.iter().map(|item| (item, None)).collect::<Vec<_>>(), admit)
    }

    fn asked_word(
        &self,
        items: &[Value],
        whose: &[Asked<'_>],
        admit: bool,
    ) -> Result<(Vec<i64>, Vec<String>, bool), Error> {
        if items.iter().any(|item| item.get(SCRAMBLED).is_some()) {
            return Err(invalid("a scramble is not saved as a macro"));
        }
        let mut reads = Vec::new();
        let letters = self.read_phase(items, admit.then_some(&mut reads))?;
        if let Some(whole) = self.entered_again(whose).filter(|_| admit) {
            return Ok((letters, vec![whole.block], true));
        }
        let blocks = match admit {
            true => self.phase_blocks(whose).0,
            false => self.kept_blocks(items.iter().filter_map(|item| item.get("record")?.as_str())),
        };
        // What undoes a word is another word, so its block does not stand for it alone.
        let single = matches!(whose, [(item, None)] if item.get(INVERSE).is_none());
        Ok((letters, blocks, single))
    }

    /// Who made the word that `items` spell together: the maker of the one word that all of them were cut from, where they
    /// follow each other as they did in it, or of a word that was handed out when the solver entered all of them
    /// ([`Self::handed_out`]). A part of a file's word is no word of the file's ([`Self::part_block`]).
    fn entered_again(&self, items: &[Asked<'_>]) -> Option<notes::Maker> {
        let of = |cut: &Cut| Some((cut.of.clone(), cut.at?));
        let row: Option<Vec<(Whole, usize)>> = items.iter().map(|(_, cut)| of((*cut)?)).collect();
        let row = row.filter(|row| row.windows(2).all(|two| (&two[0].0, two[0].1 + 1) == (&two[1].0, two[1].1)));
        if let Some(maker) = row.and_then(|row| self.whole_maker(&row.first()?.0)) {
            return Some(notes::Maker { block: self.part_block(maker.block, Some(Import::Parts)), ..maker });
        }
        let letters: Vec<Vec<i64>> = items.iter().map(|(item, _)| entered(item)).collect::<Option<_>>()?;
        self.handed_out(&letters.concat()).cloned()
    }

    /// Who made the word that turns were cut from, when that is somebody else than the solver.
    fn whole_maker(&self, of: &Whole) -> Option<notes::Maker> {
        match of {
            Whole::Kept(block) => Some(notes::Maker { block: block.to_string(), document: None, import: None }),
            Whole::Entered(letters) => self.handed_out(letters).cloned(),
        }
    }

    /// The blocks of the words in the phase `items`, each once and in order, with whether one of them is of letters that the
    /// solver entered after the word was handed out, or a turn that was cut from a word. Another turn among others is the
    /// solver's turn, whoever named it before: the draft does not say whether it was typed or pressed.
    fn phase_blocks(&self, items: &[Asked<'_>]) -> (Vec<String>, bool) {
        let (mut blocks, mut again): (Vec<String>, bool) = (Vec::new(), false);
        let uncut = items.iter().all(|(_, cut)| cut.is_none());
        let whole = self.entered_again(items).filter(|_| uncut && items.len() > 1);
        let mut add = |block: &String| {
            if !blocks.contains(block) {
                blocks.push(block.clone());
            }
        };
        let mut last = None;
        for (item, cut) in items {
            if let Some(cut) = cut {
                if last.replace(&cut.of) != Some(&cut.of) {
                    again = true;
                    self.whole_maker(&cut.of).iter().for_each(|maker| add(&maker.block));
                }
            } else if let Some(name) = item.get("record").and_then(Value::as_str) {
                self.kept_blocks([name].into_iter()).iter().for_each(&mut add);
            } else if let Some(letters) = entered(item).filter(|letters| letters.len() > 1) {
                if let Some(maker) = self.handed_out(&letters) {
                    again = true;
                    add(&maker.block);
                }
            }
        }
        if let Some(maker) = whole {
            again = true;
            add(&maker.block);
        }
        (blocks, again)
    }

    /// Whether a word of more than one turn that the solver entered into a phase of the draft, or all that one phase holds of
    /// them, is on the list of the words that were handed out, whoever its line names, or a turn was cut from a word that is
    /// not the solver's.
    pub(super) fn enters_a_handed_word(&self) -> bool {
        let listed = |letters: &[i64]| {
            let word = || crate::macros::literal_digest(Alphabet::Full, letters);
            letters.len() > 1 && self.ledger.proposed.get(&word()).is_some()
        };
        PHASES.iter().any(|(_, name)| {
            let words: Vec<Vec<i64>> = self.in_draft(name).iter().filter_map(entered).collect();
            let of = |of: &Whole| match of {
                Whole::Kept(_) => true,
                Whole::Entered(letters) => listed(letters),
            };
            let cut = || {
                let mut cut: Vec<&Whole> =
                    self.cut_from(name).iter().filter_map(|(_, cut)| Some(&(*cut)?.of)).collect();
                cut.dedup();
                cut.into_iter().any(of)
            };
            words.iter().any(|word| listed(word)) || listed(&words.concat()) || cut()
        })
    }

    /// The origin and the block of the draft when the solver entered words into it that were handed out
    /// ([`Self::handed_out`]), or when turns of it were cut from a word: of the one word that the whole draft is, or of a word
    /// made of all the draft's words. No record says so, and the solver may enter them whoever made them, so nothing is
    /// refused here. `None` for another draft, of which its records say enough. The ways of the table are none of these words.
    pub(super) fn typed_again(&self) -> Option<(Option<notes::Origin>, String)> {
        let phases = PHASES.map(|(_, name)| self.whose(name));
        let words = phases.concat();
        let words: Vec<Asked<'_>> = words.into_iter().filter(|(item, _)| TableWay::of(item).is_none()).collect();
        if let Some(maker) = self.entered_again(&words).filter(|maker| self.reads_maker(maker)) {
            return Some((self.maker_origin(&maker), maker.block));
        }
        let (mut blocks, mut again): (Vec<String>, bool) = (Vec::new(), false);
        for items in phases {
            let (found, entered) = self.phase_blocks(&items);
            again |= entered;
            for block in found {
                if !blocks.contains(&block) {
                    blocks.push(block);
                }
            }
        }
        let block = self.joined(&blocks).filter(|_| again)?;
        let made = notes::Maker { block, document: None, import: None };
        // As of a macro beside other steps nobody is said to have made the whole: the block says who had a part in it.
        let cut = words.iter().any(|(_, cut)| cut.is_some());
        // A commit would be refused with a block that the host's reader no longer reads, and nothing keeps the solver from
        // the letters (BND.13).
        self.reads_maker(&made).then(|| (self.maker_origin(&made).filter(|_| !cut), made.block))
    }

    /// Validate one recipe for the whole draft, with `replacements` in the place of their phases. A replacement
    /// checks its own admission, even when another phase has a stale source waiting for repair.
    /// Preview checks all sources and retains the boundaries between phases.
    pub(super) fn phases(
        &self,
        mut reads: Option<&mut Vec<RecordRead>>,
        replacements: &[(&str, &[Value])],
    ) -> Result<([Vec<i64>; 3], Option<Recipe>), Error> {
        self.retained_mode()?;
        let mut words = [Vec::new(), Vec::new(), Vec::new()];
        for ((_, name), word) in PHASES.into_iter().zip(&mut words) {
            if let Some((_, items)) = replacements.iter().find(|(phase, _)| *phase == name) {
                *word = self.read_phase(items, reads.as_deref_mut())?;
            } else {
                let items = self.read_draft(name)?;
                let editing = !replacements.is_empty();
                let admission = if editing { None } else { reads.as_deref_mut() };
                match self.read_phase(items, admission) {
                    Err(e) if editing && e.code == code::REVISION_CHANGED => continue,
                    result => *word = result?,
                }
            }
        }
        // The journal stores literal turns and pins, so repack each phase
        // independently. The kernel enforces the total primitive limit here
        // and validates the original step count and word lengths at edit.
        let steps: Vec<_> = words
            .iter()
            .flat_map(|word| word.chunks(WORD_CHUNK))
            .map(|chunk| {
                let moves = chunk.iter().copied().map(Value::Int).collect();
                json::object([("kind", text("word")), ("moves", Value::Array(moves))])
            })
            .collect();
        let recipe = if steps.is_empty() { None } else { Some(self.kernel.recipe(&Value::Array(steps))?) };
        Ok((words, recipe))
    }

    /// The solver's literal Prepare, Core and Cleanup words, in execution order. Missing phases are empty.
    pub fn current_draft(&self) -> Result<[Vec<i64>; 3], Error> {
        Ok(self.phases(Some(&mut Vec::new()), &[])?.0)
    }

    /// The three phases, each with its parts and its turns or its own problem, so that the window can say which phase
    /// a changed source stops.
    pub fn draft_phases(&self) -> [DraftPhase; 3] {
        PHASES.map(|(phase, record)| {
            let read = self.read_draft(record);
            let word = self.retained_mode().and_then(|()| {
                let items = read.as_ref().map_err(Error::clone)?;
                self.read_phase(items, Some(&mut Vec::new()))
            });
            DraftPhase { phase, record, parts: read.unwrap_or_default().to_vec(), word }
        })
    }

    /// The draft for a practice copy (K2; draft). The copy has no macro and no kept word, so it gets the letters of each
    /// phase, and beside them who made those that are not the solver's: there they are no more typed than here. A draft
    /// with a phase that gives no turns stays behind as a whole, since the half of a draft is another one.
    pub fn carried_draft(&self) -> CarriedDraft {
        let Ok(words) = self.current_draft() else { return CarriedDraft::default() };
        let held = phases(self);
        let whose = PHASES.map(|(_, name)| self.whose(name));
        if let Some((phase, part)) = held.iter().find_map(|(phase, items)| Some((phase, items.first()?))) {
            if let Some(made) = Scramble::of_part(part) {
                let number = |n: u64| Value::Int(n as i64);
                let args = [("length", number(made.length)), ("phase", text(phase)), ("seed", number(made.seed))];
                let args = json::object(args);
                // Another rule than the present one drew it, so the row would draw other letters.
                let same = self.scramble_part(&args).as_ref() == Ok(part);
                let drawn = CarriedDraft { words, scramble: Some(args), ..CarriedDraft::default() };
                return if same { drawn } else { CarriedDraft::default() };
            }
        }
        let way = held.iter().flat_map(|(_, items)| *items).find_map(TableWay::of);
        let way = way.map(|way| {
            let place = [("for", text(&way.named)), ("node", Value::Int(way.node)), ("orbit", Value::Int(way.orbit))];
            let place = place.into_iter().chain([("position", Value::Int(way.position))]);
            json::object([("row", Value::Object(place.map(|(key, value)| (key.to_owned(), value)).collect()))])
        });
        CarriedDraft { handed: self.carried_makers(&held, &whose, &words), words, scramble: None, way }
    }

    /// The lines that keep for the letters of `held`, whose turns are `words`, who made them ([`Self::whose`]). A copy holds
    /// the letters of a phase in one part, or in one before and one behind the way of the table, so each of these is named.
    fn carried_makers(
        &self,
        held: &[(&str, &[Value]); 3],
        whose: &[Vec<Asked<'_>>; 3],
        words: &[Vec<i64>; 3],
    ) -> Vec<u8> {
        let mut lines = String::new();
        let mut hand = |block: String, document: Option<String>, words: &[Vec<i64>]| {
            let words = words.iter().filter(|word| !word.is_empty());
            let words: Vec<String> = words.map(|word| crate::macros::literal_digest(Alphabet::Full, word)).collect();
            let maker = notes::Maker { import: None, block, document };
            lines.extend(maker.line(words.iter().map(String::as_str)));
        };
        // The solver's own block says nothing that the letters do not say.
        let made = |items: &[Asked<'_>]| {
            let mut blocks = self.phase_blocks(items).0;
            blocks.retain(|block| !library::own_block(block, &[]));
            let joined = self.joined(&blocks).filter(|block| crate::store::block_reads(block));
            joined.or_else(|| blocks.first().cloned())
        };
        let turns = |items: &[Value]| self.read_phase(items, None).unwrap_or_default();
        for (((_, items), whose), word) in held.iter().zip(whose).zip(words) {
            let Some(block) = made(whose) else { continue };
            let around = items.split(|item| TableWay::of(item).is_some()).map(turns);
            hand(block, None, &around.chain([word.clone()]).collect::<Vec<_>>());
        }
        // Without its mark a way would be the solver's typed word. On this list it is a word that nobody is said to have made:
        // each way, the phase that it stands in, and the whole draft.
        for (((_, items), whose), word) in held.iter().zip(whose).zip(words) {
            let ways: Vec<Vec<i64>> = items
                .iter()
                .filter(|item| TableWay::of(item).is_some())
                .map(|item| turns(std::slice::from_ref(item)))
                .collect();
            if !ways.is_empty() {
                let phase = made(whose).is_none().then(|| word.clone());
                hand(self.inline_macro_block(), None, &ways.into_iter().chain(phase).collect::<Vec<_>>());
            }
        }
        let all = held.map(|(_, items)| items).concat();
        let rest: Vec<Value> = all.iter().filter(|item| TableWay::of(item).is_none()).cloned().collect();
        let asked: Vec<Asked<'_>> =
            whose.concat().into_iter().filter(|(item, _)| TableWay::of(item).is_none()).collect();
        if let Some(maker) = self.entered_again(&asked) {
            hand(maker.block, maker.document, &[turns(&rest)]);
        }
        if !self.ways_in(&all).is_empty() {
            hand(self.inline_macro_block(), None, &[words.concat()]);
        }
        lines.into_bytes()
    }

    pub(super) fn resolve_solving_draft(&self, draft: &Value) -> Result<(Recipe, ResolvedDraft), Error> {
        let mut reads = Vec::new();
        let (words, recipe) = self.phases(Some(&mut reads), &[])?;
        let recipe = recipe.ok_or_else(|| invalid("the operation draft is empty"))?;
        reads.extend(PHASES.map(|(_, name)| RecordRead::of(name, self.records.get(name))));
        let resolved = ResolvedDraft { source: draft.clone(), letters: words.concat(), reads };
        Ok((recipe, resolved))
    }

    /// Whether a stored completion under a row of this file is one that the live path makes ([`Self::solving_writes`]): phases
    /// in their order, by the solver, and Cleanup what undoes Prepare. Under a row that wrote Prepare, Cleanup followed
    /// it before; a whole draft has only parts that stood there, letters that the solver entered and macros.
    pub(super) fn replay_solving_writes(&self, tx: &Transaction) -> Result<(), String> {
        let bad = || format!("a draft that `{}` does not write", tx.row);
        let shell = matches!(tx.caller, Caller::Shell) && !tx.confirm && tx.budget.is_none() && self.jumbled.is_none();
        let rising = tx.records.windows(2).all(|pair| pair[0].name < pair[1].name);
        let result = tx.result.as_deref() == Some(&*result_of(&tx.records));
        if !shell || !rising || !result || tx.records.is_empty() {
            return Err(bad());
        }
        let mut next = [CLEANUP, CORE, PREPARE].map(|name| self.in_draft(name).to_vec());
        for write in &tx.records {
            let at = [CLEANUP, CORE, PREPARE].iter().position(|name| *name == write.name).ok_or_else(bad)?;
            let value = write.value.as_ref().ok_or_else(bad)?;
            let items = parts(value).ok_or_else(bad)?.to_vec();
            if phase_value(&tx.row, &write.name, items.clone()) != *value || items == next[at] {
                return Err(bad());
            }
            next[at] = items;
        }
        let [back, act, there] = &next;
        if following(there).as_ref() != Ok(back) {
            return Err(bad());
        }
        let standing = PHASES.map(|(_, name)| self.in_draft(name)).concat();
        let scrambled = |items: &[Value]| items.iter().any(|item| item.get(SCRAMBLED).is_some());
        if scrambled(&standing) && !(act.is_empty() && there.is_empty()) {
            return Err(bad());
        }
        let own = |item: &Value| {
            let named = names_macro(item) && item.get(INVERSE).is_none();
            standing.contains(item) || named || entered(item).is_some_and(|letters| !letters.is_empty())
        };
        let whole = tx.row == EDIT_ROW && act.iter().chain(there).all(own);
        let wrote = matches!(&tx.records[..], [first, last] if first.name == CLEANUP && last.name == PREPARE);
        let followed = || wrote && self.cleanup_follows() && self.replay_phase(tx, PREPARE, there).is_ok();
        if !whole && !followed() {
            return Err(bad());
        }
        self.fits(false, &next).map_err(|_| bad())
    }

    pub(super) fn replay_solving(&self, tx: &Transaction, name: &str, value: &RecordValue) -> Result<(), String> {
        let bad = || format!("invalid write of `{name}` by `{}`", tx.row);
        if !matches!(tx.caller, Caller::Shell) || tx.confirm || self.jumbled.is_some() {
            return Err(bad());
        }
        if tx.row == TARGET_ROW && name == TARGET {
            return (self.target_value(&value.payload).as_ref() == Ok(value)).then_some(()).ok_or_else(bad);
        }
        if name == MAKING {
            let take = value.payload.get("take").and_then(Value::as_i64).and_then(|take| usize::try_from(take).ok());
            let take = take.filter(|&take| self.beginning(take).is_some()).ok_or_else(bad)?;
            let made = tx.row == EDIT_ROW && tx.history == Some(Stands::Nowhere);
            return (made && mark(take, self.revision.state) == *value).then_some(()).ok_or_else(bad);
        }
        let &(_, name) = PHASES.iter().find(|(_, phase)| *phase == name).ok_or_else(bad)?;
        let items = parts(value).ok_or_else(bad)?;
        let held = self.record(name).and_then(parts).unwrap_or_default();
        if tx.row == EDIT_ROW && taken_back(value) {
            // An older build wrote the record as it is after a beginning, too, and the solver went on from what it showed.
            let wrote = [self.made_last(name), (name, held)].contains(&(name, items));
            let fresh = self.drafted.left.emptied == [true; 3] && wrote;
            return (fresh && phase_value(EDIT_ROW, DRAFT, items.to_vec()) == *value).then_some(()).ok_or_else(bad);
        }
        self.replay_phase(tx, name, items)?;
        if phase_value(&tx.row, name, items.to_vec()) != *value {
            return Err(bad());
        }
        self.phases(None, &[(name, items)]).map(|_| ()).map_err(|_| bad())
    }

    /// Whether the row of `tx` writes `items` as the phase of the record `name` on the draft as it stands.
    fn replay_phase(&self, tx: &Transaction, name: &str, items: &[Value]) -> Result<(), String> {
        let bad = || format!("invalid write of `{name}` by `{}`", tx.row);
        let held = self.record(name).and_then(parts).unwrap_or_default();
        self.keeps_apart(&tx.row, items).map_err(|_| bad())?;
        if items.iter().any(|item| item.get(SCRAMBLED).is_some()) != (tx.row == SCRAMBLE_ROW) {
            return Err(bad());
        }
        // Only the row that undoes Prepare makes a last part that is played backwards here, and a later row keeps it. A
        // composition has three records and is no write of one ([`super::compose`]).
        if tx.row != FROM_PREPARE_ROW && items.last().is_some_and(|item| item.get(INVERSE).is_some()) {
            return Err(bad());
        }
        // An older build went on from the steps that the draft had committed.
        let before = [self.in_draft(name), held];
        let undoes = |items: &[Value], prepare: &[Value]| cleanup_of(prepare).as_deref() == Ok(items);
        match tx.row.as_str() {
            SCRAMBLE_ROW if items.len() == 1 => {}
            FROM_PREPARE_ROW
                if name == CLEANUP
                    && (undoes(items, self.in_draft(PREPARE))
                        || undoes(items, self.record(PREPARE).and_then(parts).unwrap_or_default())) => {}
            EDIT_ROW => {
                let word = |item: &Value| item.get("record")?.as_str().map(|name| !name.starts_with(MACRO_PREFIX));
                let kept = matches!(items, [item] if word(item) == Some(true));
                let letters = items.iter().map(spelled).collect::<Option<Vec<_>>>().map(|words| words.concat());
                let keeps = |letters: &Vec<i64>| before.iter().any(|before| keeping_ways(letters, before) == items);
                if !kept && !letters.is_some_and(|letters| keeps(&letters)) {
                    return Err(bad());
                }
            }
            MACRO_REPLACE_ROW if matches!(items, [item] if names_macro(item)) => {}
            APPEND_ROW | MACRO_ADD_ROW => {
                let (last, earlier) = items.split_last().ok_or_else(bad)?;
                let typed = last.get("letters").is_some();
                if !before.contains(&earlier) || (tx.row == APPEND_ROW && !typed) || last.get("way").is_some() {
                    return Err(bad());
                }
            }
            _ => return Err(bad()),
        }
        Ok(())
    }
}
