//! K2 P4-04 (draft): the solver's macros at work. [`CommandLayer::macro_library`] lists them, `macro.select` marks
//! one, and `macro.add` puts one into a phase of the draft ([`super::solving`]). Nothing here ranks or proposes a
//! macro, and neither the selection nor a save previews or runs anything.
//!
//! - A macro is named by a [`MacroRevisionRef`], its record and the record's version. Only the current version is
//!   taken; another one is `KN5:stale.revision_changed`, so the newest never stands in for the one the solver saw.
//! - The selection is view state: it writes nothing, no undo reaches it and a reopen has none.
//! - The draft keeps the macro's version and digest, not its letters. They are read again at each preview, from a macro
//!   of the same content.
//! - A macro's block (BND.23, BND.24, BND.32) is what the host's reader admits it by. An inline word and a phase of
//!   typed turns take the host's own block of a word the solver wrote. A phase that is one kept word keeps that word's
//!   block. Any other phase takes the host's block with the block of each kept word in it as a part. A replay has no
//!   reader, so [`own_parts`] reads the block's form there, and admission reads the rest at each preview.
//! - Letters that spell a word that a run handed out ([`CommandLayer::run_handed_out`]) count as that kept word, in an
//!   inline word and in a phase. The journal does not hold the list of those words, so a replay takes any block of
//!   FP.17's form for letters alone, and any parts beside the kept words': both only name more makers than it can see.
//! - Before this package an inline macro's block was the plain text [`MACRO_PROVENANCE`], which no reader admits. Such
//!   a macro stays readable: its text says that the solver's own inline word was saved, which is what the host's own
//!   block says, so the reader is asked about that block.

use std::ops::Bound;

use super::macro_notes::MacroNote;
use super::setups::TableWay;
use super::sockets::Socket;
use super::*;
use crate::macros::MENU_ITEMS;

/// H-08's row that marks a macro of the library.
pub const MACRO_SELECT_ROW: &str = "macro.select";
/// H-08's row that appends a macro or a word to a phase of the draft.
pub const MACRO_ADD_ROW: &str = "macro.add";
/// H-08's row that puts one macro in the place of everything that a phase of the draft holds.
pub const MACRO_REPLACE_ROW: &str = "macro.replace";

/// The most turns of a page of one macro ([`CommandLayer::macro_word`]).
pub const WORD_LIMIT: usize = 1_000;

/// H-08's `MacroRevisionRef`, `{"record": "macro/<name>", "version": n}`: one version of one macro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroRevisionRef {
    pub record: String,
    pub version: u64,
}

impl MacroRevisionRef {
    pub fn to_json(&self) -> Value {
        json::object([("record", Value::String(self.record.clone())), ("version", Value::Int(self.version as i64))])
    }

    /// Reads [`MacroRevisionRef::to_json`]'s form strictly.
    pub fn from_json(value: &Value) -> Option<MacroRevisionRef> {
        let (record, version) = forms::record_ref(value, MACRO_PREFIX)?;
        Some(MacroRevisionRef { record: record.to_owned(), version })
    }
}

/// A macro as the window lists it: the reference the rows take, what the record says of the word, and whether the draft
/// takes it. A record that cannot be read or used is listed too, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryMacro {
    pub reference: MacroRevisionRef,
    /// The name that the record has.
    pub name: String,
    /// `None` for a record that gives no macro.
    pub word: Option<LibraryWord>,
    /// What `macro.add` answers for this macro now, whatever the draft holds; `None` when the draft takes it.
    pub refusal: Option<Error>,
    pub import: Option<Import>,
    /// Where the word came from, including the optional `import` for the host ([`CommandLayer::library_origin`]); null for a
    /// record that gives no macro.
    pub origin: Value,
    /// When the version that stands was saved, as `2026-12-25T12:03:04Z`; `None` where no note says it.
    pub saved: Option<String>,
    /// The ways of the program's table in the word.
    pub ways: Vec<TableWay>,
    pub note: MacroNote,
    /// The places where the solver joins it to others, in the solver's order.
    pub sockets: Vec<Socket>,
}

/// What a macro's record says of its word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryWord {
    pub alphabet: Alphabet,
    /// The number of literal letters.
    pub length: u64,
    /// The digest of the literal letters ([`crate::macros::literal_digest`]).
    pub literal: String,
    pub letters: Vec<i64>,
    /// Whether these are turns of the retained puzzle in this session's own model, so that its kernel can apply them.
    pub applies: bool,
}

