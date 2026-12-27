//! The time and the origin of each durable action (P4, part 2; the ruling of 25 December 2026; draft).
//!
//! The journal's records are frozen and hold neither, so they stand in notes beside it: one [`Note`] per durable
//! action, handed to the store ([`Store::note`]) once the action is durable and adopted. A note decides nothing. An
//! action whose note is missing, cut, foreign or doubled is an action whose time and origin are not known, and a note
//! that could not be written changes no answer: the layer counts it, and the history page says so once.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use c600_jumble::q5::Mat4;

use super::scramble::Scramble;
use super::setups::TableWay;
use super::*;
use crate::documents::LOG_IMPORT_ROW;

/// The version of a note's form.
const VERSION: i64 = 1;
/// The longest line of a note, its end not counted. A longer one is no note.
pub const NOTE_BYTES: usize = 4_096;
const DAY: u64 = 86_400;
/// How many proposed words are remembered ([`Proposed`]).
pub(super) const PROPOSED: usize = 4_096;
/// The longest line of handed-out words ([`Maker::line`]). A run whose line would be longer is remembered for this opening
/// only.
const HANDED_LINE: usize = 1 << 20;
/// How many bytes of such lines a store keeps for a session. Lines that would pass it take the place of all earlier ones,
/// with the newest words of the list in at most half of it.
const HANDED_BYTES: usize = 4 << 20;

/// Where the word or the change of an action came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// One turn of the solver's: a press of a twist row, or an inline word of one letter.
    Turn,
    /// The letters that the solver entered: an inline word, the three phases of the operation draft, or a record whose
    /// block says so. A word that the layer proposed is not one of them ([`Proposed`]).
    Typed,
    /// One saved macro, whole, at the version its record had.
    Macro {
        record: String,
        version: u64,
    },
    /// One saved macro whose block was imported (`parts: false`) or has nested imported parts (`parts: true`).
    ImportedMacro {
        record: String,
        version: u64,
        parts: bool,
    },
    /// A typed/composed draft word that includes an imported part.
    ImportedParts,
    /// A script's result, by its document's name, if the host knows one, and the SHA-256 of its source, as the word's
    /// provenance block names it ([`script`]). `None` for what neither says.
    Script {
        document: Option<String>,
        source: Option<String>,
    },
    /// A row of the repair list at the cap that the solver named.
    Repair,
    Import,
    /// A scramble that the program drew and the solver committed ([`super::scramble`]).
    Scramble(Scramble),
    /// A word with ways of the program's table in it ([`TableWay`]), which the solver picked from the list and did not
    /// type. `from` is where its other turns came from: `None` when it has no others, `Some(None)` when that is not known.
    Way {
        ways: Vec<TableWay>,
        from: Option<Option<Box<Origin>>>,
    },
    /// The first `first` of the `of` letters of a word from `from`, which is never a part itself ([`Origin::part`]).
    Part {
        first: u64,
        of: u64,
        from: Box<Origin>,
    },
    /// A change of the workspace, the protection or the mode, or a step of the session's lifecycle.
    Workspace,
}

impl Origin {
    /// The first `first` of `of` letters of a word from this origin. The part of a part is a part of the whole word.
    pub fn part(self, first: u64, of: u64) -> Origin {
        match self {
            Origin::Part { of, from, .. } if first < of => Origin::Part { first, of, from },
            whole if first < of => Origin::Part { first, of, from: Box::new(whole) },
            whole => whole,
        }
    }

    /// The name of the document of the script that a word came from, whole or in part.
    pub(super) fn document(&self) -> Option<&str> {
        match self {
            Origin::Script { document, .. } => document.as_deref(),
            Origin::Part { from, .. } | Origin::Way { from: Some(Some(from)), .. } => from.document(),
            _ => None,
        }
    }

    /// Whether this origin carries an import mark (direct or nested parts).
    pub(super) fn is_imported(&self) -> bool {
        match self {
            Origin::Import | Origin::ImportedMacro { .. } | Origin::ImportedParts => true,
            Origin::Part { from, .. } | Origin::Way { from: Some(Some(from)), .. } => from.is_imported(),
            _ => false,
        }
    }

    pub fn to_json(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        let (kind, fields) = match self {
            Origin::Turn => ("turn", vec![]),
            Origin::Typed => ("typed", vec![]),
            Origin::ImportedParts => ("typed", vec![("imported_parts", Value::Bool(true))]),
            Origin::Macro { record, version } => {
                ("macro", vec![("record", text(record)), ("version", Value::Int(*version as i64))])
            }
            Origin::ImportedMacro { record, version, parts } => {
                let flag = if *parts { "imported_parts" } else { "imported" };
                (
                    "macro",
                    vec![(flag, Value::Bool(true)), ("record", text(record)), ("version", Value::Int(*version as i64))],
                )
            }
            Origin::Script { document, source } => {
                let known = |value: &Option<String>| value.as_deref().map_or(Value::Null, text);
                ("script", vec![("document", known(document)), ("source", known(source))])
            }
            Origin::Repair => ("repair", vec![]),
            Origin::Import => ("import", vec![]),
            Origin::Scramble(made) => {
                let mut fields = vec![("generator", text(&made.generator)), ("length", Value::Int(made.length as i64))];
                if let Some(lattice) = made.lattice_length() {
                    fields.push(("lattice_length", Value::Int(lattice as i64)));
                }
                fields.push(("seed", Value::Int(made.seed as i64)));
                ("scramble", fields)
            }
            Origin::Way { ways, from } => {
                let from = from.as_ref().map(|from| from.as_ref().map_or(Value::Null, |from| from.to_json()));
                let ways = ("ways", Value::Array(ways.iter().map(TableWay::to_json).collect()));
                ("way", [ways].into_iter().chain(from.map(|from| ("from", from))).collect())
            }
            Origin::Part { first, of, from } => {
                let counts = [("first", Value::Int(*first as i64)), ("of", Value::Int(*of as i64))];
                ("part", counts.into_iter().chain([("from", from.to_json())]).collect())
            }
            Origin::Workspace => ("workspace", vec![]),
        };
        let kind = ("kind", text(kind));
        Value::Object(fields.into_iter().chain([kind]).map(|(key, value)| (key.to_owned(), value)).collect())
    }

