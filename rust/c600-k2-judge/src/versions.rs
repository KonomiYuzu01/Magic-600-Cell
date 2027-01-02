//! Which version of a recording stood when something was written. A name is no version, since the solver may record
//! again under it, so everything here leads to the digest of one recording. Where the journal does not say which one a
//! word came from, that one row says `unsaid` and the replay goes on.
use super::*;
use input::{Frame, Input};
use lines::Lines;
use std::collections::{BTreeMap, BTreeSet};

const UNSAID: &str = "unsaid";
const MAX_DEPTH: usize = 64;
/// What the name of a marked stretch's record begins with, and the provenance of such a record.
const STRETCH: &str = "stretch/";
const STRETCH_PROVENANCE: &str = "recording.stretch";

/// What a row about a recording tells: its digest, the one that it replaces, its turns and how many stickers they move.
pub(crate) type Told = [(&'static str, Value); 4];

/// The number of the marked stretch whose record has this name.
fn numbered(name: &str) -> Option<u64> {
    let own = name.strip_prefix(STRETCH)?;
    own.parse().ok().filter(|n: &u64| n.to_string() == own)
}

/// Keep equality of macro references (including references in a worksheet) without echoing typed names.
fn private_name(name: &str) -> String {
    if name.starts_with("macro/") { format!("macro/{}",sha256_hex(name.as_bytes())) } else { name.to_owned() }
}

fn hide_names(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(hide_names),
        Value::Object(fields) => for (k,v) in fields {
            if k == "record" {
                if let Value::String(name) = v { *name = private_name(name); }
            } else { hide_names(v); }
        },
        _ => (),
    }
}

fn merge_mark(a: Option<&'static str>, b: Option<&'static str>) -> Option<&'static str> {
    match (a, b) {
        (Some("parts"), _) | (_, Some("parts")) => Some("parts"),
        (Some("whole"), _) | (_, Some("whole")) => Some("whole"),
        _ => None,
    }
}

/// The recording that stands under a name, and the literal digest of the word that a conversion of it gives.
struct Held {
    recording: String,
    literal: String,
}

/// A recording that is a stretch of the history between two marks. `called` is the digest of the solver's name for it, and
/// none where it has none or one that reads as the name of a record.
struct Marked {
    called: Option<String>,
    held: Held,
}

/// Every name stands here as its digest: the solver typed it.
#[derive(Default)]
pub(crate) struct Versions {
    phases: BTreeMap<String, Value>,
    /// Provenance blocks seen in the journal, by SHA-256, for walking `parts`.
    blocks: BTreeMap<String, String>,
    /// Content pins retain the mark across a rename, another phase or a recording.
    imports: BTreeSet<String>,
    imported_actions: BTreeSet<u64>,
    /// Whether an import can stand anywhere in the journal so far, by a mark, by its own row, or in what a practice copy brought along.
    foreign: bool,
    held: BTreeMap<String, Held>,
    /// The marked stretches by their numbers.
    marked: BTreeMap<u64, Marked>,
    /// The last playback of each name, and the recording that it plays.
    plays: BTreeMap<String, (String, String)>,
    /// What each action saved or played from a recording: its version, and the literal digest of the word.
    saved: BTreeMap<u64, (String, String)>,
    /// The literal digests of the words that conversions saved.
    words: BTreeSet<String>,
}

impl Versions {
    fn keep_block(&mut self, block: &str) {
        if block.starts_with('{') {
            self.blocks.insert(sha256_hex(block.as_bytes()), block.to_owned());
        }
    }