/// A word to save as a macro: its letters, its source and its provenance block.
pub(super) struct SavedWord {
    pub letters: Vec<i64>,
    pub source: Value,
    pub provenance: String,
}

/// Whether `block` is canonical text of FP.17's nine fields.
fn block_form(block: &str) -> Option<Value> {
    let read = crate::store::block_reads(block).then(|| json::parse(block.as_bytes()).ok()).flatten()?;
    read.as_object().is_some_and(|fields| fields.len() == 9 && fields.contains_key("block")).then_some(read)
}

/// The content digests of the parts of the host's block of a word the solver wrote (BND.23, BND.24): a manual word of the
/// solver's own, with no pick and nothing declassified. `None` for another block. The contract it names is the reader's to
/// judge at admission.
fn own_parts(block: &str) -> Option<Vec<String>> {
    let read = block_form(block)?;
    let text = |s: &str| Value::String(s.to_owned());
    let expected = [
        ("author", text("own")),
        ("declassified", Value::Array(Vec::new())),
        ("depends", json::object([("read_state", text("no"))])),
        ("legacy", Value::Null),
        ("pick", Value::Null),
        ("producer", json::object([("kind", text("manual"))])),
        ("profile", text("none")),
    ];
    let content = |part: &Value| {
        let sha256 = part.get("sha256")?.as_str()?.to_owned();
        let form = json::object([("role", text("content")), ("sha256", Value::String(sha256.clone()))]);
        (*part == form).then_some(sha256)
    };
    let parts = read.get("parts")?.as_array()?.iter().map(content).collect::<Option<_>>()?;
    expected.iter().all(|(key, value)| read.get(key) == Some(value)).then_some(parts)
}

/// Whether `block` is the host's block of a word the solver wrote whose parts have the blocks `parts`, in order.
pub(super) fn own_block(block: &str, parts: &[String]) -> bool {
    own_parts(block).is_some_and(|held| held.iter().eq(&digests(parts)))
}

/// Whether `block` is of a word that somebody else than the solver had a part in.
pub(super) fn others(block: &str) -> bool {
    block != MACRO_PROVENANCE && !own_block(block, &[])
}

/// Whether it lists the blocks `parts`, among others. Their order says nothing here: letters that the solver entered may
/// name the block of a later part first, and the replay does not know whose letters they were.
fn own_block_over(block: &str, parts: &[String]) -> bool {
    own_parts(block).is_some_and(|held| digests(parts).iter().all(|part| held.contains(part)))
}

fn digests(blocks: &[String]) -> Vec<String> {
    blocks.iter().map(|block| sha256_hex(block.as_bytes())).collect()
}

/// Whether `block` is one that a macro of letters has: the host's own block, the text from before it, or the block of the
/// word that the letters spell.
fn inline_block(block: &str) -> bool {
    block == MACRO_PROVENANCE || block_form(block).is_some()
}

/// Whether `block` is the one that a save gives a word made of the kept words with `blocks`: the word's own for one of them
/// as it stands (`single`), and the host's block over them otherwise. With letters that the solver entered (`typed`) it
/// may name more, since the replay does not know the words that were handed out.
pub(super) fn as_written(block: &str, blocks: &[String], single: bool, typed: bool) -> bool {
    match blocks {
        [] => inline_block(block),
        [one] if single => one == block,
        blocks if typed => own_block_over(block, blocks),
        blocks => own_block(block, blocks),
    }
}

/// The macro's `source` with the ways of the program's table that its word has, if it has any.
pub(super) fn with_ways(mut source: Value, ways: &[TableWay]) -> Value {
    if let (Value::Object(fields), false) = (&mut source, ways.is_empty()) {
        fields.insert("ways".to_owned(), Value::Array(ways.iter().map(TableWay::to_json).collect()));
    }
    source
}

/// One turn of [`CommandLayer::macro_word`].
fn turn_json(read: &Macro, letter: i64) -> Result<Value, Error> {
    let told = match read.alphabet {
        Alphabet::Full => c600_names::turns(&[letter as i32]),
        Alphabet::Menu => {
            let digest = |of: &Option<String>| of.clone().unwrap_or_default();
            let at = (letter as usize / MENU_ITEMS, letter as usize % MENU_ITEMS);
            c600_names::menu_turns(&digest(&read.identity.menu_id), &digest(&read.identity.menu_order), &[at])
        }
    };
    let refused = |_| Error::new(code::NAMED_OBJECT_INVALID, "the macro has a turn that this puzzle does not have");
    let told = told.map_err(refused)?.remove(0);
    Ok(json::object([
        ("letter", Value::Int(letter)),
        ("cell", Value::Int(told.cell() as i64)),
        ("turn", Value::String(told.cycles())),
    ]))
}