    /// Reads [`Origin::to_json`]'s form strictly: a known kind with its own fields and no other.
    pub fn from_json(value: &Value) -> Option<Origin> {
        let nat = |key: &str| u64::try_from(value.get(key)?.as_i64()?).ok();
        let origin = match value.get("kind")?.as_str()? {
            "turn" => Origin::Turn,
            "typed" => match value.get("imported_parts") {
                Some(Value::Bool(true)) => Origin::ImportedParts,
                _ => Origin::Typed,
            },
            "macro" => {
                let record = value.get("record")?.as_str().filter(|name| name.starts_with(MACRO_PREFIX))?.to_owned();
                let version = nat("version")?;
                match (
                    value.get("imported") == Some(&Value::Bool(true)),
                    value.get("imported_parts") == Some(&Value::Bool(true)),
                ) {
                    (true, false) => Origin::ImportedMacro { record, version, parts: false },
                    (false, true) => Origin::ImportedMacro { record, version, parts: true },
                    (false, false) => Origin::Macro { record, version },
                    (true, true) => return None,
                }
            }
            "script" => {
                let known = |key: &str| match value.get(key)? {
                    Value::Null => Some(None),
                    known => Some(Some(known.as_str()?.to_owned())),
                };
                let source = known("source")?;
                if !source.as_deref().is_none_or(sha256) {
                    return None;
                }
                Origin::Script { document: known("document")?, source }
            }
            "repair" => Origin::Repair,
            "import" => Origin::Import,
            "scramble" => Origin::Scramble(Scramble::read(value)?),
            "way" => Origin::Way {
                ways: Some(value.get("ways")?.as_array()?).filter(|ways| !ways.is_empty()).and_then(TableWay::list)?,
                from: match value.get("from") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    // Only what a draft can hold beside a way.
                    Some(from) => Some(Some(Origin::from_json(from).map(Box::new).filter(|from| {
                        matches!(
                            **from,
                            Origin::Macro { .. }
                                | Origin::ImportedMacro { .. }
                                | Origin::Typed
                                | Origin::ImportedParts
                                | Origin::Script { .. }
                                | Origin::Import
                        )
                    })?)),
                },
            },
            "part" => Origin::Part {
                first: nat("first")?,
                of: nat("of").filter(|of| nat("first").is_some_and(|first| first < *of))?,
                from: match Origin::from_json(value.get("from")?)? {
                    // A scramble is committed and undone only as a whole.
                    Origin::Part { .. } | Origin::Scramble(_) => return None,
                    from => Box::new(from),
                },
            },
            "workspace" => Origin::Workspace,
            _ => return None,
        };
        (origin.to_json() == *value).then_some(origin)
    }
}

/// What is known about one durable action beside its journal record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The action's order.
    pub order: u64,
    /// When the action was made: `YYYY-MM-DDTHH:MM:SSZ`, by the computer's clock.
    pub utc: String,
    /// `None` when the layer does not know where the action came from.
    pub origin: Option<Origin>,
}

impl Note {
    /// The note as a store keeps it: one line of canonical JSON, `{"digest", "order", "origin", "utc", "v"}`, bound to
    /// its action by `digest`, the SHA-256 of the action's journal record. `None` for a line over [`NOTE_BYTES`]. The
    /// free texts in it are the name of a macro's record and the name of a script's document, which is never a path.
    pub fn line(&self, digest: &str) -> Option<String> {
        let line = self.to_json(digest).canonical();
        (line.len() <= NOTE_BYTES).then(|| line + "\n")
    }

    /// Reads one line without its end, strictly in [`Note::line`]'s form, with the digest that it is bound to.
    pub fn read(line: &[u8]) -> Option<(String, Note)> {
        let value = json::parse(Some(line).filter(|line| line.len() <= NOTE_BYTES)?).ok()?;
        Note::from_json(&value).filter(|_| value.canonical().as_bytes() == line)
    }

    fn to_json(&self, digest: &str) -> Value {
        json::object([
            ("digest", Value::String(digest.to_owned())),
            ("order", Value::Int(self.order as i64)),
            ("origin", self.origin.as_ref().map_or(Value::Null, Origin::to_json)),
            ("utc", Value::String(self.utc.clone())),
            ("v", Value::Int(VERSION)),
        ])
    }

    fn from_json(value: &Value) -> Option<(String, Note)> {
        let origin = match value.get("origin")? {
            Value::Null => None,
            origin => Some(Origin::from_json(origin)?),
        };
        let note = Note {
            order: u64::try_from(value.get("order")?.as_i64()?).ok()?,
            utc: value.get("utc")?.as_str().filter(|utc| read_utc(utc).is_some())?.to_owned(),
            origin,
        };
        let digest = value.get("digest")?.as_str().filter(|digest| sha256(digest))?.to_owned();
        (note.to_json(&digest) == *value).then_some((digest, note))
    }
}

/// Who made a word that was handed out: its provenance block, and the name of the document that held the program, where the
/// host gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Maker {
    pub(super) block: String,
    pub(super) document: Option<String>,
}