    /// Mirrors `Import::of` for one provenance block through its kept parts: `"whole"` if the root is an import,
    /// `"parts"` if any transitive part is an import or unreadable/missing, or `None` if free of imported material.
    fn block_import(&self, block: &str) -> Option<&'static str> {
        fn producer(v: &Value) -> Option<&str> {
            v.get("producer").and_then(|p| p.get("kind")).and_then(Value::as_str)
        }
        let parse = |s: &str| json::parse(s.as_bytes()).ok().filter(|v| v.as_object().is_some());
        let Some(root) = parse(block) else { return Some("parts") };
        match producer(&root) {
            Some("import") => return Some("whole"),
            Some("manual" | "program") => {}
            _ => return Some("parts"),
        }
        let mut seen = BTreeSet::new();
        let mut pending = vec![(root, 0usize)];
        while let Some((node, depth)) = pending.pop() {
            let Some(parts) = node.get("parts").and_then(Value::as_array) else { return Some("parts") };
            for part in parts {
                let Some(sha) = part.get("sha256").and_then(Value::as_str).filter(|s| digest(s)) else {
                    return Some("parts");
                };
                if !seen.insert(sha.to_owned()) { continue }
                let Some(val) = self.blocks.get(sha).filter(|b| sha256_hex(b.as_bytes()) == sha).and_then(|b| parse(b)) else {
                    return Some("parts");
                };
                match producer(&val) {
                    Some("import") => return Some("parts"),
                    Some("manual" | "program") => {}
                    _ => return Some("parts"),
                }
                if depth + 1 >= MAX_DEPTH { return Some("parts") }
                pending.push((val, depth + 1));
            }
        }
        None
    }

    /// Keep the phase pins, never the recording name, provenance text or a macro's free-form metadata.
    pub fn facts(
        &mut self,
        input: &Input,
        index: &mut Index,
        tx: &Value,
        origin: &Value,
        note_import: Option<&str>,
        mut row: Value,
    ) -> Result<Value> {
        if let Some(list) = tx.get("blocks").and_then(Value::as_array) {
            for b in list.iter().filter_map(Value::as_str) { self.keep_block(b); }
        }
        if let Some(b) = tx.get("block").and_then(Value::as_str) { self.keep_block(b); }
        if string(tx, "row")? == history::THINGS { return self.taken(input, index, tx, row) }
        let mut records = BTreeMap::new();
        let mut written_hashes = Vec::new();
        let mut direct = match note_import {
            Some("whole") => Some("whole"),
            Some("parts") => Some("parts"),
            _ => None,
        };
        let mut pin_mark = row.get("recording").and_then(Value::as_str).is_some_and(|d| self.imports.contains(d));
        let mut source = origin;
        let mut depth = 0usize;
        loop {
            if source.get("kind") == Some(&text("import")) {
                direct = merge_mark(direct, Some(if depth == 0 { "whole" } else { "parts" }));
            }
            let Some(inner) = source.get("from") else { break };
            source = inner;
            depth += 1;
        }
        if let Some(b) = tx.get("block").and_then(Value::as_str) {
            direct = merge_mark(direct, self.block_import(b));
        }
        let has_writes = history::writes(tx).next().is_some();
        if !has_writes {
            if let Target::Action(t) = Target::of(tx)? {
                pin_mark |= self.imported_actions.contains(&t);
            }
            if let Some(e) = row.get("partial").and_then(|p| p.get("entry")).and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok()) {
                pin_mark |= self.imported_actions.contains(&e);
            }
        }
        for write in history::writes(tx) {
            let name = string(write, "name")?;
            let hash = field(write, "value")?.get("object").and_then(Value::as_str).unwrap_or("");
            if !hash.is_empty() { written_hashes.push(hash.to_owned()); }
            let content = if hash.is_empty() { Value::Null } else { input.object(hash)? };
            if !hash.is_empty() {
                pin_mark |= self.imports.contains(hash);
            }
            if let Some(prov) = content.get("provenance").and_then(Value::as_str) {
                self.keep_block(prov);
                let check_block = (name.starts_with("macro/") && prov != "macro.save")
                    || name.starts_with("draft/recording/")
                    || name.starts_with("source/recording/")
                    || prov.starts_with('{');
                if check_block {
                    direct = merge_mark(direct, self.block_import(prov));
                }
            }
            let payload = content.get("payload").unwrap_or(&Value::Null);
            // The orbit that the solver works on from here, or null where an undo takes the first one back.
            if name == "solving/orbit" {
                row = extend(row, [("work_orbit", payload.get("orbit").cloned().unwrap_or(Value::Null))]);
            }
            let marked = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|d| self.imports.contains(d));
            pin_mark |= marked(payload.get("source").and_then(|s| s.get("digest")));
            pin_mark |= payload.get("parts").and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|item| marked(item.get("digest"))));
            if let Some(run) = payload.get("source").and_then(|s| s.get("history")) {
                let (first, mut at) = (nat(run, "first")?, nat(run, "last")?);
                loop {
                    if self.imported_actions.contains(&at) { pin_mark = true; break }
                    if at == first { break }
                    let parent = index.get(at)?.parent;
                    if parent < first || parent == 0 { break }
                    at = parent;
                }
            }
            if !name.starts_with("macro/") && !name.starts_with("solving/draft/")
                && !matches!(name, "solving/target" | "solving/buffer/a" | "solving/buffer/b") { continue }
            let data = if name.starts_with("macro/") {
                payload.get("letters").unwrap_or(&Value::Null)
            } else { payload };
            let pin = object([("record", text(name)), ("version", int(index.version(name))), ("digest", text(hash))]);
            if m1::library::PHASES.contains(&name) { self.phases.insert(name.into(),pin.clone()); }
            let mut item = object([("pin", pin), ("value", data.clone())]);
            hide_names(&mut item);
            records.insert(private_name(name), item);
        }
        let mut origin_digest = Value::Null;
        if source.get("kind") == Some(&text("macro")) {
            let name = string(source, "record")?;
            if let Some(at) = index.write(name, nat(source, "version")?)? {
                let saved = index.action(at)?;
                origin_digest = history::writes(&saved).find(|w| w.get("name") == source.get("record"))
                    .and_then(|w| w.get("value")?.get("object")).cloned().unwrap_or(Value::Null);
            }
            if origin_digest == Value::Null { return Err(missing("macro origin has no recorded version")) }
            if string(tx,"kind")? == "commit" && string(tx,"row")? != "session.undo.partial" {
                // The host hashed the original draft. Bind that hash to the same reads with private names removed.
                let mut reads = vec![object([("record",text(name)),("version",field(source,"version")?.clone()),("digest",origin_digest.clone())])];
                for phase in m1::library::PHASES {
                    reads.push(self.phases.get(phase).cloned().unwrap_or_else(||
                        object([("record",text(phase)),("version",int(0)),("digest",text(""))])));
                }
                let letters = field(&row,"steps")?;
                let command = m1::library::draft_digest(letters,reads.clone());
                hide_names(&mut reads[0]);
                let pins = m1::library::draft_digest(letters,reads);
                row = extend(row,[("draft_binding",object([("command",text(&command)),("pins",text(&pins))]))]);
            }
            if source == origin && string(tx, "kind")? == "commit" {
                let saved = input.object(origin_digest.as_str().ok_or_else(|| bad("macro object"))?)?;
                ensure(word(field(field(&saved,"payload")?,"letters")?)? == string(tx,"literal")?, "macro origin differs from word")?;
            }
        }
        pin_mark |= origin_digest.as_str().is_some_and(|d| self.imports.contains(d));
        let mark = direct.or_else(|| pin_mark.then_some("parts"));
        self.foreign |= mark.is_some() || matches!(string(tx, "row")?, "file.log.import" | "file.macro.import" | "session.practice");
        if mark.is_some() {
            self.imported_actions.insert(nat(tx, "order")?);
            for hash in written_hashes {
                self.imports.insert(hash);
            }
        }
        if let Value::Object(fields) = &mut row {
            if let Some(origin) = fields.get_mut("origin") { hide_names(origin); }
        }
        Ok(extend(row, [
            ("records", Value::Object(records)),
            ("origin_digest", origin_digest),
            ("import", mark.map_or(Value::Null, text)),
            ("nothing_imported", Value::Bool(!self.foreign)),
        ]))
    }

    /// The solver's things that a practice copy took from its solve. Each word has its own mark, so an imported one makes none
    /// beside it a stranger's. What a word was made of is no record or action of the copy, and where its block does not say
    /// whose it was, nothing does: it counts as one with imported parts.
    fn taken(&mut self, input: &Input, index: &mut Index, tx: &Value, row: Value) -> Result<Value> {
        let hash = |write: &Value| Ok::<_, Failure>(string(field(write, "value")?, "object")?.to_owned());
        index.take(tx, |write| input.object(&hash(write)?))?;
        let (mut records, mut all) = (BTreeMap::new(), None);
        for write in history::writes(tx) {
            let (name, hash) = (string(write, "name")?, hash(write)?);
            if !name.starts_with("macro/") { continue }
            let content = input.object(&hash)?;
            let (payload, block) = (field(&content, "payload")?, string(&content, "provenance")?);
            self.keep_block(block);
            let source = payload.get("source");
            let of_solve = ["history", "record"].iter().any(|key| source.is_some_and(|source| source.get(key).is_some()));
            let mark = if block == "macro.save" { of_solve.then_some("parts") } else { self.block_import(block) };
            if mark.is_some() { self.imports.insert(hash.clone()); }
            all = merge_mark(all, mark);
            let pin = object([("record", text(name)), ("version", int(index.version(name))), ("digest", text(&hash))]);
            let mut item = object([("pin", pin), ("value", payload.get("letters").unwrap_or(&Value::Null).clone())]);
            hide_names(&mut item);
            records.insert(private_name(name), item);
        }
        Ok(extend(row, [
            ("records", Value::Object(records)),
            ("origin_digest", Value::Null),
            ("import", all.map_or(Value::Null, text)),
        ]))
    }

    /// A recording or the state of a playback, which stand outside the order of the actions. It is read whole, with
    /// the object that it names, and held against the actions before it; it moves nothing. Gives its row, made from
    /// `row`.
    pub fn auxiliary(
        &mut self,
        frame: &Frame,
        input: &Input,
        index: &mut Index,
        kernel: &Kernel,
        full: &Full,
        genesis: &Value,
        actions: u64,
    ) -> Result<(&'static str, Told)> {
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
            let stands = self.stands(string(&frame.value, "id")?).map(|held| &held.recording);
            if begun.or(stands).is_none_or(|stood| stood != plays) {
                return Err(missing("a playback of another recording than the one that stood when it began"));
            }
            self.plays.insert(name, (play, plays.into()));
            return Ok((kind, [("recording", text(plays)), ("replaces", Value::Null),
                ("steps",Value::Null), ("effect_size",Value::Null)]));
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
                    if let Some(word) = words.get_mut(&Target::action(&tx)?) {
                        word.1 = kind == "redo";
                    }
                }
                _ => drop(words.insert(order, (turns, true))),
            }
        }
        if words.iter().any(|(at,(letters,kept))| *kept && !letters.is_empty() && self.imported_actions.contains(at)) {
            self.imports.insert(digest.to_owned());
        }
        let whole: Vec<i32> = words.into_values().filter(|word| word.1).flat_map(|word| word.0).collect();
        let held = Held { recording: digest.into(), literal: labels_hash(&whole) };
        let before = self.held.insert(name, held);
        Ok((kind, told(full, digest, before, whole)?))
    }

    /// What stands under the name of a recording, as the program finds it: one of the earlier form, then the stretch whose
    /// record has the name, then the newest stretch to which the solver gave it.
    fn stands(&self, name: &str) -> Option<&Held> {
        let digest = sha256_hex(name.as_bytes());
        let called = || self.marked.values().rev().find(|marked| marked.called.as_ref() == Some(&digest));
        let marked = || numbered(name).and_then(|n| self.marked.get(&n)).or_else(called);
        self.held.get(&digest).or_else(|| marked().map(|marked| &marked.held))
    }

    /// The stretches that an action marked, whose ends it moved or which it named again. Each is read from the history
    /// between its ends, and no turn of it is kept anywhere else. Gives what the report tells of each; a mark that the
    /// solver takes away has no row.
    pub fn stretches(
        &mut self,
        input: &Input,
        index: &mut Index,
        tx: &Value,
        lines: &Lines,
        (kernel, full, genesis): (&Kernel, &Full, &Value),
    ) -> Result<Vec<Told>> {
        let mut rows = Vec::new();
        if !matches!(string(tx, "row")?, "recording.stop" | "recording.stretch.set") { return Ok(rows) }
        for write in history::writes(tx) {
            let Some(n) = numbered(string(write, "name")?) else { continue };
            let content = input.object(string(field(write, "value")?, "object")?)?;
            ensure(field(&content, "provenance")? == &text(STRETCH_PROVENANCE), "a stretch of another maker than the program")?;
            let payload = field(&content, "payload")?;
            let before = self.marked.remove(&n).map(|marked| marked.held);
            if [field(payload, "first")?, field(payload, "last")?].contains(&&Value::Null) { continue }
            let (first, last) = (nat(payload, "first")?, nat(payload, "last")?);
            let (mut whole, mut foreign) = (Vec::new(), false);
            for step in lines.stretch(first, last)? {
                // A line's beginning and what Jumble does have no lattice turns.
                if string(&index.action(step)?, "kind")? != "commit" { continue }
                let node = index.get(step)?;
                let made = index.action(node.entry)?;
                if field(&made, "recipe")? == &Value::Null { continue }
                let turns = letters(kernel, &made)?;
                whole.extend(turns.get(..node.applied as usize).ok_or_else(|| bad("a step with more turns than it had"))?);
                foreign |= self.imported_actions.contains(&node.entry) || self.imported_actions.contains(&step);
            }
            let bound = object([("first", int(first)), ("identity", field(genesis, "identity")?.clone()), ("last", int(last)),
                ("session", field(genesis, "session")?.clone())]);
            let digest = sha256_hex(bound.canonical().as_bytes());
            if foreign { self.imports.insert(digest.clone()); }
            let called = field(payload, "name")?.as_str().filter(|name| !name.starts_with(STRETCH));
            let held = Held { recording: digest.clone(), literal: labels_hash(&whole) };
            self.marked.insert(n, Marked { called: called.map(|name| sha256_hex(name.as_bytes())), held });
            rows.push(told(full, &digest, before, whole)?);
        }
        Ok(rows)
    }

    /// The recording that an action comes from: its digest, `unsaid`, or null when nothing leads to one.
    pub fn action(&mut self, input: &Input, index: &mut Index, tx: &Value, origin: &Value) -> Result<Value> {
        let (order, literal) = (nat(tx, "order")?, string(tx, "literal")?);
        // A macro with a way of the table in it, or around it, is still that macro.
        let beside = origin.get("from").filter(|from| from.get("kind") == Some(&text("macro")));
        let origin = beside.filter(|_| origin.get("kind") == Some(&text("way"))).unwrap_or(origin);
        let kind = if *origin == Value::Null { "" } else { string(origin, "kind")? };
        let from = match (string(tx, "row")?, string(tx, "kind")?, kind) {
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
        // The record of a source has the digest of the steps as the program wrote them out, and of a stretch nothing in the
        // journal says it.
        let earlier = self.held.contains_key(&sha256_hex(name.as_bytes()));
        let held = self.stands(name).ok_or_else(|| bad("a conversion of a recording that does not stand before it"))?;
        let payload = field(&content, "payload")?;
        let (mut from, literal) = (held.recording.clone(), held.literal.clone());
        if source.is_some() && !earlier {
            from = UNSAID.into();
        } else if source.is_some() {
            let given = string(field(payload, "source")?, "recording")? == held.recording;
            ensure(given, "a conversion of another recording than the one that stands before it")?;
        } else {
            // recording.convert uses Worksheet::from_draft on the bare letters. No other phase or pin survives.
            let letters = field(field(field(payload, "worksheet")?, "phases")?, "macro")?;
            let empty = Value::Array(vec![]);
            let phases = object([("prepare",empty.clone()), ("macro",letters.clone()), ("cleanup",empty.clone())]);
            let sheet = object([("phases",phases), ("roles",empty), ("reference",Value::Null)]);
            ensure(payload == &object([("worksheet",sheet)]), "unexpected fields in a recording draft")?;
            ensure(word(letters)? == held.literal, "a conversion of another recording than the one in the journal")?;
        }
        self.words.insert(literal.clone());
        Ok((from, literal))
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

/// What the report tells of a recording with the turns `whole`, which took the place of `before`.
fn told(full: &Full, digest: &str, before: Option<Held>, whole: Vec<i32>) -> Result<Told> {
    let before = before.map(|held| held.recording).filter(|before| before != digest);
    let mut labels: Vec<_> = (0..c600_kernel::SLOTS as i32).collect();
    let size = full.apply(&mut labels, &whole, &[], false)?;
    let steps = Value::Array(whole.into_iter().map(|m| Value::Int(m.into())).collect());
    Ok([("recording", text(digest)), ("replaces", before.map_or(Value::Null, |before| text(&before))),
        ("steps", steps), ("effect_size", int(size as u64))])
}

/// The literal digest of a list of letters.
fn word(letters: &Value) -> Result<String> {
    let list = letters.as_array().ok_or_else(|| bad("letters"))?;
    let letters = list.iter().map(|n| n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| bad("letters")));
    Ok(labels_hash(&letters.collect::<Result<Vec<_>>>()?))
}
