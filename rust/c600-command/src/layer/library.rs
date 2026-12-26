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

use super::*;

/// H-08's row that marks a macro of the library.
pub const MACRO_SELECT_ROW: &str = "macro.select";
/// H-08's row that appends a macro or a word to a phase of the draft.
pub const MACRO_ADD_ROW: &str = "macro.add";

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
        let fields = value.as_object().filter(|fields| fields.len() == 2)?;
        let record = fields.get("record")?.as_str()?;
        let version = u64::try_from(fields.get("version")?.as_i64()?).ok().filter(|&version| version > 0)?;
        let named = record.strip_prefix(MACRO_PREFIX).is_some_and(|name| !name.is_empty());
        named.then(|| MacroRevisionRef { record: record.to_owned(), version })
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
}

/// What a macro's record says of its word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryWord {
    pub alphabet: Alphabet,
    /// The number of literal letters.
    pub length: u64,
    /// The digest of the literal letters ([`crate::macros::literal_digest`]).
    pub literal: String,
}

/// A word to save as a macro: its letters, its source and its provenance block.
pub(super) struct SavedWord {
    pub letters: Vec<i64>,
    pub source: Value,
    pub provenance: String,
}

/// Whether `block` is canonical text of FP.17's nine fields.
fn block_form(block: &str) -> Option<Value> {
    let read = json::parse(block.as_bytes()).ok()?;
    let nine = read.as_object().is_some_and(|fields| fields.len() == 9 && fields.contains_key("block"));
    (nine && read.canonical() + "\n" == block).then_some(read)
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

fn read_macro(value: &RecordValue) -> Result<Macro, Error> {
    Macro::read(&value.payload).map_err(|why| Error::new(code::NAMED_OBJECT_INVALID, why))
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

    fn library_macro(&self, record: &str) -> Option<LibraryMacro> {
        let held = self.records.get(record)?;
        let value = held.value.as_ref()?;
        let read = read_macro(value);
        let taken = read.as_ref().map_err(Error::clone).and_then(|read| self.takes_macro(read, value, true));
        Some(LibraryMacro {
            reference: MacroRevisionRef { record: record.to_owned(), version: held.version },
            name: record.strip_prefix(MACRO_PREFIX)?.to_owned(),
            word: read.ok().map(|read| LibraryWord {
                alphabet: read.alphabet,
                length: read.length,
                literal: read.literal,
            }),
            // Turning Jumble off helps only a macro that nothing else keeps out.
            refusal: taken.and_then(|()| self.retained_mode()).err(),
        })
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
        let Some(MacroRevisionRef { record, version }) = MacroRevisionRef::from_json(reference) else {
            let detail = "a macro is named as `{\"record\": \"macro/<name>\", \"version\": n}`";
            return Err(Error::new(code::ARGUMENT_FORM, detail));
        };
        let pin = RecordRead::of(&record, self.records.get(&record));
        if pin.digest.is_empty() {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, format!("no macro is saved as `{record}`")));
        }
        if pin.version != version {
            let detail = format!("`{record}` is at version {}, not {version}", pin.version);
            return Err(Error::new(code::REVISION_CHANGED, detail));
        }
        Ok(pin)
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

    /// Whether the draft takes the macro `read` of the record `value`, as [`CommandLayer::macro_turns`] says.
    fn takes_macro(&self, read: &Macro, value: &RecordValue, admit: bool) -> Result<(), Error> {
        if read.alphabet != Alphabet::Full {
            let detail = format!("`{}` is a word of the twist menu, which plays with Jumble on", read.name);
            return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, detail));
        }
        if read.identity != self.kernel.identity() {
            let detail = format!("`{}` belongs to another model", read.name);
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
        }
        if admit && self.profile == Profile::Solving {
            let unread = || Error::new(code::NOT_GRANTED, "a macro needs the host's provenance reader (KN5.26)");
            let reader = self.provenance.as_ref().ok_or_else(unread)?;
            let block = match value.provenance == MACRO_PROVENANCE {
                true => reader.assemble("draft", None, &[])?,
                false => value.provenance.clone(),
            };
            reader.admit_kept(block.as_bytes(), &self.blocks)?;
        }
        Ok(())
    }

    /// Puts `value` into the record `name` with no action and no check, as a damaged session would hold it: no journal that
    /// opens gives one. A test hook, in the same builds as [`CommandLayer::hold_commit_lane`].
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn fault_replace_record(&mut self, name: &str, value: RecordValue) {
        let version = self.records.get(name).map_or(0, |held| held.version) + 1;
        self.records.insert(name.to_owned(), WorkspaceRecord { version, value: Some(value) });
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
    /// is, and an empty phase holds no word.
    pub(super) fn phase_macro(&self, name: &str) -> Result<SavedWord, Error> {
        let empty = || Error::new(code::NAMED_OBJECT_INVALID, "the phase holds no turns to save");
        let value = self.record(name).ok_or_else(empty)?;
        let (letters, blocks, single) = self.phase_word(value, true)?;
        if letters.is_empty() {
            return Err(empty());
        }
        let provenance = match &blocks[..] {
            [] => self.inline_macro_block(),
            [block] if single => block.clone(),
            blocks => {
                let unread = || Error::new(code::ROW_NOT_BUILT, "the macro's block needs the host's provenance reader");
                let block = self.provenance.as_ref().ok_or_else(unread)?.assemble("draft", None, blocks)?;
                if !own_block(&block, blocks) {
                    let detail = "the host's block does not list the words of the phase";
                    return Err(Error::new(code::PROVENANCE_INCOMPATIBLE, detail));
                }
                block
            }
        };
        let mut source = crate::macros::stored_source(name, &value.digest());
        let ways = self.ways_in(solving::parts(value).unwrap_or_default());
        if let (Value::Object(fields), false) = (&mut source, ways.is_empty()) {
            fields.insert("ways".to_owned(), Value::Array(ways.iter().map(setups::TableWay::to_json).collect()));
        }
        Ok(SavedWord { letters, source, provenance })
    }

    /// Whether `macro.save` writes `read` with `block` while the records stand as they do: the rule a replay checks
    /// (BND.32; B7). An inline word has an inline block; a stored word and a phase are the source's as it stands.
    pub(super) fn macro_as_saved(&self, read: &Macro, block: &str) -> bool {
        let Some((record, digest)) = read.stored() else {
            return inline_block(block) && read.source.get("ways").is_none();
        };
        let Some(held) = self.record(record).filter(|held| held.digest() == digest) else { return false };
        let ways = solving::parts(held).filter(|_| solving::phase(record)).unwrap_or_default();
        if read.alphabet != Alphabet::Full || read.ways() != self.ways_in(ways) {
            return false;
        }
        if !solving::phase(record) {
            return held.provenance == block && held.operation().as_ref() == Some(&read.letters);
        }
        let Ok((letters, blocks, single)) = self.phase_word(held, false) else { return false };
        let as_written = match &blocks[..] {
            [] => inline_block(block),
            [one] if single => one == block,
            blocks if solving::has_letters(held) => own_block_over(block, blocks),
            blocks => own_block(block, blocks),
        };
        as_written && !letters.is_empty() && letters == read.letters
    }
}