impl Maker {
    /// The line that a store keeps for `words`, literal digests that a run handed out: canonical JSON,
    /// `{"block", "document", "v", "words"}`, with a line end on both sides, so that a line cut before it spoils no other.
    /// It holds the digests and no letter. `None` for a line over [`HANDED_LINE`].
    fn line<'a>(&self, words: impl Iterator<Item = &'a str>) -> Option<String> {
        let text = |s: &str| Value::String(s.to_owned());
        let line = json::object([
            ("block", text(&self.block)),
            ("document", self.document.as_deref().map_or(Value::Null, text)),
            ("v", Value::Int(VERSION)),
            ("words", Value::Array(words.map(text).collect())),
        ]);
        Some(format!("\n{}\n", line.canonical())).filter(|line| line.len() <= HANDED_LINE)
    }

    /// Reads one line without its ends, strictly in [`Maker::line`]'s form, with its words.
    fn read(line: &[u8]) -> Option<(Maker, Vec<String>)> {
        let value = json::parse(Some(line).filter(|line| line.len() <= HANDED_LINE)?).ok()?;
        let block = value.get("block")?.as_str().filter(|block| crate::store::block_reads(block))?.to_owned();
        let document = match value.get("document")? {
            Value::Null => None,
            name => Some(name.as_str()?.to_owned()),
        };
        let words = value.get("words")?.as_array()?.iter().map(|word| word.as_str().filter(|word| sha256(word)));
        let words: Vec<String> = words.map(|word| word.map(str::to_owned)).collect::<Option<_>>()?;
        let maker = Maker { block, document };
        let form = maker.line(words.iter().map(String::as_str))?;
        (form.trim_matches('\n').as_bytes() == line).then_some((maker, words))
    }
}

/// The words that were handed out, each with the turn in which it last was and who made it.
type Words = HashMap<String, (u64, Option<Arc<Maker>>)>;

/// The words that the session handed out and that the solver is not known to have entered, by their literal digests
/// ([`Preview::literal`]), each with who made it, where the layer knows that: every word that a run gave, printed or
/// proposed, with a preview or without, and a word that the history or a playback gives back. A draft does not say where
/// its letters come from, so a word equal to one of these is not known to be typed, and it is the work of the one that
/// handed it out last. The newest [`PROPOSED`] stand. A store keeps the words of programs ([`Store::hand_out`]), so they
/// stand after a reopen too; the others are remembered for one opening.
#[derive(Default)]
pub(super) struct Proposed {
    /// Shared with the drafts that were admitted and wait for their literal digest ([`Entered`]): each sees the words that
    /// were handed out before it.
    words: Arc<Words>,
    /// The words by the turn in which each was last handed out.
    turns: BTreeMap<u64, String>,
    turn: u64,
    /// How many bytes of lines the store holds.
    kept: usize,
}

impl Proposed {
    /// Makes `word` the newest, and answers whether its maker is another one than before. A maker that is not known leaves
    /// the known one, and one without the document's name leaves the name that the same block had.
    pub(super) fn add(&mut self, word: String, maker: Option<Arc<Maker>>) -> bool {
        let words = Arc::make_mut(&mut self.words);
        let known = words.remove(&word);
        let known = known.and_then(|(turn, known)| self.turns.remove(&turn).and(known));
        let maker = match (maker, known.clone()) {
            (Some(new), Some(old)) if new.document.is_none() && new.block == old.block => Some(old),
            (new, old) => new.or(old),
        };
        let new = maker != known;
        self.turn += 1;
        self.turns.insert(self.turn, word.clone());
        words.insert(word, (self.turn, maker));
        if self.turns.len() > PROPOSED {
            let oldest = self.turns.pop_first();
            oldest.and_then(|(_, word)| words.remove(&word));
        }
        new
    }

    /// Who made `word`, if that is known, for a word that was handed out.
    pub(super) fn get(&self, word: &str) -> Option<Option<&Maker>> {
        self.words.get(word).map(|(_, maker)| maker.as_deref())
    }

    /// The lines of the newest words with a program's block, the oldest first, in at most `limit` bytes.
    fn lines(&self, limit: usize) -> String {
        let made = |word: &String| Some((word.clone(), self.words[word].1.clone()?));
        let mut groups: Vec<(Arc<Maker>, Vec<String>)> = Vec::new();
        for (word, maker) in self.turns.values().filter_map(made).filter(|(_, maker)| by_program(&maker.block)) {
            match groups.last_mut().filter(|(last, _)| *last == maker) {
                Some((_, words)) => words.push(word),
                None => groups.push((maker, vec![word])),
            }
        }
        let (mut lines, mut size) = (Vec::new(), 0);
        for (maker, words) in groups.iter().rev() {
            let Some(line) = maker.line(words.iter().map(String::as_str)) else { continue };
            size += line.len();
            if size > limit {
                break;
            }
            lines.push(line);
        }
        lines.into_iter().rev().collect()
    }
}

/// Where a draft's word came from, as admission knows it: an inline word's origin waits for the word's literal digest,
/// which the preview's computation gives.
pub(super) enum Entered {
    Known(Option<Origin>),
    Inline { caller: Caller, proposed: Arc<Words> },
}

impl Entered {
    /// The origin of a word of `letters` turns with the literal digest `literal`, and the maker of one that was handed out
    /// before the draft was admitted ([`Proposed`]). An inline word is a run's, or the solver's one turn or typed word. A
    /// word that was handed out is what its block says, and never typed; the layer reads the block when the preview lands
    /// ([`CommandLayer::name_maker`]). A run's recipe names no program: its word comes with a block only through
    /// [`CommandLayer::finish_run`].
    pub(super) fn origin(self, literal: &str, letters: usize) -> (Option<Origin>, Option<Arc<Maker>>) {
        match self {
            Entered::Known(origin) => (origin, None),
            Entered::Inline { caller: Caller::Runtime { .. }, .. } => (Some(script(&Value::Null, None)), None),
            Entered::Inline { proposed, .. } => match proposed.get(literal) {
                Some((_, maker)) => (None, maker.clone()),
                None => (Some(if letters == 1 { Origin::Turn } else { Origin::Typed }), None),
            },
        }
    }
}

/// Whether `block` names a program as the one that made its word.
pub(super) fn by_program(block: &str) -> bool {
    let kind = |block: Value| Some(block.get("producer")?.get("kind")?.as_str()? == "program");
    json::parse(block.as_bytes()).ok().and_then(kind).unwrap_or(false)
}

impl<S: Store> CommandLayer<S> {
    /// The computer's clock, which a test replaces.
    pub fn set_wall_clock(&mut self, clock: fn() -> SystemTime) {
        self.ledger.clock = Some(clock);
    }

