//! The pending preview (K2 P4; draft): the one slot that holds a retained word's preview or, with Jumble on, a menu
//! word's; the origin of its word; the cut at a letter; and what the window reads of it.
//!
//! - Every preview takes its number from the layer's job counter, a repair's included, so no two are equal.
//! - With Jumble on `operation.preview` takes `{"letters": [...]}`, a non-empty list of `jumble.word.commit`'s letters,
//!   or `{"repair": [...]}` for the two or three letters of a repair the solver picked. The word is judged as the
//!   commit judges it: Strict at every letter, Net at its end. A letter whose cap is blocked gives no preview, only the
//!   typed reason with the pieces that cross the cut ([`CommandLayer::refused_preview`]).
//! - `{"part": {"preview": 7, "first": 3}}` cuts the first letters of the pending preview, which the layer holds, into a
//!   new one. It reads the records the whole read, so it goes stale with it and keeps its assistance label.
//! - `jumble.word.commit` names the preview it commits in `preview`, beside the row's own arguments, and passes the
//!   checks of `operation.execute`: pending, not replaced, shown by the newest frame, past the settle interval.
//! - A preview ends as dropped, stale or committed, which [`CommandLayer::preview_status`] says until the next one.
//! - A worker may compute the preview of a long word ([`computing`]); until it is there, nothing commits.
//!
//! The solver names every word here. A run prepares no menu word and cuts nothing.

use std::ops::{Deref, DerefMut};

use c600_jumble::codes::WORD_BLOCKED_PREFIX;
use c600_jumble::state::{State, Status as TurnStatus};
use c600_kernel::request::Binding as Request;

use super::notes::{Entered, Origin};
use super::scramble::{jumble_scramble_draft, jumble_scramble_letters, JumbleRecord, StagedJumble};
use super::*;
use crate::token::PreviewBinding;

/// The argument in which `jumble.word.commit` names the preview it commits.
pub const PREVIEW: &str = "preview";

/// How many states a menu word's preview keeps on its way at most, so that a step inside a long word starts near it.
pub(super) const MARKS: usize = 32;

/// The most letters that a repair has.
const REPAIR: usize = 3;

/// What every pending preview has, whatever its puzzle.
#[derive(Clone, Debug)]
pub struct PreviewHead {
    pub id: u64,
    /// The command that built it.
    pub command: String,
    pub caller: Caller,
    /// Whether a run prepared it, or the whole that this part was cut from (ADR-D01.9).
    pub prepared: bool,
    pub deps: PreviewDeps,
    /// `Digest<literal word>`.
    pub literal: String,
    pub state: PreviewState,
    /// The preview the solver was shown that this one replaced (ADR-D01.9; draft): the preview view marks the change,
    /// and the commit waits out the settle interval once a frame shows this one. A preview that replaces an unseen
    /// replacement keeps its mark, since the solver has seen neither. `None` when it replaced nothing the solver saw.
    pub replaced: Option<u64>,
    /// OV-5's label of a shown preview (ADR-D01.8; LP6-11): for a word a program produced, the program (its module's
    /// source digest and entry), its author class and the classes of its parts, as [`crate::assistance::label`]
    /// gives them from the word's provenance block at admission; for a picked word, the label of the list's producer
    /// (BND.85), whose `classes` are those of the picked word and its parts too. A word that took in other programs'
    /// words, a typed one too, also lists in `tools` every program that had a part in it, each `{author, program}`
    /// (K2 P3). A draft of several records with different labels has the first program's, `sources` lists every label in
    /// the draft's order, and `classes` and `tools` are those of all of them (K2 P4). `None` for a word that no program
    /// had a part in: a typed word, an imported 0.4 macro, an inline recipe, and a pick from a fixed object set or one the
    /// host does not resolve. The solve record's `AssistanceSummary` is apart from it. A part has its whole's.
    pub source: Option<Value>,
    /// Where its word came from, as the action's note will say it; `None` when the layer does not know.
    pub origin: Option<Origin>,
    pub import: Option<Import>,
}

impl Deref for Preview {
    type Target = PreviewHead;

    fn deref(&self) -> &PreviewHead {
        &self.head
    }
}

impl DerefMut for Preview {
    fn deref_mut(&mut self) -> &mut PreviewHead {
        &mut self.head
    }
}

/// How many stickers and pieces of an orbit an effect moves.
type Row = (usize, u64, u64);

