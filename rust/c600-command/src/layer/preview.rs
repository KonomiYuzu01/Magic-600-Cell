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
//!
//! The solver names every word here. A run prepares no menu word and cuts nothing.

use std::ops::{Deref, DerefMut};

use c600_jumble::codes::WORD_BLOCKED_PREFIX;
use c600_jumble::state::{State, Status as TurnStatus};

use super::*;
use crate::token::PreviewBinding;

/// The argument in which `jumble.word.commit` names the preview it commits.
pub const PREVIEW: &str = "preview";

/// How many states a menu word's preview keeps on its way at most, so that a step inside a long word starts near it.
const MARKS: usize = 32;

/// Where a word came from (rule 4 of P4's rulings; the notes of the history use the same kinds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// One turn of the solver's.
    Turn,
    /// A word the solver typed.
    Typed,
    /// The solver's own saved word, at the version the draft read.
    Macro { record: String, version: u64 },
    /// A program's word, from a record it wrote or straight from its run.
    Script { record: Option<(String, u64)>, run: Option<String> },
    /// A repair the solver picked from the list.
    Repair,
    /// An imported word.
    Import { record: String, version: u64 },
    /// The first letters of another word.
    Part { first: u64, of: u64, from: Box<Origin> },
    /// The three phases of the operation workspace.
    Workspace,
}

impl Origin {
    /// The origin of an inline word of `letters` turns: a run's, or the solver's one turn or typed word.
    pub(super) fn inline(caller: &Caller, letters: usize) -> Origin {
        match (caller, letters) {
            (Caller::Runtime { run }, _) => Origin::Script { record: None, run: Some(run.clone()) },
            (Caller::Shell, 1) => Origin::Turn,
            (Caller::Shell, _) => Origin::Typed,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Origin::Turn => "turn",
            Origin::Typed => "typed",
            Origin::Macro { .. } => "macro",
            Origin::Script { .. } => "script",
            Origin::Repair => "repair",
            Origin::Import { .. } => "import",
            Origin::Part { .. } => "part",
            Origin::Workspace => "workspace",
        }
    }

    pub fn to_json(&self) -> Value {
        let mut fields = vec![("kind", text(self.kind()))];
        match self {
            Origin::Turn | Origin::Typed | Origin::Repair | Origin::Workspace => {}
            Origin::Macro { record, version } | Origin::Import { record, version } => {
                fields.extend([("record", text(record)), ("version", count(*version))]);
            }
            Origin::Script { record, run } => {
                if let Some((record, version)) = record {
                    fields.extend([("record", text(record)), ("version", count(*version))]);
                }
                fields.extend(run.iter().map(|run| ("run", text(run))));
            }
            Origin::Part { first, of, from } => {
                fields.extend([("first", count(*first)), ("of", count(*of)), ("from", from.to_json())]);
            }
        }
        Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
    }
}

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
    /// (BND.85). `None` for a typed word, an imported 0.4 macro, an inline recipe, and a pick from a fixed object set
    /// or one the host does not resolve. With multiple producers, `sources` lists the distinct labels in draft
    /// order, the first program is named and `classes` covers them all. The solve record's `AssistanceSummary`
    /// is apart from it. A part has its whole's.
    pub source: Option<Value>,
    pub origin: Origin,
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
    head: PreviewHead,
    /// The letters as `jumble.word.commit` takes them, and their twists.
    pub letters: Vec<Value>,
    pub word: Vec<Twist>,
    rotations: Vec<Value>,
    /// The pose digests before and after the word.
    pub base: String,
    pub post: String,
    revision: Value,
    protected: Vec<usize>,
    policy: ProtectionMode,
    /// The pieces whose pose the word changes, by orbit, and those of protected orbits that the policy refuses.
    support: Vec<Row>,
    conflicts: Vec<Row>,
    first_refused_prefix: Option<u64>,
    start: State,
    end: State,
    /// The states after every `every`-th letter before the last.
    marks: Vec<State>,
    every: usize,
}

impl Deref for WordPreview {
    type Target = PreviewHead;

    fn deref(&self) -> &PreviewHead {
        &self.head
    }
}