    /// The note of the action that is about to be written, made while the layer still holds what the action came from.
    pub(super) fn begin_note(&mut self, adoption: &Adoption) {
        self.ledger.noting = self.note(adoption.transaction.order, self.origin_of(adoption));
    }

    /// `None` when the clock names no time that a note can hold. An origin too long for a line is one not known.
    pub(super) fn note(&self, order: u64, origin: Option<Origin>) -> Option<Note> {
        let now = self.ledger.clock.map_or_else(SystemTime::now, |clock| clock());
        let note = Note { order, utc: utc(now)?, origin };
        let fits = note.line(&sha256_hex(&[])).is_some();
        Some(if fits { note } else { Note { origin: None, ..note } })
    }

    /// Gives the note to the store once its action is durable and adopted. The answer changes nothing but the count. Where
    /// there is no note, the store is told so, or a backup would wait for it for good.
    pub(super) fn write_note(&mut self) {
        match self.ledger.noting.take().filter(|note| self.store.note(note)) {
            Some(note) => {
                self.ledger.notes.insert(note.order, note);
            }
            None => {
                self.store.no_note(self.order);
                self.ledger.unnoted += 1;
            }
        }
    }

    /// The origin of entry `order`: what its note says. Where the note is missing or knows none, that it is a script's
    /// when the block of the entry's journal record, which is the authority on who made the word, names a program, and
    /// that it is a scramble when the journal says so ([`super::completion`]).
    pub(super) fn origin_at(&self, order: u64) -> Option<Origin> {
        let noted = self.ledger.notes.get(&order).and_then(|note| note.origin.clone());
        noted
            .or_else(|| {
                self.block_origin(self.ledger.block(order)?)
                    .filter(|o| matches!(o, Origin::Script { .. } | Origin::Import | Origin::ImportedParts))
            })
            .or_else(|| self.scramble_at(order).cloned().map(Origin::Scramble))
    }

    /// Remembers the word of an inline draft that the layer hands out, with the block that it was made with and the name
    /// of its document ([`Proposed`]).
    pub(super) fn propose(&mut self, draft: &Value, block: Option<String>, document: Option<String>) {
        let maker = block.map(|block| Arc::new(Maker { block, document }));
        if let Some(letters) = draft.get("letters").and_then(Value::as_array) {
            if let Ok((word, _)) = self.menu_word(letters) {
                self.ledger.proposed.add(c600_jumble::levels::word_digest(&word), maker);
            }
            return;
        }
        let recipe = draft.get("recipe").and_then(|recipe| self.kernel.recipe(recipe).ok());
        if let Some(letters) = recipe.and_then(|recipe| self.kernel.letters(&recipe).ok()) {
            let letters: Vec<i64> = letters.into_iter().map(i64::from).collect();
            self.ledger.proposed.add(crate::macros::literal_digest(Alphabet::Full, &letters), maker);
        }
    }

    /// Remembers the words that a run hands out, at the moment that its host shows them, also when no preview is made of
    /// them ([`Proposed`]). `words` are the literal digests of Full words ([`crate::macros::literal_digest`]) in the order
    /// that the run gave them, `block` is the block that the run's boundary built, and `document` is the name, and never a
    /// path, of the document that holds the program. A solver who types such a word may (BND.13), and the word is then the
    /// script's, with its class and assistance. [`CommandLayer::finish_run`] does this for the word that it is given; the
    /// host does it for every other word of the output. A text that only spells a word is none of them.
    pub fn run_handed_out(&mut self, words: Vec<String>, block: &str, document: Option<String>) {
        // A block that a commit could not keep would keep the solver from the word, so such a word is only not typed.
        let reads = crate::store::block_reads(block);
        let maker = reads.then(|| Arc::new(Maker { block: block.to_owned(), document }));
        let from = words.len().saturating_sub(PROPOSED);
        let words = words.into_iter().skip(from).filter(|word| sha256(word));
        let proposed = &mut self.ledger.proposed;
        let new: Vec<String> = words.filter(|word| proposed.add(word.clone(), maker.clone())).collect();
        let Some(maker) = maker.filter(|_| !new.is_empty()) else { return };
        let Some(line) = maker.line(new.iter().map(String::as_str)) else { return };
        // Nothing is decided by the store's answer: without the line, the word is remembered for this opening.
        if proposed.kept + line.len() <= HANDED_BYTES {
            if self.store.hand_out(line.as_bytes(), false) {
                proposed.kept += line.len();
            }
        } else {
            let lines = proposed.lines(HANDED_BYTES / 2);
            if self.store.hand_out(lines.as_bytes(), true) {
                proposed.kept = lines.len();
            }
        }
    }

    /// Fills the list at a reopen, once the notes are read: the words of programs that the journal's commits name, and
    /// after them those that the store kept.
    pub(super) fn recall_handed_out(&mut self) {
        let named = self.ledger.programs_words();
        for (word, maker) in named.into_iter().rev() {
            self.ledger.proposed.add(word, Some(Arc::new(maker)));
        }
        let bytes = self.store.handed_out(HANDED_BYTES + HANDED_LINE);
        self.ledger.proposed.kept = bytes.len();
        for (maker, words) in bytes.split(|&byte| byte == b'\n').filter_map(Maker::read) {
            let maker = Arc::new(maker);
            words.into_iter().for_each(|word| _ = self.ledger.proposed.add(word, Some(maker.clone())));
        }
    }

    /// Who made the word `letters` of the retained puzzle, when it is one that was handed out and that somebody else than
    /// the solver had a part in.
    pub(super) fn handed_out(&self, letters: &[i64]) -> Option<&Maker> {
        let word = crate::macros::literal_digest(Alphabet::Full, letters);
        self.known_maker(&word).filter(|maker| !library::own_block(&maker.block, &[]))
    }

    /// The maker of a word on the list, unless the host's reader no longer reads its block: a commit would be refused with
    /// it, and nothing keeps the solver from the letters (BND.13).
    fn known_maker(&self, word: &str) -> Option<&Maker> {
        self.ledger.proposed.get(word)?.filter(|maker| self.reads_maker(maker))
    }