/// The preview of a menu word with Jumble on: the word as the solver named it, judged from the head's poses.
#[derive(Clone)]
pub struct WordPreview {
    pub(super) head: PreviewHead,
    /// The letters as `jumble.word.commit` takes them, and their twists.
    pub letters: Vec<Value>,
    pub word: Vec<Twist>,
    pub(super) rotations: Vec<Value>,
    /// Whether it commits only as a whole, as a repair or a scramble does.
    pub(super) whole: bool,
    /// Whether its letters stay hidden (a jumbled scramble).
    pub hidden: bool,
    /// The pose digests before and after the word.
    pub base: String,
    pub post: String,
    pub(super) revision: Value,
    pub(super) protected: Vec<usize>,
    pub(super) policy: ProtectionMode,
    /// What the closed locks say of it.
    pub(super) judged: Judged,
    /// The pieces whose pose the word changes, by orbit, and those of protected orbits that the policy refuses.
    pub(super) support: Vec<Row>,
    pub(super) conflicts: Vec<Row>,
    pub(super) first_refused_prefix: Option<u64>,
    pub(super) start: State,
    pub(super) end: State,
    /// The states after every `every`-th letter before the last.
    pub(super) marks: Vec<State>,
    pub(super) every: usize,
    /// The engine's value after a hidden word, derived where the preview was computed, so that the commit of a long
    /// scramble does not derive it again ([`CommandLayer::derived_word`]).
    pub(super) derived: Option<Box<super::Jumbled>>,
}

impl Deref for WordPreview {
    type Target = PreviewHead;

    fn deref(&self) -> &PreviewHead {
        &self.head
    }
}

impl WordPreview {
    /// Whether the preview holds the engine's value that its commit adopts.
    #[doc(hidden)]
    pub fn derived(&self) -> bool {
        self.derived.is_some()
    }

    /// The poses before the word.
    pub fn start(&self) -> &State {
        &self.start
    }

    /// The poses after the word.
    pub fn end(&self) -> &State {
        &self.end
    }

    /// The poses after the word's first `first` letters, replayed from the nearest state kept.
    pub fn prefix(&self, ctx: &Context, first: usize) -> Result<State, Error> {
        if self.hidden {
            return Err(Error::new(code::ARGUMENT_FORM, "a hidden scramble has no prefix to inspect"));
        }
        if first >= self.word.len() {
            return Ok(self.end.clone());
        }
        let mark = first / self.every;
        let mut state = if mark == 0 { self.start.clone() } else { self.marks[mark - 1].clone() };
        for twist in &self.word[mark * self.every..first] {
            let outcome = state.apply(ctx, twist, None, &[]).map_err(engine)?;
            if outcome.status != TurnStatus::Admissible {
                return Err(engine("a letter of the preview does not repeat"));
            }
        }
        Ok(state)
    }

    /// The arguments of the `jumble.word.commit` that commits exactly this preview.
    pub fn commit_args(&self) -> Value {
        let letters = if self.hidden { jumble_scramble_letters() } else { Value::Array(self.letters.clone()) };
        json::object([
            ("letters", letters),
            ("revision", self.revision.clone()),
            ("post", text(&self.post)),
            ("orbits", orbits(&self.protected)),
            ("preview", count(self.id)),
        ])
    }

    /// The preview's typed result, which its result digest covers. `commit_args` is null when the protection in force
    /// refuses the word.
    pub fn summary(&self) -> Value {
        let clear = self.judged.is_free();
        let letters = if self.hidden { Value::Null } else { Value::Array(self.letters.clone()) };
        let steps = if self.hidden { self.word.len() as u64 } else { self.letters.len() as u64 };
        let mut summary = json::object([
            ("id", count(self.id)),
            ("literal", text(&self.literal)),
            ("deps", self.deps.to_json()),
            ("letters", letters),
            ("steps", count(steps)),
            ("revision", self.revision.clone()),
            ("base", text(&self.base)),
            ("post", text(&self.post)),
            ("orbits", orbits(&self.protected)),
            ("policy", text(policy_name(self.policy))),
            ("support", rows(&self.support)),
            ("conflicts", rows(&self.conflicts)),
            ("verdict", text(if clear { "clear" } else { "moves" })),
            ("first_refused_prefix", optional(self.first_refused_prefix)),
            ("blocked_by", Value::Array(Vec::new())),
            ("origin", origin_json(&self.origin)),
            ("commit_args", if clear { self.commit_args() } else { Value::Null }),
        ]);
        if let (Value::Object(fields), Some(replaced)) = (&mut summary, self.replaced) {
            fields.insert("replaced".to_owned(), count(replaced));
        }
        Import::mark(summary, self.import)
    }

    /// [`Preview::effect_json`] for a menu word. A moved piece counts with every sticker it carries.
    pub fn effect_json(&self) -> Value {
        effect_json(&self.head, self.policy, &self.protected, &self.support, &self.conflicts, &self.judged)
    }
}

