//! A block that is carried along by a word (W12.25; draft), and the page of a block that the window reads.
//!
//! `block.reference.set {block, reference}` puts every member of one of the solver's blocks ([`super::blocks`]) where the
//! word `reference` takes it: a piece that belonged at a place belongs now at the place to which the word carries what
//! stands there, turned as the word turns it. So a block that stood right before those turns stands right after them.
//!
//! - The solver gives the word, and nothing here proposes one. No sticker moves, and no lock: what an open layer names as a
//!   group is the block as it stands, and a block in a closed layer cannot be carried.
//! - `block` names the version of the block. A second press on the block that was shown would carry it twice.
//! - The word is kept in `block-reference/<block>` as a draft keeps a part, a macro by its pin and not by its turns. It is
//!   the last one alone, and only while the block is the one that it made: no list of changes, and no word from home.
//! - Both records are one act of the desk's history. A block that comes to stand right by it was joined by no turn.

use super::blocks::{write_of, Carried, BLOCKS};
use super::locks::BLOCK_PREFIX;
use super::marks::none;
use super::*;

/// H-08's row that carries a block along.
pub const SET: &str = "block.reference.set";
/// The one row that writes under [`PREFIX`] ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 1] = [SET];
/// The prefix of the records that keep the last word of each block.
pub const PREFIX: &str = "block-reference/";
/// The most members of a page of [`CommandLayer::solve_block`].
pub const PAGE: usize = 500;
/// The most turns of a word that a page tells.
const TURNS: usize = 1_000;

pub(crate) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// The block and the version that a `BlockRef` names, `{"record": "block/<name>", "version": n}`.
pub(crate) fn block_ref(value: &Value) -> Option<(&'static str, u64)> {
    let (record, version) = forms::record_ref(value, BLOCK_PREFIX)?;
    let name = record.strip_prefix(BLOCK_PREFIX)?;
    Some((BLOCKS.into_iter().find(|block| *block == name)?, version))
}

/// What the record of a word says: the digest of the block that it made, and the word.
fn read(held: &RecordValue) -> Option<(&str, &Value)> {
    let of = || Some((held.payload.get("block")?.as_str()?, held.payload.get("word")?));
    (held.provenance == SET).then(of)?
}

impl<S: Store> CommandLayer<S> {
    /// The two writes that carry `block` by the word of the part `word`, whose turns are `letters`.
    fn carried_by(&self, block: &str, word: &Value, letters: &[i64]) -> Result<Vec<RecordWrite>, Error> {
        let refuse = |why: String| none(code::NAMED_OBJECT_INVALID, why);
        let before = self.members_of(block);
        if before.is_empty() {
            return refuse(format!("The block {block} has no member yet."));
        }
        let effect = self.kernel.effect(&self.kernel.word(letters)?).map_err(kernel_error)?;
        let after = self.carry(block, &before, &Carried { from: effect.source(), to: effect.destination() });
        if after == before {
            return refuse(format!("The word leaves every member of the block {block} where it is."));
        }
        let made = write_of(SET, block, after);
        let payload = json::object([
            ("block", Value::String(digest(&made.value.as_ref().expect("a block").payload))),
            ("word", word.clone()),
        ]);
        let value = RecordValue { payload, provenance: SET.to_owned() };
        let mut writes = vec![made, RecordWrite { name: format!("{PREFIX}{block}"), value: Some(value) }];
        writes.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(writes)
    }

    /// The writes of the row with these arguments, or why it makes none.
    fn block_referred(&self, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        self.retained_mode()?;
        let named = args.get("block").and_then(block_ref).zip(args.get("reference"));
        let Some(((block, version), reference)) = named else {
            return none(code::ARGUMENT_FORM, "the reference of a block takes a version of the block, and a word");
        };
        if self.members_of(block).is_empty() {
            return none(code::NAMED_OBJECT_INVALID, format!("The block {block} has no member yet."));
        }
        if self.records.get(&format!("{BLOCK_PREFIX}{block}")).map(|held| held.version) != Some(version) {
            return none(code::REVISION_GONE, format!("The block {block} has changed since."));
        }
        let word = self.added_part(reference)?;
        let letters = self.parts_word(std::slice::from_ref(&word), true)?.0;
        let writes = self.carried_by(block, &word, &letters)?;
        self.free(&writes.iter().map(|write| write.name.clone()).collect())?;
        Ok(writes)
    }

    /// The gate of the row: that of the other tools without Jumble, and a block with a member.
    pub(super) fn block_reference_gate(&self) -> Result<(), Error> {
        self.retained_mode()?;
        match BLOCKS.iter().any(|block| !self.members_of(block).is_empty()) {
            true => Ok(()),
            false => none(code::NAMED_OBJECT_INVALID, "No block has a member yet."),
        }
    }

    /// The check of the row's arguments, for its availability.
    pub(super) fn check_block_reference(&self, id: &str, args: &Value) -> Result<(), Error> {
        if row(id) {
            self.block_referred(args)?;
        }
        Ok(())
    }

    /// Carries out the row as one action of the desk's history.
    pub(super) fn write_block_reference(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        let writes = self.block_referred(&invocation.args)?;
        self.write_kept(Meta::of(caller, invocation, request), writes, None)
    }