    fn reads_maker(&self, maker: &Maker) -> bool {
        self.provenance.as_ref().is_none_or(|reader| reader.check(maker.block.as_bytes()).is_ok())
    }

    /// Names `maker`, who made the handed out word of the computed preview `slot`, as the preview's origin, label and
    /// block, unless the host's reader no longer reads the block. Answers whether it did.
    pub(super) fn name_maker(&self, slot: &mut Slot, maker: &Maker) -> bool {
        if !self.reads_maker(maker) {
            return false;
        }
        slot.origin = self.maker_origin(maker);
        if let Slot::Retained(preview) = slot {
            preview.source = self.block_source(&maker.block).map(|(label, _)| label);
            preview.block = Some(maker.block.clone());
        }
        true
    }

    /// The origin of a word that `maker` made: a script's, or not known, since it was handed out and nobody typed it first.
    pub(super) fn maker_origin(&self, maker: &Maker) -> Option<Origin> {
        match self.block_origin(&maker.block)? {
            Origin::Script { source, .. } => Some(Origin::Script { document: maker.document.clone(), source }),
            Origin::Typed => None,
            other => Some(other),
        }
    }

    /// Where the action comes from, as far as the layer knows it; it never guesses. A step back or forward comes from
    /// where the action that it moves over came from, and a word from where the preview that it commits did.
    fn origin_of(&self, adoption: &Adoption) -> Option<Origin> {
        let t = &adoption.transaction;
        if let Some(target) = t.target {
            return self.origin_at(target);
        }
        let node = match &adoption.tree {
            Tree::Push { node: Some((_, node)), .. } => Some(node),
            _ => None,
        };
        match t.row.as_str() {
            TWIST_ROW | JUMBLE_TWIST_ROW => Some(Origin::Turn),
            LOG_IMPORT_ROW => Some(Origin::Import),
            "operation.execute" | ONE_KEY_ROW | JUMBLE_WORD_ROW => {
                self.slot.as_ref().filter(|slot| adoption.preview == Some(slot.id))?.origin.clone()
            }
            PARTIAL_UNDO_ROW => {
                let (entry, kept) = node?.partial?;
                let of = self.nodes.get(&entry)?.recipe.as_ref()?.primitive_count();
                Some(self.origin_at(entry)?.part(kept as u64, of as u64))
            }
            _ => Some(Origin::Workspace),
        }
    }

    /// An inline word that `caller` enters now.
    pub(super) fn entered(&self, caller: &Caller) -> Entered {
        Entered::Inline { caller: caller.clone(), proposed: Arc::clone(&self.ledger.proposed.words) }
    }

    /// The origin of `resolved`, a word from records: what `from` says of it, around the ways of the table that they name.
    /// `from` is then asked for the word without the ways, and where it knows nothing, the block of a program in the rest
    /// does.
    pub(super) fn around_ways(
        &self,
        resolved: &ResolvedDraft,
        from: impl Fn(&ResolvedDraft) -> Option<Origin>,
    ) -> Option<Origin> {
        let drafted = resolved.source == solving::draft_ref();
        let items = match drafted {
            true => solving::phases(self).map(|(_, items)| items).concat(),
            false => resolved.reads.iter().map(RecordRead::to_json).collect(),
        };
        let ways = self.ways_in(&items);
        if ways.is_empty() {
            return from(resolved);
        }
        let mut rest = resolved.clone();
        if drafted {
            let others: Vec<Value> = items.into_iter().filter(|item| TableWay::of(item).is_none()).collect();
            rest.letters = self.read_phase(&others, None).unwrap_or_default();
        }
        let made = || self.block_origin(&self.word_block(resolved)?).filter(|origin| *origin != Origin::Typed);
        let from = (!rest.letters.is_empty()).then(|| from(&rest).or_else(made).map(Box::new));
        Some(Origin::Way { ways, from })
    }

    /// The origin of a word that a draft took from records, as far as they say it. A word that a run chose is a script's,
    /// of the program that made it if the records name one.
    pub(super) fn record_origin(&self, caller: &Caller, resolved: &ResolvedDraft) -> Option<Origin> {
        if let Some((_, made)) = self.staged_scramble().filter(|_| resolved.source == solving::draft_ref()) {
            return Some(Origin::Scramble(made));
        }
        if matches!(caller, Caller::Runtime { .. }) {
            return Some(script(&self.source_of(Some(resolved)).unwrap_or(Value::Null), None));
        }
        let origin = saved_origin(resolved, &self.records).or_else(|| self.kept_origin(resolved))?;
        let origin = match origin {
            Origin::Macro { record, version } => match self.record(&record).map(|v| self.import_flags(&v.provenance)) {
                Some((true, _)) => Origin::ImportedMacro { record, version, parts: false },
                Some((false, true)) => Origin::ImportedMacro { record, version, parts: true },
                _ => Origin::Macro { record, version },
            },
            Origin::Typed => {
                let any_imp = resolved.reads.iter().filter(|r| !solving::reserved(&r.record)).any(|r| {
                    self.record(&r.record).is_some_and(|v| self.import_flags(&v.provenance) != (false, false))
                });
                if any_imp {
                    Origin::ImportedParts
                } else {
                    Origin::Typed
                }
            }
            other => other,
        };
        let proposed = || {
            let word = crate::macros::literal_digest(Alphabet::Full, &resolved.letters);
            self.ledger.proposed.get(&word).is_some()
        };
        (origin != Origin::Typed || (self.source_of(Some(resolved)).is_none() && !proposed())).then_some(origin)
    }

    /// The origin of the word of a record that is no macro: who made it, as its provenance block says.
    fn kept_origin(&self, resolved: &ResolvedDraft) -> Option<Origin> {
        let [read] = resolved.reads.as_slice() else { return None };
        if solving::reserved(&read.record) {
            return None;
        }
        self.block_origin(&self.records.get(&read.record)?.value.as_ref()?.provenance)
    }