impl WordPreview {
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
        json::object([
            ("letters", Value::Array(self.letters.clone())),
            ("revision", self.revision.clone()),
            ("post", text(&self.post)),
            ("orbits", orbits(&self.protected)),
            ("preview", count(self.id)),
        ])
    }

    /// The preview's typed result, which its result digest covers. `commit_args` is null when the protection in force
    /// refuses the word.
    pub fn summary(&self) -> Value {
        let clear = self.conflicts.is_empty();
        let mut summary = json::object([
            ("id", count(self.id)),
            ("literal", text(&self.literal)),
            ("deps", self.deps.to_json()),
            ("letters", Value::Array(self.letters.clone())),
            ("steps", count(self.letters.len() as u64)),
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
            ("origin", self.origin.to_json()),
            ("commit_args", if clear { self.commit_args() } else { Value::Null }),
        ]);
        if let (Value::Object(fields), Some(replaced)) = (&mut summary, self.replaced) {
            fields.insert("replaced".to_owned(), count(replaced));
        }
        summary
    }

    /// [`Preview::effect_json`] for a menu word. A moved piece counts with every sticker it carries.
    pub fn effect_json(&self) -> Value {
        effect_json(&self.head, self.policy, &self.protected, &self.support, &self.conflicts, self.first_refused_prefix)
    }
}

impl Preview {
    /// The effect as the host's typed answer gives it (P4's contract): the whole collateral by orbit, `protected`, the
    /// set in force when it was built, the protected orbits it would move, and the policy that says so.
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
            self.protection.first_refused_prefix.map(|n| n as u64),
        )
    }
}

fn effect_json(
    head: &PreviewHead,
    policy: ProtectionMode,
    protected: &[usize],
    support: &[Row],
    conflicts: &[Row],
    first_refused_prefix: Option<u64>,
) -> Value {
    let sum = |of: fn(&Row) -> u64| count(support.iter().map(of).sum());
    let conflicts: Vec<usize> = conflicts.iter().map(|row| row.0).collect();
    json::object([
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
        ("first_refused_prefix", optional(first_refused_prefix)),
        ("source", head.source.clone().unwrap_or(Value::Null)),
        ("origin", head.origin.to_json()),
    ])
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
    last: Option<Value>,
    refused: Option<(u64, Value)>,
}

/// A retained draft as admission resolved it: its digest, the records it read, its origin, the label of the whole that a
/// part comes from, and whether a run prepared it or that whole.
pub(super) struct Drafted {
    pub(super) digest: String,
    pub(super) resolved: Option<ResolvedDraft>,
    pub(super) origin: Origin,
    pub(super) whole: Option<Value>,
    pub(super) prepared: bool,
}

/// A menu word as admission resolved it.
pub(super) struct WordDraft {
    digest: String,
    letters: Vec<Value>,
    word: Vec<Twist>,
    rotations: Vec<Value>,
    origin: Origin,
    source: Option<Value>,
    prepared: bool,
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

fn orbits(list: &[usize]) -> Value {
    Value::Array(list.iter().map(|&orbit| Value::Int(orbit as i64)).collect())
}

fn rows(list: &[Row]) -> Value {
    let row = |&(orbit, stickers, pieces): &Row| {
        json::object([("orbit", count(orbit as u64)), ("stickers", count(stickers)), ("pieces", count(pieces))])
    };
    Value::Array(list.iter().map(row).collect())
}

fn engine(error: impl std::fmt::Display) -> Error {
    Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {error}"))
}

/// How many `pieces` there are of each orbit, with the stickers they carry. A cap's centre is in no orbit: a turn
/// only spins it in its place, as a retained effect leaves its sticker where it was.
fn by_orbit(ctx: &Context, pieces: impl Iterator<Item = u32>) -> Result<Vec<Row>, Error> {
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

/// The pieces whose pose differs between `start` and `end`, ascending.
fn moved<'a>(start: &'a State, end: &'a State) -> impl Iterator<Item = u32> + 'a {
    (0..start.pose_ids().len() as u32).filter(|&piece| start.pose_of(piece as usize) != end.pose_of(piece as usize))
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
        resolved.reads.iter().all(|read| RecordRead::of(&read.record, self.records.get(&read.record)) == *read)
    }

    /// The typed reason why preview job `job` gave no preview, while no newer job did: the engine's code and message,
    /// the letters, the first refused prefix and `blocked_by`, every piece that crosses the cut of its last letter.
    pub fn refused_preview(&self, job: u64) -> Option<&Value> {
        self.ends.refused.as_ref().filter(|(id, _)| *id == job).map(|(_, value)| value)
    }

    /// What the window reads of the pending preview: its number, whether the newest frame shows it, the first frame of
    /// that run, the settle interval and what is left of it, its origin; and in `end` how the last preview ended,
    /// `dropped`, `stale` with its code or `committed` with its event, until the next one. A pending preview whose
    /// protection or draft changed is stale while it still stands there.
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
        let millis = |time: Duration| count(time.as_nanos().div_ceil(1_000_000) as u64);
        json::object([
            ("preview", optional(slot.map(|slot| slot.id))),
            ("presented", Value::Bool(slot.is_some_and(|slot| slot.state == PreviewState::Presented))),
            ("sequence", optional(first)),
            ("interval_ms", millis(self.settle_interval)),
            ("remaining_ms", millis(self.settle_remaining().unwrap_or_default())),
            ("origin", slot.map_or(Value::Null, |slot| slot.origin.to_json())),
            ("end", end),
        ])
    }