impl Preview {
    /// The effect as the host's typed answer gives it (P4's contract): the whole collateral by orbit, `protected`, the
    /// set in force when it was built, the protected orbits it would move, the policy that says so, and every closed lock
    /// that it touches.
    pub fn effect_json(&self) -> Value {
        let rows = |rows: &[SupportRow]| -> Vec<Row> {
            rows.iter().map(|row| (row.orbit as usize, row.stickers as u64, row.pieces as u64)).collect()
        };
        effect_json(
            &self.head,
            self.protection.mode,
            &self.protected,
            &rows(&self.effect.support),
            &rows(&self.protection.conflicts),
            &self.judged,
        )
    }
}

fn effect_json(
    head: &PreviewHead,
    policy: ProtectionMode,
    protected: &[usize],
    support: &[Row],
    conflicts: &[Row],
    judged: &Judged,
) -> Value {
    let sum = |of: fn(&Row) -> u64| count(support.iter().map(of).sum());
    let conflicts: Vec<usize> = conflicts.iter().map(|row| row.0).collect();
    let effect = json::object([
        ("preview", count(head.id)),
        ("base", count(head.deps.state)),
        ("literal", text(&head.literal)),
        ("policy", text(policy_name(policy))),
        (
            "moved",
            json::object([("stickers", sum(|row| row.1)), ("pieces", sum(|row| row.2)), ("orbits", rows(support))]),
        ),
        ("protected", orbits(protected)),
        ("conflicts", orbits(&conflicts)),
        ("first_refused_prefix", optional(judged.first_step())),
        ("touched", judged.touched()),
        ("source", head.source.clone().unwrap_or(Value::Null)),
        ("origin", origin_json(&head.origin)),
    ]);
    Import::mark(effect, head.import)
}

/// The one slot of the pending preview.
pub(super) enum Slot {
    Retained(Box<Preview>),
    Word(Box<WordPreview>),
}

impl Deref for Slot {
    type Target = PreviewHead;

    fn deref(&self) -> &PreviewHead {
        match self {
            Slot::Retained(preview) => &preview.head,
            Slot::Word(preview) => &preview.head,
        }
    }
}

impl DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut PreviewHead {
        match self {
            Slot::Retained(preview) => &mut preview.head,
            Slot::Word(preview) => &mut preview.head,
        }
    }
}

/// How the last preview ended, until the next one, and the newest preview job that gave only a reason.
#[derive(Default)]
pub(super) struct Ends {
    pub(super) last: Option<Value>,
    pub(super) refused: Option<(u64, Value)>,
}

/// A retained draft as admission resolved it: its digest, the records it read, its origin, the label of the whole that a
/// part comes from, and whether a run prepared it or that whole.
pub(super) struct Drafted {
    pub(super) digest: String,
    pub(super) resolved: Option<ResolvedDraft>,
    pub(super) origin: Entered,
    pub(super) import: Option<Import>,
    pub(super) whole: Option<Value>,
    pub(super) prepared: bool,
    /// The block of a run's word, and of a word that the layer handed out again ([`Preview::block`]).
    pub(super) block: Option<String>,
}

/// The exact twists and the rotation records of a menu word's letters, in order.
pub(super) type Named = (Vec<Twist>, Vec<Value>);

/// A menu word as admission checked it.
pub(super) struct WordDraft {
    pub(super) digest: String,
    pub(super) letters: Vec<Value>,
    /// `None` for a word that is too long to be a repair, whose computation resolves its letters: a new cap costs far
    /// more than the check that admission makes ([`CommandLayer::names_items`]).
    pub(super) named: Option<Named>,
    pub(super) origin: Entered,
    pub(super) source: Option<Value>,
    pub(super) prepared: bool,
    pub(super) whole: bool,
    pub(super) hidden: bool,
    /// Engine-owned witness for a hidden jumbled scramble (or its record if recomputed after a restart).
    pub(super) scramble: Option<(JumbleRecord, Option<Arc<StagedJumble>>)>,
}