    /// The origin that `block` says. A word that the solver picked from a program's list has that program's label, so it
    /// is the program's.
    pub(super) fn block_origin(&self, block: &str) -> Option<Origin> {
        let read = json::parse(block.as_bytes()).ok()?;
        let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
        let picked = read.get("pick").is_some_and(|pick| *pick != Value::Null);
        let made = || self.block_source(block).map(|(label, _)| script(&label, None));
        match text(read.get("producer").and_then(|producer| producer.get("kind"))).as_deref() {
            Some("import") => Some(Origin::Import),
            Some("program") => Some(made().unwrap_or_else(|| script(&Value::Null, None))),
            _ if picked && made().is_some() => made(),
            Some("manual") if !picked && text(read.get("author")).as_deref() == Some("own") => {
                Some(if self.import_flags(block).1 { Origin::ImportedParts } else { Origin::Typed })
            }
            _ => None,
        }
    }

    /// Whether `word` is a row of the repair list that the solver asked for at this state: x at the cap of the list, y
    /// at the row's cap d, and z at the cap of the list. A row whose z is the identity is the word x, y.
    pub(super) fn is_repair(&self, word: &[Twist]) -> bool {
        let (x, y, z) = match word {
            [x, y, z] if x.grip == z.grip => (x, y, (*z.matrix).clone()),
            [x, y] => (x, y, identity4()),
            _ => return false,
        };
        let list = self.repairs.iter().map(|(_, list)| list).find(|list| crate::repair::complete(list));
        let (Some(twists), Some(list)) = (&self.twists, list) else { return false };
        let at = |cap: usize| twists.menu.for_cap(&twists.context, cap).ok();
        let Some(meeting) = at(x.grip) else { return false };
        let cap = list.get("parameters").and_then(|parameters| parameters.get("cap")).and_then(Value::as_i64);
        let (Some(cut), Some(rows)) = (at(y.grip), list.get("rows").and_then(Value::as_array)) else { return false };
        let item = |items: &[Twist], index: &Value, matrix: &Mat4| {
            let index = index.as_i64().and_then(|index| usize::try_from(index).ok());
            index.and_then(|index| items.get(index)).is_some_and(|item| *item.matrix == *matrix)
        };
        cap == Some(x.grip as i64)
            && rows.iter().filter_map(Value::as_array).any(|row| match row {
                [first, d, second, third, ..] => {
                    d.as_i64() == Some(y.grip as i64)
                        && item(&meeting, first, &x.matrix)
                        && item(&cut, second, &y.matrix)
                        && item(&meeting, third, &z)
                }
                _ => false,
            })
    }
}

/// The origin of a script's word, from its label ([`CommandLayer::block_source`]) and the name of its document. The one
/// way to it: the source is always the program that the word's own block names, so a note never says another one than the
/// journal.
pub(super) fn script(label: &Value, document: Option<String>) -> Origin {
    let source = label.get("program").and_then(|program| program.get("module")).and_then(Value::as_str);
    Origin::Script { document, source: source.filter(|digest| sha256(digest)).map(str::to_owned) }
}

/// The origin of a word that a draft took from `records`, when it is one whole macro or the solver's operation draft,
/// whichever of their macros its phases name. A word that another record holds may be a program's, a picked one or an
/// imported one, which only that record's block says ([`CommandLayer::kept_origin`]), and a phase does not ask it.
fn saved_origin(resolved: &ResolvedDraft, records: &BTreeMap<String, WorkspaceRecord>) -> Option<Origin> {
    let reads: Vec<_> = resolved.reads.iter().filter(|read| !solving::reserved(&read.record)).collect();
    if !reads.iter().all(|read| read.record.starts_with(MACRO_PREFIX)) {
        return None;
    }
    if let [read] = reads.as_slice() {
        let value = records.get(&read.record).and_then(|record| record.value.as_ref());
        let saved = value.and_then(|value| Macro::from_payload(&value.payload));
        if saved.is_some_and(|saved| saved.alphabet == Alphabet::Full && saved.letters == resolved.letters) {
            return Some(Origin::Macro { record: read.record.clone(), version: read.version });
        }
    }
    (resolved.source == solving::draft_ref()).then_some(Origin::Typed)
}

pub(super) fn sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `time` as `YYYY-MM-DDTHH:MM:SSZ`, in the Gregorian calendar. `None` for a clock before 1970 or after 9999.
fn utc(time: SystemTime) -> Option<String> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let (days, rest) = (seconds / DAY, seconds % DAY);
    // Count from 1 March 2000 less five cycles of 400 years, so that a leap day ends its year.
    let days = days + 719_468;
    let (cycle, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    let year = 400 * cycle + year + next;
    let (hour, minute, second) = (rest / 3_600, rest / 60 % 60, rest % 60);
    (year <= 9_999).then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"))
}