    /// The recipe of `letters`, in word steps of at most [`WORD_CHUNK`].
    pub fn recipe_of(&self, letters: &[i32]) -> Result<Recipe, Error> {
        let word = |part: &[i32]| {
            let moves = part.iter().map(|&letter| Value::Int(i64::from(letter))).collect();
            json::object([("kind", text("word")), ("moves", Value::Array(moves))])
        };
        Ok(self.kernel.recipe(&Value::Array(letters.chunks(WORD_CHUNK).map(word).collect()))?)
    }

    fn slot_fresh(&self, slot: &Slot) -> bool {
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
            PreviewState::Cancelled => ended(slot.id, "dropped", None, None),
            _ => ended(slot.id, "stale", Some(code::REVISION_CHANGED), None),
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

    /// `jumble.word.commit`'s availability once Jumble is on: that of `operation.execute`, for a menu word.
    pub(super) fn word_gate(&self) -> Result<(), Error> {
        let Some(slot) = self.slot.as_ref().filter(|slot| slot.state == PreviewState::Presented) else {
            return Err(Error::new(code::NO_FRESH_PREVIEW, "no presented preview"));
        };
        if !self.slot_fresh(slot) {
            return Err(Error::new(code::REVISION_CHANGED, "the preview is stale"));
        }
        match self.word_preview() {
            Some(word) if word.conflicts.is_empty() => Ok(()),
            _ => Err(Error::new(c600_jumble::codes::PIECE_WOULD_MOVE, c600_kernel::PROTECTED_MESSAGE)),
        }
    }

    /// The letters of a menu word, `{"cap", "letter"}` each, bound and resolved against the pinned menu at their caps as
    /// `jumble.twist.menu` resolves its own: their exact twists and rotation records, in order.
    pub(super) fn menu_word(&self, letters: &[Value]) -> Result<(Vec<Twist>, Vec<Value>), Error> {
        let Some(twists) = &self.twists else {
            return Err(Error::new(code::ROW_NOT_BUILT, "a menu word needs the host's pinned twist menu"));
        };
        let (mut word, mut rotations) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
        for letter in letters {
            let fits = letter
                .as_object()
                .is_some_and(|fields| fields.len() == 2 && fields.contains_key("cap") && fields.contains_key("letter"));
            if !fits {
                let detail = "a letter is exactly `jumble.twist.menu`'s `cap` and `letter`";
                return Err(Error::new(code::ARGUMENT_FORM, detail));
            }
            let binding = twist::binding_at(letter, "letter")?;
            let resolution = rotation::resolve(&twists.context, Some(&*twists.menu), &binding)?;
            if *resolution.twist.matrix == identity4() {
                let detail = "the menu's identity item moves no piece";
                return Err(Error::new(c600_kernel::codes::RECIPE_SHAPE, detail));
            }
            rotations.push(resolution.to_json());
            word.push(resolution.twist);
        }
        Ok((word, rotations))
    }

    /// The origin of a draft that names record `read`: who made its word, as its provenance block says.
    pub(super) fn record_origin(&self, caller: &Caller, read: &RecordRead) -> Origin {
        let (record, version) = (read.record.clone(), read.version);
        if record == solving::DRAFT || solving::reserved(&record) {
            return Origin::Workspace;
        }
        let run = match caller {
            Caller::Runtime { run } => Some(run.clone()),
            Caller::Shell => None,
        };
        let value = self.records.get(&record).and_then(|kept| kept.value.as_ref());
        let block = value.and_then(|value| json::parse(value.provenance.as_bytes()).ok());
        let producer = block.as_ref().and_then(|block| block.get("producer")?.get("kind")?.as_str());
        match producer {
            Some("import") if run.is_none() => Origin::Import { record, version },
            // A program's word, and one the solver picked from a program's list, which carries that program's label.
            _ if producer == Some("program") || run.is_some() || self.record_source(read).is_some() => {
                Origin::Script { record: Some((record, version)), run }
            }
            _ => Origin::Macro { record, version },
        }
    }

    /// Whether the mode in force is the one `draft` needs: Jumble on for a menu word or a repair
    /// ([`CommandLayer::jumble_mode`]), either mode for a part of the pending preview, and Jumble off for any other
    /// draft (LG2.8).
    pub(super) fn draft_mode(&self, draft: &Value) -> Result<(), Error> {
        match menu_form(draft) {
            Some(("part", _)) => Ok(()),
            Some(_) => self.jumble_mode("operation.preview"),
            None => self.retained_mode(),
        }
    }

    /// The preview job of a draft that is neither a recipe nor a record: a menu word, a repair, or a part of the pending
    /// preview. `None` for another draft.
    pub(super) fn menu_draft(&self, caller: &Caller, draft: &Value) -> Result<Option<JobKind>, Error> {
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
        if kind == "repair" && !(2..=3).contains(&letters.len()) {
            return form("a repair has two or three turns");
        }
        let (word, rotations) = self.menu_word(letters)?;
        let origin = if kind == "repair" { Origin::Repair } else { Origin::inline(caller, word.len()) };
        let (digest, letters) = (digest(draft), letters.to_vec());
        let draft = WordDraft { digest, letters, word, rotations, origin, source: None, prepared: false };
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
        if slot.origin == Origin::Repair {
            return form("a repair commits only as a whole: a part of it does not repair the pieces".to_owned());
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
        let origin = Origin::Part { first, of: of as u64, from: Box::new(slot.origin.clone()) };
        Ok(match slot {
            Slot::Word(preview) => JobKind::Word(Box::new(WordDraft {
                digest: digest(draft),
                letters: preview.letters[..cut].to_vec(),
                word: preview.word[..cut].to_vec(),
                rotations: preview.rotations[..cut].to_vec(),
                origin,
                source: preview.source.clone(),
                prepared: preview.prepared,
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
                let drafted = Drafted { digest, resolved, origin, whole, prepared };
                JobKind::Preview { recipe, drafted, caller: Caller::Shell }
            }
        })
    }

    /// Builds the preview of a menu word and settles its job: the preview, or the typed reason why there is none.
    pub(super) fn build_word(&mut self, id: u64, key: &Key, draft: WordDraft) {
        let status = match self.judge_word(id, &key.1, draft) {
            Err(error) => Status::Failed(error),
            Ok(Err((error, reason))) => {
                self.ends.refused = Some((id, reason));
                Status::Failed(error)
            }
            Ok(Ok(preview)) => {
                let result = ResultRef { job: Some(id), digest: digest(&preview.summary()) };
                self.hold(Slot::Word(Box::new(preview)));
                let revision = self.revision.clone();
                Status::Completed(Completion { kind: CompletionKind::PreviewReady, revision, result: Some(result) })
            }
        };
        self.settle(key, status);
        self.generation += 1;
    }

    /// Runs `draft`'s word from the head's poses, letter by letter, as the engine's own derivation does, and judges it
    /// under the policy in force. A word that protection refuses still has an end to show, as a retained one has (KN5.9);
    /// a word with a blocked letter has none. The commit derives and judges the word again by itself
    /// ([`CommandLayer::pose_word`]).
    #[allow(clippy::type_complexity)]
    fn judge_word(
        &self,
        id: u64,
        command: &str,
        draft: WordDraft,
    ) -> Result<Result<WordPreview, (Error, Value)>, Error> {
        self.jumble_mode("operation.preview")?;
        let (Some(twists), Some(head)) = (&self.twists, &self.jumbled) else { unreachable!("Jumble is on") };
        let ctx = &*twists.context;
        let start = head.derived.state().clone();
        let protect = jumble::protected_pieces(twists, self.protected.orbits());
        let strict = self.policy == ProtectionMode::Strict;
        let every = draft.word.len().div_ceil(MARKS);
        let (mut state, mut marks) = (start.clone(), Vec::new());
        let (mut first_refused_prefix, mut refused) = (None, Vec::new());
        for (at, twist) in draft.word.iter().enumerate() {
            if at > 0 && at % every == 0 {
                marks.push(state.clone());
            }
            let guard: &[u32] = if strict && first_refused_prefix.is_none() { &protect } else { &[] };
            let mut outcome = state.apply(ctx, twist, None, guard).map_err(engine)?;
            if let (TurnStatus::Protected, Some(report)) = (outcome.status, outcome.protection.take()) {
                (first_refused_prefix, refused) = (Some(at as u64 + 1), report.pieces);
                outcome = state.apply(ctx, twist, None, &[]).map_err(engine)?;
            }
            match outcome.status {
                TurnStatus::Admissible => {}
                TurnStatus::Blocked | TurnStatus::Invalid => {
                    let crossing = state.straddler_set(ctx, twist.grip, None).map_err(engine)?.pieces;
                    return Ok(Err(self.blocked_word(&draft, at, twist.grip, outcome.status, &crossing)));
                }
                status => return Err(engine(format!("letter {} answered {}", at + 1, status.as_str()))),
            }
        }
        if !strict {
            refused =
                protect.iter().copied().filter(|&p| start.pose_of(p as usize) != state.pose_of(p as usize)).collect();
        }
        let WordDraft { digest: draft, letters, word, rotations, origin, source, prepared } = draft;
        Ok(Ok(WordPreview {
            head: PreviewHead {
                id,
                command: command.to_owned(),
                caller: Caller::Shell,
                prepared,
                deps: self.deps(&draft),
                literal: levels::word_digest(&word),
                state: PreviewState::Ready,
                replaced: self.replacing(),
                source,
                origin,
            },
            letters,
            word,
            rotations,
            base: head.digest.clone(),
            post: state.digest(ctx),
            revision: self.revision.to_json(),
            protected: self.protected.orbits().to_vec(),
            policy: self.policy,
            support: by_orbit(ctx, moved(&start, &state))?,
            conflicts: by_orbit(ctx, refused.into_iter())?,
            first_refused_prefix,
            start,
            end: state,
            marks,
            every,
        }))
    }

    /// Why letter `at` of `draft`'s word cannot turn: the engine's code, and `crossing`, the pieces that cross the cut of
    /// its cap in the state before it.
    fn blocked_word(
        &self,
        draft: &WordDraft,
        at: usize,
        cap: usize,
        status: TurnStatus,
        crossing: &[u32],
    ) -> (Error, Value) {
        let prefix = at as u64 + 1;
        let pieces = match crossing.len() {
            1 => "1 piece crosses".to_owned(),
            n => format!("{n} pieces cross"),
        };
        let detail = format!(
            "The word is refused at prefix {prefix}: its last letter is {}, {pieces} cap {cap}'s cut",
            status.as_str()
        );
        let reason = json::object([
            ("code", text(WORD_BLOCKED_PREFIX)),
            ("message", text(&detail)),
            ("literal", text(&levels::word_digest(&draft.word))),
            ("letters", Value::Array(draft.letters.clone())),
            ("steps", count(draft.letters.len() as u64)),
            ("revision", self.revision.to_json()),
            ("base", text(self.state_digest())),
            ("post", Value::Null),
            ("orbits", orbits(self.protected.orbits())),
            ("policy", text(policy_name(self.policy))),
            ("conflicts", Value::Array(Vec::new())),
            ("first_refused_prefix", count(prefix)),
            ("cap", count(cap as u64)),
            ("blocked_by", Value::Array(crossing.iter().map(|&piece| Value::Int(i64::from(piece))).collect())),
            ("origin", draft.origin.to_json()),
            ("commit_args", Value::Null),
        ]);
        (Error::new(WORD_BLOCKED_PREFIX, detail), reason)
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
