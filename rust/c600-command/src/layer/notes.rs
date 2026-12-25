//! The time and the origin of each durable action (P4, part 2; the ruling of 25 December 2026; draft).
//!
//! The journal's records are frozen and hold neither, so they stand in notes beside it: one [`Note`] per durable
//! action, handed to the store ([`Store::note`]) once the action is durable and adopted. A note decides nothing. An
//! action whose note is missing, cut, foreign or doubled is an action whose time and origin are not known, and a note
//! that could not be written changes no answer: the layer counts it, and the history page says so once.

use std::time::{SystemTime, UNIX_EPOCH};

use c600_jumble::q5::Mat4;

use super::*;
use crate::documents::LOG_IMPORT_ROW;

/// The version of a note's form.
const VERSION: i64 = 1;
/// The longest line of a note, its end not counted. A longer one is no note.
pub const NOTE_BYTES: usize = 4_096;
const DAY: u64 = 86_400;
/// How many proposed words are remembered ([`Proposed`]).
const PROPOSED: usize = 4_096;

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
    /// A script's result, by its document's name, if the host knows one, and the SHA-256 of its source, as the word's
    /// provenance block names it ([`script`]). `None` for what neither says.
    Script {
        document: Option<String>,
        source: Option<String>,
    },
    /// A row of the repair list at the cap that the solver named.
    Repair,
    Import,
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

    pub fn to_json(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        let (kind, fields) = match self {
            Origin::Turn => ("turn", vec![]),
            Origin::Typed => ("typed", vec![]),
            Origin::Macro { record, version } => {
                ("macro", vec![("record", text(record)), ("version", Value::Int(*version as i64))])
            }
            Origin::Script { document, source } => {
                let known = |value: &Option<String>| value.as_deref().map_or(Value::Null, text);
                ("script", vec![("document", known(document)), ("source", known(source))])
            }
            Origin::Repair => ("repair", vec![]),
            Origin::Import => ("import", vec![]),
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
            "typed" => Origin::Typed,
            "macro" => {
                let record = value.get("record")?.as_str().filter(|name| name.starts_with(MACRO_PREFIX))?;
                Origin::Macro { record: record.to_owned(), version: nat("version")? }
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
            "part" => Origin::Part {
                first: nat("first")?,
                of: nat("of").filter(|of| nat("first").is_some_and(|first| first < *of))?,
                from: match Origin::from_json(value.get("from")?)? {
                    Origin::Part { .. } => return None,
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

/// The words that this opening of the session handed out and that the solver is not known to have entered, by their
/// literal digests ([`Preview::literal`]), the oldest first, each with the provenance block that it was made with, where
/// the layer knows one. A draft does not say where its letters come from, so a word equal to one of these is not known to
/// be typed, and it keeps the block of the word that was handed out last.
#[derive(Default)]
pub(super) struct Proposed(VecDeque<(String, Option<String>)>);

impl Proposed {
    fn add(&mut self, word: String, block: Option<String>) {
        self.0.retain(|(known, _)| *known != word);
        self.0.push_back((word, block));
        if self.0.len() > PROPOSED {
            self.0.pop_front();
        }
    }

    /// The block of `word`, if it has one, for a word that was handed out.
    fn get(&self, word: &str) -> Option<Option<&str>> {
        self.0.iter().find(|(known, _)| known == word).map(|(_, block)| block.as_deref())
    }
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

    /// Gives the note to the store once its action is durable and adopted. The answer changes nothing but the count.
    pub(super) fn write_note(&mut self) {
        match self.ledger.noting.take().filter(|note| self.store.note(note)) {
            Some(note) => {
                self.ledger.notes.insert(note.order, note);
            }
            None => self.ledger.unnoted += 1,
        }
    }

    /// The origin of entry `order`: what its note says, or that it is a script's where the note is missing or knows none
    /// and the block of the entry's journal record, which is the authority on who made the word, names a program.
    pub(super) fn origin_at(&self, order: u64) -> Option<Origin> {
        let noted = self.ledger.notes.get(&order).and_then(|note| note.origin.clone());
        noted.or_else(|| self.block_origin(self.ledger.block(order)?).filter(|o| matches!(o, Origin::Script { .. })))
    }

    /// Remembers the word of an inline draft that the layer hands out, with the block that it was made with
    /// ([`Proposed`]).
    pub(super) fn propose(&mut self, draft: &Value, block: Option<String>) {
        if let Some(letters) = draft.get("letters").and_then(Value::as_array) {
            if let Ok((word, _)) = self.menu_word(letters) {
                self.ledger.proposed.add(c600_jumble::levels::word_digest(&word), block);
            }
            return;
        }
        let recipe = draft.get("recipe").and_then(|recipe| self.kernel.recipe(recipe).ok());
        if let Some(letters) = recipe.and_then(|recipe| self.kernel.letters(&recipe).ok()) {
            let letters: Vec<i64> = letters.into_iter().map(i64::from).collect();
            self.ledger.proposed.add(crate::macros::literal_digest(Alphabet::Full, &letters), block);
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

    /// The origin of an inline word of `letters` turns with the literal digest `literal`, and its block where the layer
    /// knows one: a run's, or the solver's one turn or typed word. A word that the layer handed out itself ([`Proposed`])
    /// is what its block says, and never typed. A run's recipe names no program: its word comes with a block only
    /// through [`CommandLayer::finish_run`].
    pub(super) fn inline_origin(
        &self,
        caller: &Caller,
        literal: &str,
        letters: usize,
    ) -> (Option<Origin>, Option<String>) {
        if matches!(caller, Caller::Runtime { .. }) {
            return (Some(script(&Value::Null, None)), None);
        }
        match self.ledger.proposed.get(literal) {
            Some(block) => {
                let origin = block.and_then(|block| self.block_origin(block)).filter(|o| *o != Origin::Typed);
                (origin, block.map(str::to_owned))
            }
            None => (Some(if letters == 1 { Origin::Turn } else { Origin::Typed }), None),
        }
    }

    /// The origin of a word that a draft took from records, as far as they say it. A word that a run chose is a script's,
    /// of the program that made it if the records name one.
    pub(super) fn record_origin(&self, caller: &Caller, resolved: &ResolvedDraft) -> Option<Origin> {
        if matches!(caller, Caller::Runtime { .. }) {
            return Some(script(&self.source_of(Some(resolved)).unwrap_or(Value::Null), None));
        }
        let origin = saved_origin(resolved, &self.records).or_else(|| self.kept_origin(resolved))?;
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
    fn block_origin(&self, block: &str) -> Option<Origin> {
        let read = json::parse(block.as_bytes()).ok()?;
        let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
        let picked = read.get("pick").is_some_and(|pick| *pick != Value::Null);
        let made = || self.block_source(block).map(|(label, _)| script(&label, None));
        match text(read.get("producer").and_then(|producer| producer.get("kind"))).as_deref() {
            Some("import") => Some(Origin::Import),
            Some("program") => Some(made().unwrap_or_else(|| script(&Value::Null, None))),
            _ if picked && made().is_some() => made(),
            Some("manual") if !picked && text(read.get("author")).as_deref() == Some("own") => Some(Origin::Typed),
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
        let (Some(twists), Some((_, list))) = (&self.twists, &self.repairs) else { return false };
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

fn sha256(text: &str) -> bool {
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
fn read_utc(text: &str) -> Option<SystemTime> {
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
        let origins = [
            Origin::Turn,
            Origin::Typed,
            saved.clone(),
            script(None),
            script(Some("a.6cs")),
            super::script(&Value::Null, None),
            Origin::Repair,
            Origin::Import,
            saved.clone().part(0, 9),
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
        let part = format!(r#"{{"first":2,"from":{macro_form},"kind":"part","of":9}}"#);
        let note = Note { order: 12, utc: "2026-12-25T11:03:04Z".into(), origin: Some(saved.clone().part(2, 9)) };
        assert_eq!(note.line(&digest).unwrap(), form(&part) + "\n");
        let long = Note {
            origin: Some(Origin::Macro { record: "macro/".to_owned() + &"x".repeat(4_096), version: 1 }),
            ..note
        };
        assert_eq!(long.line(&digest), None);
        assert_eq!(Note::read(long.to_json(&digest).canonical().as_bytes()), None);
        let read = |text: String| Note::read(text.as_bytes());
        assert!(read(form(macro_form)).is_some());
        for bad in [
            form(r#"{"kind":"guess"}"#),
            form(r#"{"kind":"turn","record":"macro/flip"}"#),
            form(r#"{"kind":"macro","record":"flip","version":3}"#),
            form(r#"{"document":null,"kind":"script","source":"12"}"#),
            form(r#"{"document":null,"kind":"script"}"#),
            form(&format!(r#"{{"first":9,"from":{macro_form},"kind":"part","of":9}}"#)),
            form(&format!(r#"{{"first":1,"from":{part},"kind":"part","of":3}}"#)),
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
        let mut proposed = Proposed::default();
        (0..PROPOSED).for_each(|word| proposed.add(word.to_string(), None));
        proposed.add("0".into(), Some("block".into())); // Proposed again, so it is the newest, with its new block.
        proposed.add("one more".into(), None);
        assert_eq!((proposed.get("0"), proposed.get("one more")), (Some(Some("block")), Some(None)));
        assert_eq!(proposed.0.len(), PROPOSED);
        let known = |word: &str| proposed.get(word).is_some();
        assert!(known("0") && !known("1") && known("2") && known("one more"));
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