/// The time that [`utc`] writes as `text`; `None` for any other text, a day that no month has included.
pub(super) fn read_utc(text: &str) -> Option<SystemTime> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let seconds = 3_600 * part(11, 13)? + 60 * part(14, 16)? + part(17, 19)?;
    let (year, month) = if month > 2 { (year, month - 3) } else { (year.checked_sub(1)?, month + 9) };
    let of_year = (153 * month + 2) / 5 + day.checked_sub(1)?;
    let days = 365 * year + year / 4 - year / 100 + year / 400 + of_year;
    let time = UNIX_EPOCH + Duration::from_secs(days.checked_sub(719_468)? * DAY + seconds);
    (utc(time)? == text).then_some(time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_and_read_back() {
        for (seconds, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_399, "2000-02-28T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (951_868_800, "2000-03-01T00:00:00Z"),
            (1_798_196_584, "2026-12-25T11:03:04Z"),
            (1_798_761_599, "2026-12-31T23:59:59Z"),
            (1_798_761_600, "2027-01-01T00:00:00Z"),
            (253_402_300_799, "9999-12-31T23:59:59Z"),
        ] {
            let time = UNIX_EPOCH + Duration::from_secs(seconds);
            assert_eq!(utc(time).as_deref(), Some(text));
            assert_eq!(read_utc(text), Some(time));
        }
        assert_eq!(utc(UNIX_EPOCH - Duration::from_secs(1)), None);
        assert_eq!(utc(UNIX_EPOCH + Duration::from_secs(253_402_300_800)), None);
        for text in [
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-00-01T00:00:00Z",
            "2026-12-00T00:00:00Z",
            "2026-12-25T24:00:00Z",
            "2026-12-25T11:03:60Z",
            "2026-12-25T11:03:04",
            "2026-12-25 11:03:04Z",
            "2026-12-25T11:03:04+0",
            "+026-12-25T11:03:04Z",
            "1969-12-31T23:59:59Z",
            "",
        ] {
            assert_eq!(read_utc(text), None, "{text}");
        }
    }

    #[test]
    fn a_note_reads_back_in_its_own_form_only() {
        let digest = "0a".repeat(32);
        let saved = Origin::Macro { record: "macro/flip".into(), version: 3 };
        let script = |document: Option<&str>| Origin::Script {
            document: document.map(Into::into),
            source: Some(digest.clone()),
        };
        let way = TableWay {
            named: "wanted".into(),
            orbit: 33,
            position: 7_914,
            node: 100,
            entry: digest.clone(),
            table: digest.clone(),
        };
        let around = |from| Origin::Way { ways: vec![way.clone()], from };
        assert_eq!(around(Some(Some(Box::new(script(Some("a.6cs")))))).part(1, 9).document(), Some("a.6cs"));
        let origins = [
            Origin::Turn,
            Origin::Typed,
            saved.clone(),
            script(None),
            script(Some("a.6cs")),
            super::script(&Value::Null, None),
            Origin::Repair,
            Origin::Import,
            Origin::Scramble(Scramble { generator: "g".into(), length: 9, seed: 4 }),
            Origin::Scramble(Scramble { generator: "c600-jumble-scramble-10000-1".into(), length: 9, seed: 4 }),
            saved.clone().part(0, 9),
            around(None),
            around(Some(None)),
            around(Some(Some(Box::new(saved.clone())))),
            around(Some(Some(Box::new(script(Some("a.6cs")))))).part(1, 9),
            Origin::Workspace,
        ];
        for origin in origins.into_iter().map(Some).chain([None]) {
            let note = Note { order: 12, utc: "2026-12-25T11:03:04Z".into(), origin };
            let line = note.line(&digest).unwrap();
            assert_eq!(Note::read(line.trim_end().as_bytes()), Some((digest.clone(), note)));
        }
        let form = |origin: &str| {
            format!(r#"{{"digest":"{digest}","order":12,"origin":{origin},"utc":"2026-12-25T11:03:04Z","v":1}}"#)
        };
        let macro_form = r#"{"kind":"macro","record":"macro/flip","version":3}"#;
        let scramble = r#"{"generator":"g","kind":"scramble","length":9,"seed":4}"#;
        let part = format!(r#"{{"first":2,"from":{macro_form},"kind":"part","of":9}}"#);
        let table = format!(
            r#"{{"entry":"{digest}","for":"wanted","node":100,"orbit":33,"position":7914,"table":"{digest}"}}"#
        );
        let from = |from: &str| format!(r#"{{"from":{from},"kind":"way","ways":[{table}]}}"#);
        let named = Note { order: 12, utc: "2026-12-25T11:03:04Z".into(), origin: Some(around(Some(None))) };
        assert_eq!(named.line(&digest).unwrap(), form(&from("null")) + "\n");
        let note = Note { order: 12, utc: "2026-12-25T11:03:04Z".into(), origin: Some(saved.clone().part(2, 9)) };
        assert_eq!(note.line(&digest).unwrap(), form(&part) + "\n");
        let long = Note {
            origin: Some(Origin::Macro { record: "macro/".to_owned() + &"x".repeat(4_096), version: 1 }),
            ..note
        };
        assert_eq!(long.line(&digest), None);
        assert_eq!(Note::read(long.to_json(&digest).canonical().as_bytes()), None);
        let read = |text: String| Note::read(text.as_bytes());
        assert!(read(form(macro_form)).is_some() && read(form(scramble)).is_some());
        for bad in [
            form(r#"{"kind":"guess"}"#),
            form(r#"{"kind":"turn","record":"macro/flip"}"#),
            form(r#"{"kind":"macro","record":"flip","version":3}"#),
            form(r#"{"document":null,"kind":"script","source":"12"}"#),
            form(r#"{"document":null,"kind":"script"}"#),
            form(&format!(r#"{{"first":9,"from":{macro_form},"kind":"part","of":9}}"#)),
            form(&format!(r#"{{"first":1,"from":{part},"kind":"part","of":3}}"#)),
            form(&format!(r#"{{"first":1,"from":{scramble},"kind":"part","of":9}}"#)),
            form(&from(&part)),
            form(&from(&from(macro_form))),
            form(&from(r#"{"kind":"turn"}"#)),
            form(r#"{"kind":"way","ways":[]}"#),
            form(r#"{"kind":"way"}"#),
            form(&from(macro_form).replace("wanted", "best")),
            form(&from(macro_form).replace(r#""node":100,"#, "")),
            form(&from(macro_form).replace(r#""node":100"#, r#""node":-1"#)),
            form(&from(macro_form).replace(r#""node":100"#, r#""best":1,"node":100"#)),
            form(r#""turn""#),
            form("null").replace(r#""v":1"#, r#""v":2"#),
            form("null").replace("2026", "0026"),
            form("null").replace(&digest, "0A"),
            form("null").replace(r#""v":1"#, r#""v":1,"w":1"#),
            form("null").replace(r#""origin":null,"#, ""),
            form("null") + " ",
            String::new(),
        ] {
            assert_eq!(read(bad.clone()), None, "{bad}");
        }
        // A part of a part is a part of the whole word, and the whole word is no part.
        assert_eq!(saved.clone().part(5, 9).part(2, 5), saved.clone().part(2, 9));
        assert_eq!(saved.clone().part(9, 9), saved);
    }

    #[test]
    fn only_the_newest_proposed_words_are_remembered() {
        let maker =
            |block: &str, document: Option<&str>| Maker { block: block.into(), document: document.map(Into::into) };
        let mut proposed = Proposed::default();
        assert!(!(0..PROPOSED).any(|word| proposed.add(word.to_string(), None)), "no maker is new");
        // Proposed again, so it is the newest, with its new maker.
        assert!(proposed.add("0".into(), Some(Arc::new(maker("block", Some("a.6cs"))))));
        proposed.add("one more".into(), None);
        assert_eq!(proposed.get("0"), Some(Some(&maker("block", Some("a.6cs")))));
        assert_eq!((proposed.get("one more"), proposed.get("none")), (Some(None), None));
        assert_eq!((proposed.words.len(), proposed.turns.len()), (PROPOSED, PROPOSED));
        let known = |word: &str| proposed.get(word).is_some();
        assert!(known("0") && !known("1") && known("2") && known("one more"));
        // What is not known this time does not take away what is.
        assert!(!proposed.add("0".into(), None));
        assert!(!proposed.add("0".into(), Some(Arc::new(maker("block", None)))));
        assert_eq!(proposed.get("0"), Some(Some(&maker("block", Some("a.6cs")))));
        assert!(proposed.add("0".into(), Some(Arc::new(maker("other", None)))));
        assert_eq!(proposed.get("0"), Some(Some(&maker("other", None))));
    }

    #[test]
    fn a_line_of_handed_out_words_reads_back_in_its_own_form_only() {
        let word = |n: usize| format!("{n:064x}");
        let block = r#"{"producer":{"kind":"program"}}"#.to_owned() + "\n";
        let maker = Maker { block: block.clone(), document: Some("a.6cs".into()) };
        let words = vec![word(1), word(2)];
        let line = maker.line(words.iter().map(String::as_str)).unwrap();
        assert!(line.starts_with('\n') && line.ends_with('\n'));
        let line = line.trim_matches('\n').to_owned();
        assert_eq!(Maker::read(line.as_bytes()), Some((maker.clone(), words)));
        for bad in [
            line.replace(r#""v":1"#, r#""v":2"#),
            line.replace(&word(1), "a word"),
            line.replace(r#""a.6cs""#, "7"),
            line.replace(r#""v":1"#, r#""v":1,"w":1"#),
            line.replace(r#"{\"producer"#, r#" {\"producer"#),
            line[..line.len() - 1].to_owned(),
            line.clone() + " ",
            String::new(),
        ] {
            assert_eq!(Maker::read(bad.as_bytes()), None, "{bad}");
        }
        // The whole list is written in the order of its words, a line for each run of one maker, and the newest stay.
        let mut proposed = Proposed::default();
        let other = Arc::new(Maker { document: None, ..maker.clone() });
        for (n, maker) in [(1, &Arc::new(maker)), (2, &other), (3, &other)] {
            proposed.add(word(n), Some(maker.clone()));
        }
        proposed.add(word(4), Some(Arc::new(Maker { block: "{}\n".into(), document: None })));
        proposed.add(word(5), None);
        let read = |lines: String| -> Vec<Vec<String>> {
            lines.split('\n').filter_map(|line| Maker::read(line.as_bytes())).map(|(_, words)| words).collect()
        };
        let all = proposed.lines(HANDED_BYTES);
        assert_eq!(read(all.clone()), [vec![word(1)], vec![word(2), word(3)]]);
        assert_eq!(read(proposed.lines(all.len() - 1)), [vec![word(2), word(3)]]);
    }

    #[test]
    fn a_whole_saved_macro_is_its_record_and_a_mix_is_the_solvers_own_word() {
        let saved = |name: &str, letters: &[i64]| {
            let kept = Macro {
                name: name.into(),
                alphabet: Alphabet::Full,
                identity: IdentityBlock::full("model"),
                letters: letters.to_vec(),
                length: letters.len() as u64,
                literal: crate::macros::literal_digest(Alphabet::Full, letters),
                start: String::new(),
                source: Value::Null,
                keys: Alphabet::Full.contracts(),
            };
            let value = RecordValue { payload: kept.to_payload(), provenance: String::new() };
            (macro_record(name), WorkspaceRecord { version: 3, value: Some(value) })
        };
        let mut records = BTreeMap::from([saved("a", &[4, 5, 6]), saved("b", &[7])]);
        let list = RecordValue { payload: Value::Array(vec![Value::Int(8)]), provenance: String::new() };
        records.insert("words/mine".into(), WorkspaceRecord { version: 1, value: Some(list) });
        let origin = |source: Value, letters: &[i64], names: &[&str]| {
            let reads = names.iter().map(|name| RecordRead::of(name, records.get(*name))).collect();
            saved_origin(&ResolvedDraft { source, letters: letters.to_vec(), reads }, &records)
        };
        let phases = ["solving/draft/prepare", "solving/draft/core", "solving/draft/cleanup"];
        let whole = Some(Origin::Macro { record: "macro/a".into(), version: 3 });
        let named = json::object([("record", Value::String("macro/a".into()))]);
        assert_eq!(origin(named.clone(), &[4, 5, 6], &["macro/a"]), whole);
        assert_eq!(origin(named, &[4, 5], &["macro/a"]), None);
        let draft = |letters: &[i64], names: &[&str]| origin(solving::draft_ref(), letters, &[names, &phases].concat());
        assert_eq!(draft(&[4, 5, 6], &["macro/a"]), whole);
        for (letters, names) in [
            (&[1, 4, 5, 6][..], &["macro/a"][..]),
            (&[-6, -5, -4], &["macro/a"]),
            (&[4, 5, 6, 7], &["macro/a", "macro/b"]),
            (&[1], &[]),
        ] {
            assert_eq!(draft(letters, names), Some(Origin::Typed));
        }
        assert_eq!(draft(&[8], &["words/mine"]), None);
        assert_eq!(draft(&[8, 7], &["words/mine", "macro/b"]), None);
    }
}