    /// Whether a stored action under the row, or one that keeps a word of a block, is one that the solver's press made where
    /// the journal has it: the block is carried again by the word that it names. A step of a history brings back what it
    /// changed, and is judged with it.
    pub(super) fn replay_block_reference(&self, stored: &Transaction) -> Result<(), String> {
        let steps = matches!(stored.kind, TransactionKind::Undo | TransactionKind::Redo);
        let keeps =
            |write: &RecordWrite| write.name.starts_with(PREFIX) && write.value.as_ref().and_then(read).is_some();
        if steps || !(row(&stored.row) || stored.record.iter().chain(&stored.records).any(keeps)) {
            return Ok(());
        }
        let again = || {
            let write = stored.records.iter().find(|write| keeps(write)).filter(|_| row(&stored.row))?;
            let block = BLOCKS.into_iter().find(|block| write.name.strip_prefix(PREFIX) == Some(block))?;
            let (_, word) = read(write.value.as_ref()?)?;
            let letters = self.parts_word(std::slice::from_ref(word), false).ok()?.0;
            self.retained_mode().ok()?;
            self.carried_by(block, word, &letters).ok()
        };
        match again().is_some_and(|writes| self.is_kept(stored, &writes)) {
            true => Ok(()),
            false => Err(format!("a block by `{}` that no press of the solver makes", stored.row)),
        }
    }

    /// The word by which the block became what it is, as a page tells it: `{"letters", "turns"}` for one that the solver
    /// typed, with null for letters that are too many, and `{"record", "version", "digest"}` for a macro or a kept word,
    /// whose turns only its own page tells. That one is named as it stands now. Where the record was written anew with
    /// anything else, or is gone, nothing is: the version of then is nowhere to be found.
    fn last_word(&self, block: &str, made: &str) -> Value {
        let word = self.record(&format!("{PREFIX}{block}")).and_then(|held| read(held)).filter(|(of, _)| *of == made);
        match word.map(|(_, word)| (word, word.get("letters").and_then(Value::as_array))) {
            None => Value::Null,
            Some((word, None)) => {
                let name = word.get("record").and_then(Value::as_str).unwrap_or_default();
                let now = RecordRead::of(name, self.records.get(name));
                let same = !now.digest.is_empty() && word.get("digest").and_then(Value::as_str) == Some(&now.digest);
                if same {
                    now.to_json()
                } else {
                    Value::Null
                }
            }
            Some((word, Some(letters))) => json::object([
                (
                    "letters",
                    if letters.len() <= TURNS { word.get("letters").cloned() } else { None }.unwrap_or(Value::Null),
                ),
                ("turns", Value::Int(letters.len() as i64)),
            ]),
        }
    }

    /// A page of one of the solver's blocks, for the window: `{"read", "block", "limit", "after", "at"}` with the name of the
    /// block gives `{"block", "count", "right", "reference", "members", "next"}`.
    ///
    /// - `block` is the reference that `block.reference.set` takes, null while no record of the block is there.
    /// - A member is `{"place", "piece", "mode", "at", "right"}`: where the piece belongs, where it stands now (null while
    ///   that is not known, as with Jumble on), and whether it stands right. `right` of the page is that of all of them.
    /// - They come in the order of the block, by the numbers of their places, which says nothing else: no member is before
    ///   another for what it needs. `after` is a place, of a member or not, with the reading it is of.
    pub fn solve_block(&self, asked: &Value) -> Result<Value, Error> {
        let form = || {
            let detail = "a page of a block takes `current` or `home`, a limit, a place to go on after and a reading";
            Error::new(code::ARGUMENT_FORM, detail)
        };
        let fields = asked.as_object().filter(|fields| fields.len() == 4 + usize::from(fields.contains_key("read")));
        let of = |name: &str| fields.and_then(|fields| fields.get(name)).ok_or_else(form);
        let name = of("block")?.as_str();
        let name = BLOCKS.into_iter().find(|block| Some(*block) == name).ok_or_else(form)?;
        let limit = of("limit")?.as_i64().and_then(|limit| usize::try_from(limit).ok());
        let limit = limit.filter(|limit| (1..=PAGE).contains(limit)).ok_or_else(form)?;
        let after = match (of("after")?, of("at")?) {
            (Value::Null, Value::Null) => None,
            (after, at) => {
                let after = blocks::position(after).ok_or_else(form)?;
                self.check_reading(at)?;
                Some(after)
            }
        };
        let (record, members) = (format!("{BLOCK_PREFIX}{name}"), self.members_of(name));
        let listed = self.records.get(&record).filter(|held| held.value.is_some());
        let mut rest = members.values().filter(|member| after.is_none_or(|after| member.place > after));
        let page: Vec<_> = rest.by_ref().take(limit).collect();
        let pieces: Vec<i64> = page.iter().map(|member| member.piece as i64).collect();
        let at = match self.jumbled {
            Some(_) => vec![None; page.len()],
            None => self.positions(&pieces)?.into_iter().map(|piece| piece.position).collect(),
        };
        let whole = |n: u64| Value::Int(n as i64);
        let told = page.iter().zip(at).map(|(member, at)| {
            json::object([
                ("place", whole(member.place)),
                ("piece", whole(member.piece)),
                ("mode", Value::String(member.mode.name().to_owned())),
                ("at", at.map_or(Value::Null, |at| whole(at as u64))),
                ("right", Value::Bool(self.stands_right(member))),
            ])
        });
        let members_told = Value::Array(told.collect());
        let made = listed.and_then(|held| Some(digest(&held.value.as_ref()?.payload))).unwrap_or_default();
        let next = page.last().filter(|_| rest.next().is_some()).map_or(Value::Null, |last| whole(last.place));
        let reference = listed.map(|held| [("record", Value::String(record)), ("version", whole(held.version))]);
        Ok(json::object([
            ("block", reference.map_or(Value::Null, json::object)),
            ("count", whole(members.len() as u64)),
            ("right", Value::Bool(!members.is_empty() && members.values().all(|member| self.stands_right(member)))),
            ("reference", self.last_word(name, &made)),
            ("members", members_told),
            ("next", next),
        ]))
    }
}