/// The kind of a draft that is neither a recipe nor a record, with what it gives.
fn menu_form(draft: &Value) -> Option<(&str, &Value)> {
    let only = draft.as_object().filter(|fields| fields.len() == 1)?.iter().next()?;
    Some((only.0.as_str(), only.1)).filter(|(kind, _)| matches!(*kind, "letters" | "repair" | "part"))
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn count(value: u64) -> Value {
    Value::Int(value as i64)
}

fn optional(value: Option<u64>) -> Value {
    value.map_or(Value::Null, count)
}

fn origin_json(origin: &Option<Origin>) -> Value {
    origin.as_ref().map_or(Value::Null, Origin::to_json)
}

fn orbits(list: &[usize]) -> Value {
    Value::Array(list.iter().map(|&orbit| Value::Int(orbit as i64)).collect())
}

fn rows(list: &[Row]) -> Value {
    let row = |&(orbit, stickers, pieces): &Row| {
        json::object([("orbit", count(orbit as u64)), ("stickers", count(stickers)), ("pieces", count(pieces))])
    };
    Value::Array(list.iter().map(row).collect())
}

pub(super) fn engine(error: impl std::fmt::Display) -> Error {
    Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {error}"))
}

/// How many `pieces` there are of each orbit, with the stickers they carry. A cap's centre is in no orbit: a turn
/// only spins it in its place, as a retained effect leaves its sticker where it was.
pub(super) fn by_orbit(ctx: &Context, pieces: impl Iterator<Item = u32>) -> Result<Vec<Row>, Error> {
    let tables = levels::tables(ctx).map_err(engine)?;
    let mut found = BTreeMap::<usize, (u64, u64)>::new();
    for piece in pieces {
        let Ok(orbit) = usize::try_from(ctx.model.orbit_id[piece as usize]) else { continue };
        let (stickers, pieces) = found.entry(orbit).or_default();
        *stickers += tables.slots(piece as usize).len() as u64;
        *pieces += 1;
    }
    Ok(found.into_iter().map(|(orbit, (stickers, pieces))| (orbit, stickers, pieces)).collect())
}

/// The binding of a menu word's letter, `{"cap", "letter"}`.
fn letter_binding(letter: &Value) -> Result<Request, Error> {
    let fits = letter
        .as_object()
        .is_some_and(|fields| fields.len() == 2 && fields.contains_key("cap") && fields.contains_key("letter"));
    if !fits {
        let detail = "a letter is exactly `jumble.twist.menu`'s `cap` and `letter`";
        return Err(Error::new(code::ARGUMENT_FORM, detail));
    }
    twist::binding_at(letter, "letter")
}

fn moves_nothing() -> Error {
    Error::new(c600_kernel::codes::RECIPE_SHAPE, "the menu's identity item moves no piece")
}

/// Validates a menu macro's `60*grip + item` codes using the same rotation resolver and identity check as [`resolved`].
pub(crate) fn check_menu_word(ctx: &Context, menu: &c600_jumble::twist::Menu, codes: &[i64]) -> Result<(), Error> {
    use c600_kernel::request::{menu_request, MenuPin, Operation};
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let mut seen = BTreeSet::new();
    for &c in codes.iter().filter(|&&c| seen.insert(c)) {
        let (cap, item) =
            ((c as usize / crate::macros::MENU_ITEMS) as u32, (c as usize % crate::macros::MENU_ITEMS) as u64);
        let b = Request {
            request: menu_request(&pin.set, &pin.order, item),
            cap,
            operation: Operation::MenuDirect,
            menu: Some(pin.clone()),
        };
        if *rotation::resolve(ctx, Some(menu), &b)?.twist.matrix == identity4() {
            return Err(moves_nothing());
        }
    }
    Ok(())
}

/// The letters of a menu word, bound and resolved against the pinned menu at their caps as `jumble.twist.menu` resolves
/// its own. `go_on` is asked before every letter; `None` once it says no.
pub(super) fn resolved(
    twists: &Twists,
    letters: &[Value],
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Option<Named>, Error> {
    let (mut word, mut rotations) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
    for letter in letters {
        if !go_on() {
            return Ok(None);
        }
        let resolution = rotation::resolve(&twists.context, Some(&*twists.menu), &letter_binding(letter)?)?;
        if *resolution.twist.matrix == identity4() {
            return Err(moves_nothing());
        }
        rotations.push(resolution.to_json());
        word.push(resolution.twist);
    }
    Ok(Some((word, rotations)))
}

impl<S: Store> CommandLayer<S> {
    /// The pending preview of a menu word, with Jumble on.
    pub fn word_preview(&self) -> Option<&WordPreview> {
        match self.slot.as_ref()? {
            Slot::Word(preview) => Some(preview),
            Slot::Retained(_) => None,
        }
    }

    /// What the pending preview of either kind has in common.
    pub fn pending_preview(&self) -> Option<&PreviewHead> {
        self.slot.as_deref()
    }

    /// Whether the pending preview still speaks of the state, the protection and the draft it was built for (KN0.8).
    pub fn preview_fresh(&self) -> bool {
        self.slot.as_ref().is_some_and(|slot| self.slot_fresh(slot))
    }

    /// Whether every record that `resolved` read still holds what it read (KN0.8).
    pub fn reads_current(&self, resolved: &ResolvedDraft) -> bool {
        self.unwritten(&resolved.reads)
    }

    pub(super) fn unwritten(&self, reads: &[RecordRead]) -> bool {
        reads.iter().all(|read| RecordRead::of(&read.record, self.records.get(&read.record)) == *read)
    }

    /// The typed reason why preview job `job` gave no preview, while no newer job did: the engine's code and message,
    /// the letters, the first refused prefix and `blocked_by`, every piece that crosses the cut of its last letter.
    pub fn refused_preview(&self, job: u64) -> Option<&Value> {
        self.ends.refused.as_ref().filter(|(id, _)| *id == job).map(|(_, value)| value)
    }

    /// What the window reads of the pending preview: its number, whether the newest frame shows it, the first frame of
    /// that run, the settle interval and what is left of it, its origin; and in `end` how the last preview ended,
    /// `dropped`, `stale` with its code or `committed` with its event, until the next one. A pending preview whose
    /// protection or draft changed is stale while it still stands there. `computing` is the preview that a worker computes
    /// now, `{"preview", "letters", "done"}` with the letters that it has turned, or null: until it is there, the pending
    /// one stays, and neither commits.
    pub fn preview_status(&self) -> Value {
        let slot = self.slot.as_ref();
        let first = match (&self.run, slot) {
            (Some((id, first, _)), Some(slot)) if *id == slot.id => Some(first.sequence),
            _ => None,
        };
        let end = match slot {
            Some(slot) if !self.slot_fresh(slot) => ended(slot.id, "stale", Some(code::REVISION_CHANGED), None),
            Some(_) => Value::Null,
            None => self.ends.last.clone().unwrap_or(Value::Null),
        };
        let computing = self.computing().map_or(Value::Null, |(id, letters)| {
            json::object([("preview", count(id)), ("letters", count(letters as u64)), ("done", count(self.computed()))])
        });
        let millis = |time: Duration| count(time.as_nanos().div_ceil(1_000_000) as u64);
        let status = json::object([
            ("preview", optional(slot.map(|slot| slot.id))),
            ("presented", Value::Bool(slot.is_some_and(|slot| slot.state == PreviewState::Presented))),
            ("sequence", optional(first)),
            ("interval_ms", millis(self.settle_interval)),
            ("remaining_ms", millis(self.settle_remaining().unwrap_or_default())),
            ("origin", slot.map_or(Value::Null, |slot| origin_json(&slot.origin))),
            ("end", end),
            ("computing", computing),
        ]);
        Import::mark(status, slot.and_then(|p| p.import))
    }

    /// The recipe of `letters`, in word steps of at most [`WORD_CHUNK`].
    pub fn recipe_of(&self, letters: &[i32]) -> Result<Recipe, Error> {
        let word = |part: &[i32]| {
            let moves = part.iter().map(|&letter| Value::Int(i64::from(letter))).collect();
            json::object([("kind", text("word")), ("moves", Value::Array(moves))])
        };
        Ok(self.kernel.recipe(&Value::Array(letters.chunks(WORD_CHUNK).map(word).collect()))?)
    }

    pub(super) fn slot_fresh(&self, slot: &Slot) -> bool {
        slot.deps
            == match slot {
                Slot::Retained(preview) => self.deps(&self.draft_now(preview)),
                Slot::Word(preview) => self.deps(&preview.deps.draft),
            }
    }

    /// Puts a built preview into the slot. The one it replaces ends there.
    pub(super) fn hold(&mut self, slot: Slot) {
        self.ends = Ends::default();
        if let Some(old) = self.slot.replace(slot) {
            self.history.insert(old.id, PreviewState::Replaced);
        }
    }

    /// Ends the pending preview, if there is one, as `state`: committed by the head's action, cancelled, or discarded
    /// because the state moved.
    pub(super) fn end_slot(&mut self, state: PreviewState) {
        let Some(slot) = self.slot.take() else { return };
        self.history.insert(slot.id, state);
        self.ends.last = Some(match state {
            PreviewState::Committed => ended(slot.id, "committed", None, Some(&self.revision.head)),
            state => ended_as(slot.id, state),
        });
    }

    /// The checks that `operation.execute` and `jumble.word.commit` make of the preview a press names, `id`, once the
    /// press's token is spent. `bound` is what the token binds: an empty slot is `no_fresh_preview`, a slot holding
    /// another preview is `preview_replaced` (ruling 1), and the token's frame must be one that shows the preview now
    /// (ONE.41, RM.26): not one before its current presentation, on another device or surface, or never reported.
    pub(super) fn shown_slot(&self, id: u64, bound: &PreviewBinding) -> Result<&Slot, Error> {
        let none = |detail: String| Err(Error::new(code::NO_FRESH_PREVIEW, detail));
        let slot = match &self.slot {
            None => return none(format!("preview {} is not pending", bound.id)),
            Some(slot) if slot.id != bound.id => {
                let detail = format!("preview {} was replaced by {}", bound.id, slot.id);
                return Err(Error::new(code::PREVIEW_REPLACED, detail));
            }
            Some(slot) => slot,
        };
        if id != bound.id {
            return Err(Error::new(code::TOKEN_MISMATCH, "the token binds another preview"));
        }
        if slot.state != PreviewState::Presented {
            return none(format!("preview {id} is not presented"));
        }
        if !self.in_run(id, &bound.frame) {
            return none(format!("the token's frame does not present preview {id} now"));
        }
        if slot.literal != bound.literal {
            return Err(Error::new(code::TOKEN_MISMATCH, "the token's literal digest differs from the preview's"));
        }
        Ok(slot)
    }

    /// Rule 2 of P4's rulings: `word`, which `jumble.word.commit` names as preview `id`, is the word that the newest
    /// frame shows, built at the head under the protection in force.
    pub(super) fn shown_word(&self, id: u64, bound: Option<&PreviewBinding>, word: &[Twist]) -> Result<(), Error> {
        let Some(bound) = bound else {
            return Err(Error::new(code::NO_FRESH_PREVIEW, format!("no frame shows preview {id}")));
        };
        let slot = self.shown_slot(id, bound)?;
        if !matches!(slot, Slot::Word(_)) || slot.literal != levels::word_digest(word) {
            return Err(Error::new(code::TOKEN_MISMATCH, format!("preview {id} shows another word")));
        }
        if !self.slot_fresh(slot) || slot.deps != bound.deps {
            return Err(Error::new(code::REVISION_CHANGED, "the preview's dependencies changed"));
        }
        Ok(())
    }

    /// The engine's value after the word of the pending preview `id`, when the preview holds it and still speaks of the
    /// head, the locks and the policy: the value that [`CommandLayer::pose_word`] would derive again.
    pub(super) fn derived_word(&self, id: u64) -> Option<super::Jumbled> {
        let slot = self.slot.as_ref().filter(|slot| slot.id == id && self.slot_fresh(slot))?;
        let Slot::Word(preview) = slot else { return None };
        let same = preview.base == self.state_digest()
            && preview.policy == self.policy
            && preview.protected == self.protected.orbits();
        preview.derived.as_deref().filter(|_| same).cloned()
    }

    /// `jumble.word.commit`'s availability once Jumble is on: that of `operation.execute`, for a menu word.
    pub(super) fn word_gate(&self) -> Result<(), Error> {
        self.none_computing()?;
        let Some(slot) = self.slot.as_ref().filter(|slot| slot.state == PreviewState::Presented) else {
            return Err(Error::new(code::NO_FRESH_PREVIEW, "no presented preview"));
        };
        if !self.slot_fresh(slot) {
            return Err(Error::new(code::REVISION_CHANGED, "the preview is stale"));
        }
        match self.word_preview() {
            Some(word) => word.judged.unless_free(locks::pieces_held),
            None => Err(locks::pieces_held()),
        }
    }

    /// The letters of a menu word, `{"cap", "letter"}` each, bound and resolved against the pinned menu at their caps as
    /// `jumble.twist.menu` resolves its own: their exact twists and rotation records, in order.
    pub(super) fn menu_word(&self, letters: &[Value]) -> Result<Named, Error> {
        Ok(resolved(self.pinned_menu()?, letters, &mut || true)?.expect("nothing stops it"))
    }

    fn pinned_menu(&self) -> Result<&Twists, Error> {
        let missing = || Error::new(code::ROW_NOT_BUILT, "a menu word needs the host's pinned twist menu");
        self.twists.as_ref().ok_or_else(missing)
    }

    /// Whether every letter names an item of the pinned menu, with the refusals that [`resolved`] has for such letters
    /// and without the menu's twists at their caps. Only [`resolved`] judges a word with a letter of another form.
    fn names_items(&self, letters: &[Value]) -> Result<bool, Error> {
        let menu = &self.pinned_menu()?.menu;
        for letter in letters {
            match rotation::named_item(menu, &letter_binding(letter)?)? {
                Some(item) if menu.items[item].1 == identity4() => return Err(moves_nothing()),
                Some(_) => {}
                None => return Ok(false),
            }
        }
        Ok(true)
    }

    /// Whether the mode in force is the one `draft` needs: Jumble on for a menu word, a repair, or a staged jumbled
    /// scramble ([`CommandLayer::jumble_mode`]), either mode for a part of the pending preview, and Jumble off for any
    /// other draft (LG2.8).
    pub(super) fn draft_mode(&self, draft: &Value) -> Result<(), Error> {
        if *draft == jumble_scramble_draft() {
            return self.jumble_mode("operation.preview");
        }
        match menu_form(draft) {
            Some(("part", _)) => Ok(()),
            Some(_) => self.jumble_mode("operation.preview"),
            None => self.retained_mode(),
        }
    }

    /// The preview job of a draft that is neither a recipe nor a record: a menu word, a repair, a staged jumbled
    /// scramble, or a part of the pending preview. `None` for another draft.
    pub(super) fn menu_draft(&self, caller: &Caller, draft: &Value) -> Result<Option<JobKind>, Error> {
        if *draft == jumble_scramble_draft() {
            if matches!(caller, Caller::Runtime { .. }) {
                return Err(Error::new(code::NOT_GRANTED, "only the solver previews a scramble"));
            }
            self.draft_mode(draft)?;
            let unused = self.record(super::scramble::JUMBLE_SCRAMBLE_RECORD).filter(|_| !self.used_jumble_scramble());
            let Some(val) = unused else {
                return Err(Error::new(code::NAMED_OBJECT_INVALID, "no staged jumble scramble"));
            };
            let Some(rec) = JumbleRecord::from_record(val) else {
                return Err(Error::new(code::NAMED_OBJECT_INVALID, "the staged jumble scramble record is invalid"));
            };
            let twists = self.pinned_menu()?;
            if rec.base != self.state_digest() || rec.menu != super::computing::pin(twists) {
                return Err(Error::new(code::REVISION_CHANGED, "the staged jumble scramble belongs to another state"));
            }
            let cached = self.staged_jumble.as_ref().filter(|s| s.record == rec).cloned();
            let draft_digest = digest(&json::object([
                ("draft", draft.clone()),
                ("literal", text(&rec.literal)),
                (
                    "record",
                    super::RecordRead::of(
                        super::scramble::JUMBLE_SCRAMBLE_RECORD,
                        self.records.get(super::scramble::JUMBLE_SCRAMBLE_RECORD),
                    )
                    .to_json(),
                ),
            ]));
            let origin = Entered::Known(Some(Origin::Scramble(rec.meta.clone())));
            let word = WordDraft {
                digest: draft_digest,
                letters: Vec::new(),
                named: None,
                origin,
                source: None,
                prepared: false,
                whole: true,
                hidden: true,
                scramble: Some((rec, cached)),
            };
            return Ok(Some(JobKind::Word(Box::new(word))));
        }
        let form = |detail: &str| Err(Error::new(code::ARGUMENT_FORM, detail));
        let Some((kind, given)) = menu_form(draft) else { return Ok(None) };
        if matches!(caller, Caller::Runtime { .. }) {
            return Err(Error::new(code::NOT_GRANTED, "only the solver previews a menu word or a part of a word"));
        }
        if kind == "part" {
            return self.part_draft(draft, given).map(Some);
        }
        self.draft_mode(draft)?;
        let Some(letters) = given.as_array().filter(|letters| !letters.is_empty()) else {
            return form("a menu word is a non-empty list of menu letters with their caps");
        };
        if kind == "repair" && !(2..=REPAIR).contains(&letters.len()) {
            return form("a repair has two or three turns");
        }
        let named = match letters.len() > REPAIR && self.names_items(letters)? {
            true => None,
            false => Some(self.menu_word(letters)?),
        };
        // The list alone says what a repair is, whichever kind of draft names the letters; a word that the caller calls
        // one is not cut either.
        let listed = named.as_ref().is_some_and(|(word, _)| self.is_repair(word));
        let whole = kind == "repair" || listed;
        let origin = if listed { Entered::Known(Some(Origin::Repair)) } else { self.entered(caller) };
        let (digest, letters) = (digest(draft), letters.to_vec());
        let draft = WordDraft {
            digest,
            letters,
            named,
            origin,
            source: None,
            prepared: false,
            whole,
            hidden: false,
            scramble: None,
        };
        Ok(Some(JobKind::Word(Box::new(draft))))
    }

    /// Rule 4 of P4's rulings: the first `first` letters of the pending preview `preview`, as a draft of its own.
    fn part_draft(&self, draft: &Value, given: &Value) -> Result<JobKind, Error> {
        let form = |detail: String| Err(Error::new(code::ARGUMENT_FORM, detail));
        let named = given.as_object().is_some_and(|fields| fields.len() == 2);
        let (Some(id), Some(first), true) = (nat(given.get("preview")), nat(given.get("first")), named) else {
            return form("a part is `{\"preview\": number, \"first\": letters}`".to_owned());
        };
        let Some(slot) = self.slot.as_ref().filter(|slot| slot.id == id) else {
            return Err(self.missing_preview(id));
        };
        if !self.slot_fresh(slot) {
            return Err(Error::new(code::REVISION_CHANGED, format!("preview {id} is out of date")));
        }
        if matches!(slot, Slot::Word(preview) if preview.whole) {
            return form("a repair commits only as a whole: a part of it does not repair the pieces".to_owned());
        }
        if matches!(slot.origin, Some(Origin::Scramble(_))) {
            return form("a scramble commits only as a whole: a part of it is another scramble".to_owned());
        }
        let letters = match slot {
            Slot::Retained(preview) => self.kernel.letters(&preview.recipe)?,
            Slot::Word(_) => Vec::new(),
        };
        let of = match slot {
            Slot::Retained(_) => letters.len(),
            Slot::Word(preview) => preview.word.len(),
        };
        if first == 0 || first >= of as u64 {
            return form(format!("a part of these {of} turns is the first 1 to {}", of.saturating_sub(1)));
        }
        let cut = first as usize;
        let origin = Entered::Known(slot.origin.clone().map(|whole| whole.part(first, of as u64)));
        Ok(match slot {
            Slot::Word(preview) => JobKind::Word(Box::new(WordDraft {
                digest: digest(draft),
                letters: preview.letters[..cut].to_vec(),
                named: Some((preview.word[..cut].to_vec(), preview.rotations[..cut].to_vec())),
                origin,
                source: preview.source.clone(),
                prepared: preview.prepared,
                whole: false,
                hidden: false,
                scramble: None,
            })),
            Slot::Retained(preview) => {
                // The part reads what the whole read, so a record written since makes it stale too, and its label is
                // read again from the same blocks.
                let resolved = preview.resolved.as_ref().map(|whole| ResolvedDraft {
                    source: draft.clone(),
                    letters: letters[..cut].iter().map(|&letter| i64::from(letter)).collect(),
                    reads: whole.reads.clone(),
                });
                let digest = resolved.as_ref().map_or_else(|| digest(draft), ResolvedDraft::digest);
                let recipe = self.recipe_of(&letters[..cut])?;
                let (whole, prepared) = (preview.source.clone(), preview.prepared);
                let mut block = preview.block.clone();
                if let (Some(Import::Whole), Some(whole), Some(reader)) = (preview.import, &block, &self.provenance) {
                    block = Some(reader.assemble("draft", None, std::slice::from_ref(whole))?);
                }
                let import = match &resolved {
                    Some(word) => self.word_import(word, block.as_deref()),
                    None => preview.import.map(|_| Import::Parts),
                };
                let drafted = Drafted { digest, resolved, origin, import, whole, prepared, block };
                JobKind::Preview { recipe, drafted, caller: Caller::Shell }
            }
        })
    }
}

/// Why letter `at` of `preview`'s word cannot turn: the engine's code, and `crossing`, the pieces that cross the cut of
/// its cap in the state before it.
pub(super) fn blocked(preview: &WordPreview, at: usize, status: TurnStatus, crossing: &[u32]) -> (Error, Value) {
    let (prefix, cap) = (at as u64 + 1, preview.word[at].grip);
    let pieces = match crossing.len() {
        1 => "1 piece crosses".to_owned(),
        n => format!("{n} pieces cross"),
    };
    let detail = if preview.hidden {
        "The scramble cannot be applied at this state".to_owned()
    } else {
        format!(
            "The word is refused at prefix {prefix}: its last letter is {}, {pieces} cap {cap}'s cut",
            status.as_str()
        )
    };
    let letters = if preview.hidden { Value::Null } else { Value::Array(preview.letters.clone()) };
    let steps = if preview.hidden { preview.word.len() as u64 } else { preview.letters.len() as u64 };
    let cap_val = if preview.hidden { Value::Null } else { count(cap as u64) };
    let reason = json::object([
        ("code", text(WORD_BLOCKED_PREFIX)),
        ("message", text(&detail)),
        ("literal", text(&preview.literal)),
        ("letters", letters),
        ("steps", count(steps)),
        ("revision", preview.revision.clone()),
        ("base", text(&preview.base)),
        ("post", Value::Null),
        ("orbits", orbits(&preview.protected)),
        ("policy", text(policy_name(preview.policy))),
        ("conflicts", Value::Array(Vec::new())),
        ("first_refused_prefix", if preview.hidden { Value::Null } else { count(prefix) }),
        ("cap", cap_val),
        ("blocked_by", Value::Array(crossing.iter().map(|&piece| Value::Int(i64::from(piece))).collect())),
        ("origin", origin_json(&preview.origin)),
        ("commit_args", Value::Null),
    ]);
    (Error::new(WORD_BLOCKED_PREFIX, detail), reason)
}

/// How a preview ended that was not committed: cancelled, or discarded because what it was built on changed.
pub(super) fn ended_as(id: u64, state: PreviewState) -> Value {
    match state {
        PreviewState::Cancelled => ended(id, "dropped", None, None),
        _ => ended(id, "stale", Some(code::REVISION_CHANGED), None),
    }
}

/// How a preview ended.
fn ended(id: u64, state: &str, code: Option<&str>, event: Option<&str>) -> Value {
    json::object([
        ("preview", count(id)),
        ("state", text(state)),
        ("code", code.map_or(Value::Null, text)),
        ("event", event.map_or(Value::Null, text)),
    ])
}