pub(super) fn read_macro(value: &RecordValue) -> Result<Macro, Error> {
    Macro::read(&value.payload).map_err(|why| Error::new(code::NAMED_OBJECT_INVALID, why))
}

/// Whether the turns of `read` are those of the puzzle of `kernel`, so that it can play them.
pub(super) fn of_this_puzzle(read: &Macro, kernel: &Kernel) -> Result<(), Error> {
    if read.alphabet != Alphabet::Full {
        let detail = format!("`{}` is a word of the twist menu, which plays with Jumble on", read.name);
        return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, detail));
    }
    if read.identity != kernel.identity() {
        let detail = format!("`{}` belongs to another model", read.name);
        return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
    }
    Ok(())
}

impl<S: Store> CommandLayer<S> {
    /// Every macro of the library in name order: those of the other puzzle and those that cannot be used included.
    pub fn macro_library(&self) -> Vec<LibraryMacro> {
        self.macro_library_after(None).collect()
    }

    /// The macros after the record `after`, or all of them, each read when it is taken, so that a host lists a long library
    /// in pages.
    pub fn macro_library_after<'a>(&'a self, after: Option<&str>) -> impl Iterator<Item = LibraryMacro> + 'a {
        let from = Bound::Excluded(after.unwrap_or(MACRO_PREFIX));
        let records = self.records.range::<str, _>((from, Bound::Unbounded)).map(|(name, _)| name);
        records.take_while(|name| name.starts_with(MACRO_PREFIX)).filter_map(|name| self.library_macro(name))
    }

    /// Where the word of the macro `value` came from, as [`LibraryMacro::origin`] tells it, also for a version that is no
    /// longer the one that stands; `None` for a record that gives no macro. A version alone does not say whether it came along
    /// into a practice copy, so `history` is here also what is `solve_history` there.
    pub fn macro_origin(&self, value: &RecordValue) -> Option<Value> {
        let read = read_macro(value).ok()?;
        let import = if value.provenance == MACRO_PROVENANCE { None } else { self.block_import(&value.provenance) };
        Some(Import::mark(self.library_origin(&read, &value.provenance, false), import))
    }

    fn library_macro(&self, record: &str) -> Option<LibraryMacro> {
        let held = self.records.get(record)?;
        let value = held.value.as_ref()?;
        let read = read_macro(value);
        let taken = read.as_ref().map_err(Error::clone).and_then(|read| self.takes_macro(read, value, true));
        let import = if value.provenance == MACRO_PROVENANCE { None } else { self.block_import(&value.provenance) };
        let by = self.origins.get(record);
        let was = by.and_then(|by| by.was.as_ref());
        let origin =
            read.as_ref().map_or(Value::Null, |read| self.library_origin(read, &value.provenance, was.is_some()));
        Some(LibraryMacro {
            reference: MacroRevisionRef { record: record.to_owned(), version: held.version },
            name: record.strip_prefix(MACRO_PREFIX)?.to_owned(),
            // Turning Jumble off helps only a macro that nothing else keeps out.
            refusal: taken.and_then(|()| self.retained_mode()).err(),
            import,
            origin: Import::mark(origin, import),
            saved: match was {
                Some(was) => was.saved.clone(),
                None => by.and_then(|by| self.ledger.notes.get(&by.order)).map(|note| note.utc.clone()),
            },
            ways: read.as_ref().map(Macro::ways).unwrap_or_default(),
            note: self.macro_note(record),
            sockets: self.macro_sockets(record),
            word: read.ok().map(|read| LibraryWord {
                applies: read.alphabet == Alphabet::Full && read.identity == self.kernel.identity(),
                alphabet: read.alphabet,
                length: read.length,
                literal: read.literal,
                letters: read.letters,
            }),
        })
    }

    /// Where the macro `read` with `block` came from. `kind` is `program` or `imported` for a word that a program made or
    /// that came from a file, whichever way it was saved, and otherwise how it was saved: `typed`, from a `phase` of the
    /// draft, from the `history`, `recorded`, from another `kept` record, or as a `variant` of a macro. `phase` and
    /// `entries` say which. `label` is OV-5's label ([`CommandLayer::block_source`]) when a program had a part in the word.
    /// A variant has a member more, whatever its kind: `variant`, `{"record", "version", "transform"}`. In a practice copy the
    /// entries of a macro that came along (`brought`) are those of its solve, so its kind is `solve_history`.
    fn library_origin(&self, read: &Macro, block: &str, brought: bool) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        let stored = read.stored().map(|(record, _)| record);
        let (phase, entries) = (stored.and_then(solving::phase_named), read.source.get("history"));
        let variant = super::variants::Variant::read(&read.source);
        let own = !others(block);
        let kind = match (self.block_origin(block).filter(|_| !own), stored) {
            (Some(notes::Origin::Script { .. }), _) => "program",
            (Some(notes::Origin::Import), _) => "imported",
            _ if entries.is_some() && brought => "solve_history",
            _ if entries.is_some() => "history",
            _ if phase.is_some() => "phase",
            _ if variant.is_some() => "variant",
            (_, Some(record)) if record.starts_with(crate::recording::DRAFT_PREFIX) => "recorded",
            (_, Some(_)) => "kept",
            (_, None) => "typed",
        };
        let label = if own { None } else { self.block_source(block).map(|(label, _)| label) };
        let mut told = vec![
            ("kind", text(kind)),
            ("phase", phase.map_or(Value::Null, text)),
            ("entries", entries.cloned().unwrap_or(Value::Null)),
            ("label", label.unwrap_or(Value::Null)),
        ];
        told.extend(variant.map(|variant| ("variant", variant.told())));
        Value::Object(told.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
    }

    /// A page of the turns of one macro: `{"macro", "after", "limit"}` asks for up to `limit` of them, 1 to [`WORD_LIMIT`],
    /// after the first `after`. The answer is `{"macro", "alphabet", "length", "literal", "turns", "next"}`. A turn is
    /// `{"letter", "cell", "turn"}`: the letter of the record, the cell that it turns and the turn as it is written
    /// beside a cell. Each letter is told alone, also where two of them make one turn together. `next` is the `after` of
    /// the next page, or null. Another version than the macro's own is refused, so no page is of other letters.
    ///
    /// A word that is not only the solver's own is remembered with its block, as one that a run handed out is
    /// ([`CommandLayer::run_handed_out`]), so that letters taken from here stay what they are, also after a reopen.
    pub fn macro_word(&mut self, request: &Value) -> Result<Value, Error> {
        let form =
            || Error::new(code::ARGUMENT_FORM, "a page of a macro takes the macro, a limit and a turn to go on after");
        let fields = request.as_object().filter(|fields| fields.len() == 3).ok_or_else(form)?;
        let whole = |name: &str| fields.get(name).and_then(Value::as_i64).and_then(|n| usize::try_from(n).ok());
        let limit = whole("limit").filter(|limit| (1..=WORD_LIMIT).contains(limit)).ok_or_else(form)?;
        let pin = self.macro_pin(fields.get("macro").ok_or_else(form)?)?;
        let value = self.record(&pin.record).expect("the pin found it");
        let (read, block) = (read_macro(value)?, value.provenance.clone());
        let after = whole("after").filter(|&after| after < read.letters.len().max(1)).ok_or_else(form)?;
        let end = read.letters.len().min(after + limit);
        let turns =
            read.letters[after..end].iter().map(|&letter| turn_json(&read, letter)).collect::<Result<_, _>>()?;
        let next = if end < read.letters.len() { Value::Int(end as i64) } else { Value::Null };
        let page = json::object([
            ("macro", MacroRevisionRef { record: pin.record, version: pin.version }.to_json()),
            ("alphabet", Value::String(read.alphabet.name().to_owned())),
            ("length", Value::Int(read.length as i64)),
            ("literal", Value::String(read.literal.clone())),
            ("turns", Value::Array(turns)),
            ("next", next),
        ]);
        if read.alphabet == Alphabet::Full && others(&block) {
            self.keep_handed_out(vec![read.literal], notes::Maker { block, document: None, import: None });
        }
        Ok(page)
    }

    /// The macro `macro.select` marked, as the library lists it now. A macro that changed or went since then is
    /// refused with `KN5:stale.revision_changed`.
    pub fn selected_macro(&self) -> Option<Result<LibraryMacro, Error>> {
        let pin = self.selected.as_ref()?;
        let same = RecordRead::of(&pin.record, self.records.get(&pin.record)).digest == pin.digest;
        let found = self.library_macro(&pin.record).filter(|_| same);
        Some(found.ok_or_else(|| self.changed(&pin.record)))
    }

    /// The refusal of a record that no longer holds what its reference pinned.
    pub(super) fn changed(&self, record: &str) -> Error {
        let what = match record.strip_prefix(MACRO_PREFIX) {
            Some(name) => format!("the macro `{name}`"),
            None => format!("the record `{record}`"),
        };
        let how = if self.record(record).is_some() { "changed" } else { "is gone" };
        Error::new(code::REVISION_CHANGED, format!("{what} {how} since it was chosen"))
    }

    /// The pin of the macro that `reference` names, at its current version only.
    pub(super) fn macro_pin(&self, reference: &Value) -> Result<RecordRead, Error> {
        let Some(reference) = MacroRevisionRef::from_json(reference) else {
            let detail = "a macro is named as `{\"record\": \"macro/<name>\", \"version\": n}`";
            return Err(Error::new(code::ARGUMENT_FORM, detail));
        };
        self.macro_at(&reference)?;
        Ok(RecordRead::of(&reference.record, self.records.get(&reference.record)))
    }

    /// The value of the macro that `reference` names, at its current version only.
    pub(super) fn macro_at(&self, reference: &MacroRevisionRef) -> Result<&Arc<RecordValue>, Error> {
        let MacroRevisionRef { record, version } = reference;
        let held = self.records.get(record).and_then(|held| Some((held.version, held.value.as_ref()?)));
        let Some((stands, value)) = held else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, format!("no macro is saved as `{record}`")));
        };
        if stands != *version {
            let detail = format!("`{record}` is at version {stands}, not {version}");
            return Err(Error::new(code::REVISION_CHANGED, detail));
        }
        Ok(value)
    }

    /// `macro.select {macro}`: marks a macro of either puzzle. The answer is `accepted`, as a view row's is.
    pub(super) fn select_macro(&mut self, reference: &Value) -> Result<(Option<u64>, Status), Error> {
        self.selected = Some(self.macro_pin(reference)?);
        Ok((None, Status::Accepted))
    }

    /// The turns of the macro in `value` for the draft, which is a word of the retained puzzle's own turns. With
    /// `admit`, the host's reader must admit the macro as it must a kept record's word (KN5.26).
    pub(super) fn macro_turns(&self, value: &RecordValue, admit: bool) -> Result<Vec<i64>, Error> {
        let read = read_macro(value)?;
        self.takes_macro(&read, value, admit)?;
        Ok(read.letters)
    }

    /// The draft `{"macro": reference}` of `operation.preview`: the turns of the macro at the version that `reference`
    /// names, admitted as `macro.add` admits them, and bound to that version. Only the solver looks at a macro, as only the
    /// solver adds one.
    pub(super) fn resolve_macro(
        &self,
        caller: &Caller,
        draft: &Value,
        reference: &Value,
    ) -> Result<(Recipe, ResolvedDraft), Error> {
        if matches!(caller, Caller::Runtime { .. }) {
            return Err(Error::new(code::NOT_GRANTED, "only the solver previews a macro"));
        }
        let pin = self.macro_pin(reference)?;
        let letters = self.macro_turns(self.record(&pin.record).expect("the pin found it"), true)?;
        let turns: Vec<i32> = letters.iter().map(|&letter| letter as i32).collect();
        Ok((self.recipe_of(&turns)?, ResolvedDraft { source: draft.clone(), letters, reads: vec![pin] }))
    }

    /// Whether the draft takes the macro `read` of the record `value`, as [`CommandLayer::macro_turns`] says.
    fn takes_macro(&self, read: &Macro, value: &RecordValue, admit: bool) -> Result<(), Error> {
        of_this_puzzle(read, &self.kernel)?;
        if admit {
            self.admit_macro(value)?;
        }
        Ok(())
    }

    /// Whether the word of the macro in `value` may become a preview of this solve: the host's reader must admit its block
    /// and every part of it, at any depth, as it must a kept record's word (KN5.26, BND.84). No turn is read. A host that
    /// hands out other turns made from a macro's own asks this first, since turns that come back are taken as typed.
    pub fn admit_macro(&self, value: &RecordValue) -> Result<(), Error> {
        if self.profile != Profile::Solving {
            return Ok(());
        }
        let unread = || Error::new(code::NOT_GRANTED, "a macro needs the host's provenance reader (KN5.26)");
        let reader = self.provenance.as_ref().ok_or_else(unread)?;
        let block = match value.provenance == MACRO_PROVENANCE {
            true => reader.assemble("draft", None, &[])?,
            false => value.provenance.clone(),
        };
        reader.admit_kept(block.as_bytes(), &self.blocks)
    }

    /// Whose parts a word with `block` has, as a sentence for a text that is made from the word (BND.32), and `None` for a
    /// word that the solver alone wrote. It names each program with its author, says when a part came from a file, and
    /// names the block.
    pub fn makers(&self, block: &str) -> Option<String> {
        if !others(block) {
            return None;
        }
        let of = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).unwrap_or("unknown").to_owned();
        let tools = self.block_source(block).map(|(_, tools)| tools).unwrap_or_default();
        let mut makers: Vec<String> = Vec::new();
        for tool in &tools {
            let program = tool.get("program").unwrap_or(&Value::Null);
            let (entry, module, author) = (of(program, "entry"), of(program, "module"), of(tool, "author"));
            makers.push(format!("the program `{entry}` of the module {module}, author `{author}`"));
        }
        makers.extend(self.block_import(block).map(|_| "a file that was brought in".to_owned()));
        if makers.is_empty() {
            makers.push("words that were kept before".to_owned());
        }
        Some(format!("It has parts of {} (block {}).", makers.join("; "), sha256_hex(block.as_bytes())))
    }

    /// Puts `value` into the record `name` with no action and no check, as a damaged session would hold it: no journal that
    /// opens gives one. A test hook, in the same builds as [`CommandLayer::hold_commit_lane`].
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn fault_replace_record(&mut self, name: &str, value: RecordValue) {
        let version = self.records.get(name).map_or(0, |held| held.version) + 1;
        self.records.insert(name.to_owned(), WorkspaceRecord { version, value: Some(Arc::new(value)) });
    }

    /// The block of an inline macro: the host's own, or [`MACRO_PROVENANCE`] while the host gives none.
    pub(super) fn inline_macro_block(&self) -> String {
        let block = self.provenance.as_ref().and_then(|reader| reader.assemble("draft", None, &[]).ok());
        block.filter(|block| own_block(block, &[])).unwrap_or_else(|| MACRO_PROVENANCE.to_owned())
    }

    /// The blocks of the kept words in `records`, each once and in order. The draft's own records are no words, and a
    /// macro with the old text adds no block: it is the solver's own inline word.
    pub(super) fn kept_blocks<'a>(&self, records: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut blocks: Vec<String> = Vec::new();
        for name in records.filter(|name| !solving::reserved(name)) {
            let Some(block) = self.record(name).map(|value| &value.provenance) else { continue };
            let inline = name.starts_with(MACRO_PREFIX) && block == MACRO_PROVENANCE;
            if !inline && !blocks.contains(block) {
                blocks.push(block.clone());
            }
        }
        blocks
    }

    /// The block a recorded commit of `resolved` keeps with its word (EV4.10): none for the solver's own turns, the
    /// block of the one kept word, or the host's block over several. A block the host does not give is empty text,
    /// which no reader admits.
    pub(super) fn word_block(&self, resolved: &ResolvedDraft) -> Option<String> {
        self.joined(&self.kept_blocks(resolved.reads.iter().map(|read| &*read.record)))
    }

    /// The one block of a word made of words with `blocks`.
    pub(super) fn joined(&self, blocks: &[String]) -> Option<String> {
        match blocks {
            [] => None,
            [one] => Some(one.clone()),
            several => {
                let joined = self.provenance.as_ref().and_then(|r| r.assemble("draft", None, several).ok());
                Some(joined.unwrap_or_default())
            }
        }
    }

    /// The word of the draft's phase record `name` as a macro of its turns. It is refused as a preview of the phase
    /// is, and an empty phase holds no word. Of a row whose beginning was committed it is what is left
    /// ([`CommandLayer::phase_as_record`]), and the macro's source pins just that.
    pub(super) fn phase_macro(&self, name: &str) -> Result<SavedWord, Error> {
        let empty = || Error::new(code::NAMED_OBJECT_INVALID, "the phase holds no turns to save");
        let value = self.phase_as_record(name).ok_or_else(empty)?;
        let (letters, blocks, single) = self.drafted_word(name)?;
        if letters.is_empty() {
            return Err(empty());
        }
        let provenance = self.block_over(&letters, &blocks, single)?;
        let source = crate::macros::stored_source(name, &value.digest());
        let ways = self.ways_in(solving::parts(&value).unwrap_or_default());
        Ok(SavedWord { letters, source: with_ways(source, &ways), provenance })
    }

    /// The word of the entries of the history that `bounds` names ([`CommandLayer::entries_word`]) as a macro of their
    /// turns. The ways of the table are those that the entries' notes name and that still stand in the word.
    pub(super) fn entries_macro(&self, bounds: &Value) -> Result<SavedWord, Error> {
        let run = self.entries_word(bounds)?;
        let mut ways = Vec::new();
        for order in run.orders {
            let mut origin = self.origin_at(order);
            if let Some(notes::Origin::Part { from, .. }) = origin {
                origin = Some(*from);
            }
            let Some(notes::Origin::Way { ways: named, .. }) = origin else { continue };
            for way in named {
                if !ways.contains(&way) && self.way_stands(&way, &run.letters) {
                    ways.push(way);
                }
            }
        }
        let provenance = self.block_over(&run.letters, &run.blocks, run.single)?;
        let source = json::object([("history", bounds.clone())]);
        Ok(SavedWord { letters: run.letters, source: with_ways(source, &ways), provenance })
    }

    /// Whether the table has `way` as it says, and its letters stand in `letters`, forwards or undone.
    fn way_stands(&self, way: &TableWay, letters: &[i64]) -> bool {
        self.table_word(way).is_some_and(|word| {
            let undone = solving::undone(&word);
            let stands = |word: &[i64]| !word.is_empty() && letters.windows(word.len()).any(|turns| turns == word);
            stands(&word) || stands(&undone)
        })
    }

    /// The block of a word that the solver made of words with `blocks`, or that is one of them (`single`).
    pub(super) fn block_over(&self, letters: &[i64], blocks: &[String], single: bool) -> Result<String, Error> {
        Ok(match blocks {
            [] => self.made_again(letters).unwrap_or_else(|| self.inline_macro_block()),
            [block] if single => block.clone(),
            blocks => {
                let unread = || Error::new(code::ROW_NOT_BUILT, "the macro's block needs the host's provenance reader");
                let block = self.provenance.as_ref().ok_or_else(unread)?.assemble("draft", None, blocks)?;
                if !own_block(&block, blocks) {
                    let detail = "the host's block does not list the words that the macro is made of";
                    return Err(Error::new(code::PROVENANCE_INCOMPATIBLE, detail));
                }
                block
            }
        })
    }

    /// The block of the word `letters` when somebody else than the solver had a part in it and the solver enters it again: a
    /// word that was handed out, or that of a macro in the library, which also the next opening knows. A block of another
    /// form is not taken over, since a replay would refuse the macro with it ([`inline_block`]).
    pub(super) fn made_again(&self, letters: &[i64]) -> Option<String> {
        if let Some(maker) = self.handed_out(letters) {
            return Some(maker.block.clone());
        }
        let literal = crate::macros::literal_digest(Alphabet::Full, letters);
        let same = |value: &RecordValue| {
            let block = &value.provenance;
            value.payload.get("literal").and_then(Value::as_str) == Some(&literal)
                && block_form(block).is_some()
                && !own_block(block, &[])
                && read_macro(value).is_ok_and(|read| read.alphabet == Alphabet::Full && read.letters == letters)
                && self.provenance.as_ref().is_none_or(|reader| reader.check(block.as_bytes()).is_ok())
        };
        let mut library = self.records.range(MACRO_PREFIX.to_owned()..);
        let value = library.by_ref().take_while(|(name, _)| name.starts_with(MACRO_PREFIX));
        value
            .filter_map(|(_, held)| held.value.as_ref())
            .find(|value| same(value))
            .map(|value| value.provenance.clone())
    }

    /// Whether `macro.save` writes `read` with `block` while the records stand as they do: the rule a replay checks
    /// (BND.32; B7). An inline word has an inline block; a stored word and a phase are the source's as it stands.
    pub(super) fn macro_as_saved(&self, read: &Macro, block: &str) -> bool {
        if let Some(bounds) = read.source.get("history") {
            return self.entries_as_saved(read, block, bounds);
        }
        let Some((record, digest)) = read.stored() else {
            let marked = ["ways", super::variants::TRANSFORM].iter().any(|mark| read.source.get(mark).is_some());
            return inline_block(block) && !marked;
        };
        // The record as it is, also since a beginning of the draft was committed: an older build saved that.
        let rest = || self.phase_as_record(record).filter(|_| solving::phase(record));
        let pinned = |held: &Cow<'_, RecordValue>| held.digest() == digest;
        let held = self.record(record).map(Cow::Borrowed).filter(pinned).or_else(|| rest().filter(pinned));
        let Some(held) = held else { return false };
        let ways = solving::parts(&held).filter(|_| solving::phase(record)).unwrap_or_default();
        if read.alphabet != Alphabet::Full || read.ways() != self.ways_in(ways) {
            return false;
        }
        if !solving::phase(record) {
            return held.provenance == block && held.operation().as_ref() == Some(&read.letters);
        }
        let Ok((letters, blocks, single)) = self.phase_word(&held) else { return false };
        as_written(block, &blocks, single, solving::has_letters(&held))
            && !letters.is_empty()
            && letters == read.letters
    }

    /// [`CommandLayer::macro_as_saved`] of a macro of entries: their turns, a block over theirs, and only ways of the table
    /// that stand in the word. Which ways the entries had is in their notes, and no journal can say that one is missing.
    fn entries_as_saved(&self, read: &Macro, block: &str, bounds: &Value) -> bool {
        let Ok(run) = self.entries_word(bounds) else { return false };
        let ways = read.ways();
        let source = with_ways(json::object([("history", bounds.clone())]), &ways);
        read.alphabet == Alphabet::Full
            && read.letters == run.letters
            && read.source == source
            && ways.iter().all(|way| self.way_stands(way, &run.letters))
            && as_written(block, &run.blocks, run.single, false)
    }

    pub(super) fn macro_library_snapshot(&self, check: u64) -> crate::documents::MacroSnap {
        let (mut rows, mut existing) = (Vec::new(), BTreeMap::new());
        for (n, r) in &self.records {
            if n.starts_with(MACRO_PREFIX) || n.starts_with(super::macro_notes::NOTE_PREFIX) {
                let d = r.value.as_ref().map_or(Value::Null, |v| Value::String(v.digest()));
                let v = Value::Int(r.version as i64);
                rows.push(json::object([("d", d), ("n", Value::String(n.clone())), ("v", v)]));
            }
            if let (Some(short), Some(v)) = (n.strip_prefix(MACRO_PREFIX), &r.value) {
                let w = Macro::read(&v.payload).ok().map(|m| (m.alphabet, m.identity, m.literal));
                existing.insert(short.to_owned(), w);
            }
        }
        let menu = self.twists.as_ref().map(|t| crate::documents::MenuCheck(t.context.clone(), t.menu.clone()));
        crate::documents::MacroSnap {
            check: format!("{}:{check}", self.revision.epoch),
            solve: self.completion.solve,
            menu,
            library: digest(&Value::Array(rows)),
            existing,
        }
    }

    pub(super) fn macro_export(&self, macros: &Value, dest: &str) -> Result<crate::documents::MacroExport, Error> {
        let form = |m: &str| Error::new(code::ARGUMENT_FORM, m);
        dest.ends_with(crate::documents::MACRO_SET_SUFFIX).then_some(()).ok_or_else(|| form("need `.c600macros`"))?;
        let list = macros.as_array().filter(|l| !l.is_empty()).ok_or_else(|| form("empty"))?;
        let (mut seen, mut entries, mut parts) = (BTreeSet::new(), Vec::with_capacity(list.len()), BTreeMap::new());
        for item in list {
            let pin = self.macro_pin(item)?;
            seen.insert(pin.record.clone()).then_some(()).ok_or_else(|| form("duplicate"))?;
            let val = self.record(&pin.record).expect("checked");
            let prov = if val.provenance == MACRO_PROVENANCE {
                let r = self.provenance.as_ref().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "needs reader"))?;
                r.assemble("draft", None, &[])?
            } else {
                self.provenance.as_ref().map_or(Ok(()), |r| r.check(val.provenance.as_bytes()))?;
                val.provenance.clone()
            };
            parts.extend(self.parts_of(&[&prov]));
            entries.push((read_macro(val)?, self.macro_note(&pin.record), prov));
        }
        entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        Ok((self.kernel.identity(), entries, parts))
    }
}
