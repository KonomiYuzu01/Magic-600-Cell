//! Which version of a recording stood when something was written. A name is no version, since the solver may record
//! again under it, so everything here leads to the digest of one recording. Where the journal does not say which one a
//! word came from, that one row says `unsaid` and the replay goes on.
use super::*;
use input::{Frame, Input};
use std::collections::{BTreeMap, BTreeSet};

const UNSAID: &str = "unsaid";

/// The recording that stands under a name, and the literal digest of the word that a conversion of it gives.
struct Held {
    recording: String,
    literal: String,
}

/// Every name stands here as its digest: the solver typed it.
#[derive(Default)]
pub(crate) struct Versions {
    held: BTreeMap<String, Held>,
    /// The last playback of each name, and the recording that it plays.
    plays: BTreeMap<String, (String, String)>,
    /// What each action saved or played from a recording: its version, and the literal digest of the word.
    saved: BTreeMap<u64, (String, String)>,
    /// The literal digests of the words that conversions saved.
    words: BTreeSet<String>,
}

impl Versions {
    /// A recording or the state of a playback, which stand outside the order of the actions. It is read whole, with
    /// the object that it names, and held against the actions before it; it moves nothing. Gives its row, made from
    /// `row`.
    pub fn auxiliary(
        &mut self,
        frame: &Frame,
        input: &Input,
        index: &mut Index,
        kernel: &Kernel,
        genesis: &Value,
        actions: u64,
    ) -> Result<(&'static str, [(&'static str, Value); 2])> {
        let (name, value) = (sha256_hex(string(&frame.value, "id")?.as_bytes()), field(&frame.value, "value")?);
        let kind = match string(&frame.value, "kind")? {
            "c600-recording-draft" => "recording",
            "c600-playback-draft" => "playback",
            _ => return Err(missing("an auxiliary record of a kind that the judge does not know")),
        };
        input.inspect(frame)?;
        if kind == "playback" {
            // It plays what stood when it began. A later state of the same playback may follow a newer recording.
            let (play, plays) = (sha256_hex(string(value, "playback")?.as_bytes()), string(value, "recording")?);
            let begun = self.plays.get(&name).filter(|last| last.0 == play).map(|last| &last.1);
            if begun.or(self.held.get(&name).map(|held| &held.recording)).is_none_or(|stood| stood != plays) {
                return Err(missing("a playback of another recording than the one that stood when it began"));
            }
            self.plays.insert(name, (play, plays.into()));
            return Ok((kind, [("recording", text(plays)), ("replaces", Value::Null)]));
        }
        let digest = string(value, "object")?;
        let recording = input.object(digest)?;
        let own = |k| Ok::<_, Failure>(field(&recording, k)? == field(genesis, k)?);
        ensure(own("session")? && own("identity")?, "a recording of another solve")?;
        let mut words: BTreeMap<u64, (Vec<i32>, bool)> = BTreeMap::new();
        for step in field(&recording, "steps")?.as_array().ok_or_else(|| bad("recording steps"))? {
            if field(step, "action")? == &Value::Null {
                continue;
            }
            let order = nat(step, "action")?;
            ensure(order > 0 && order <= actions, "a recording of an action that does not stand before it")?;
            let (tx, word) = (index.action(order)?, field(step, "word")?);
            let same = ["row", "command", "request"].iter().all(|k| step.get(k) == tx.get(k));
            let typed = word.get("recipe").is_some() && field(&tx, "recipe")? != &Value::Null;
            let turns = if typed { letters(kernel, &tx)? } else { Vec::new() };
            let fits = same && (!typed || letters(kernel, word)? == turns);
            ensure(fits, "a recording of an action that the journal holds otherwise")?;
            match string(&tx, "kind")? {
                kind @ ("undo" | "redo") => {
                    if let Some(word) = words.get_mut(&nat(&tx, "target")?) {
                        word.1 = kind == "redo";
                    }
                }
                _ => drop(words.insert(order, (turns, true))),
            }
        }
        let whole: Vec<i32> = words.into_values().filter(|word| word.1).flat_map(|word| word.0).collect();
        let held = Held { recording: digest.into(), literal: labels_hash(&whole) };
        let before = self.held.insert(name, held).map(|held| held.recording).filter(|before| before != digest);
        Ok((kind, [("recording", text(digest)), ("replaces", before.map_or(Value::Null, |before| text(&before)))]))
    }

    /// The recording that an action comes from: its digest, `unsaid`, or null when nothing leads to one.
    pub fn action(&mut self, input: &Input, index: &mut Index, tx: &Value, origin: &Value) -> Result<Value> {
        let (order, literal) = (nat(tx, "order")?, string(tx, "literal")?);
        // A macro with a way of the table in it, or around it, is still that macro.
        let beside = origin.get("from").filter(|from| from.get("kind") == Some(&text("macro")));
        let origin = beside.filter(|_| origin.get("kind") == Some(&text("way"))).unwrap_or(origin);
        let from = match (string(tx, "row")?, string(tx, "kind")?, string(origin, "kind")?) {
            ("recording.convert", "record", _) => Some(self.converted(input, tx)?),
            ("macro.save", "record", _) => self.stored(input, index, tx)?,
            (_, "commit", "turn") => None,
            (_, "commit", "macro") => {
                let at = index.write(string(origin, "record")?, nat(origin, "version")?)?;
                let saved = at.filter(|&at| at < order).and_then(|at| self.saved.get(&at));
                saved.map(|(version, word)| (if word == literal { version } else { UNSAID }.into(), literal.into()))
            }
            (_, "commit", _) if self.words.contains(literal) => Some((UNSAID.into(), literal.into())),
            _ => None,
        };
        let row = from.as_ref().map_or(Value::Null, |(version, _)| text(version));
        self.saved.extend(from.map(|from| (order, from)));
        Ok(row)
    }

    /// A conversion takes what stands under the name. Its source also gives the digest, and its draft the word.
    fn converted(&mut self, input: &Input, tx: &Value) -> Result<(String, String)> {
        let write = field(tx, "record")?;
        let (name, content) = (string(write, "name")?, input.object(string(field(write, "value")?, "object")?)?);
        let source = name.strip_prefix("source/recording/");
        let name = source.or(name.strip_prefix("draft/recording/")).ok_or_else(|| bad("the record of a conversion"))?;
        let held = self.held.get(&sha256_hex(name.as_bytes()));
        let held = held.ok_or_else(|| bad("a conversion of a recording that does not stand before it"))?;
        let payload = field(&content, "payload")?;
        let fits = if source.is_some() {
            let given = string(field(payload, "source")?, "recording")? == held.recording;
            ensure(given, "a conversion of another recording than the one that stands before it")?;
            true
        } else {
            word(field(field(field(payload, "worksheet")?, "phases")?, "macro")?)? == held.literal
        };
        self.words.insert(held.literal.clone());
        Ok((if fits { &held.recording } else { UNSAID }.into(), held.literal.clone()))
    }

    /// A macro of a stored word pins the record and the digest of its value, and one of an entry of the history names it:
    /// it is of what that entry is of, and a run of more entries is of none. One of a word that was handed over has only
    /// its letters.
    fn stored(&self, input: &Input, index: &mut Index, tx: &Value) -> Result<Option<(String, String)>> {
        let content = input.object(string(field(field(tx, "record")?, "value")?, "object")?)?;
        let (payload, order) = (field(&content, "payload")?, nat(tx, "order")?);
        let (source, literal) = (field(payload, "source")?, word(field(payload, "letters")?)?);
        let of = |at: u64, pinned: bool| {
            let saved = self.saved.get(&at);
            saved.map(|(from, word)| (if pinned && *word == literal { from } else { UNSAID }.into(), literal.clone()))
        };
        if let Some(run) = source.get("history") {
            let (first, last) = (nat(run, "first")?, nat(run, "last")?);
            return Ok(of(first, true).filter(|_| first == last));
        }
        if let (Some(record), Some(pin)) = (source.get("record"), source.get("digest")) {
            let Some(at) = index.standing(record.as_str().unwrap_or_default(), order)? else { return Ok(None) };
            let write = index.action(at)?;
            let value = history::writes(&write).find(|write| write.get("name") == Some(record));
            let pinned = value.and_then(|write| write.get("value")?.get("object")) == Some(pin);
            return Ok(of(at, pinned));
        }
        Ok(self.words.contains(&literal).then(|| (UNSAID.into(), literal)))
    }
}

/// The literal digest of a list of letters.
fn word(letters: &Value) -> Result<String> {
    let list = letters.as_array().ok_or_else(|| bad("letters"))?;
    let letters = list.iter().map(|n| n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| bad("letters")));
    Ok(labels_hash(&letters.collect::<Result<Vec<_>>>()?))
}
