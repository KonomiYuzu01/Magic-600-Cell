//! A recording is a marked stretch of the move history (ADR-D01.2, .14 and .15, revision 7; OV-6; P3-H; draft).
//!
//! - A stretch is the record `stretch/<n>` ([`super::kept::Stretch`]), numbered from 1: a line of the solve with the first
//!   and the last commit, both included, and a name or none. A name, an end and the mark's going away each write a new
//!   version; no step goes with the mark, and its number is not given again.
//! - `recording.start` marks the place where the solver is, and `recording.stop` marks as a stretch what they committed
//!   since. `recording.stretch.set` marks one from the history, names it and moves its ends. No undo reaches any of it.
//! - The steps are read from the history and kept nowhere else. Where a row needs them as a recording ([`Recording`]), each
//!   commit is a committed step with its word and its block, as the capture of an earlier build had it. A lattice word is
//!   one of `operation.execute`, whatever row turned it, so that it is played through a preview of the whole word.
//! - A name leads to a recording of the earlier form first, then to the record of a stretch, then to the newest stretch with
//!   that name. A stretch that its own name does not lead to goes by the name of its record.

use super::goals::numbered;
use super::kept::{Kept, Stretch};
use super::marks::{nameable, none};
use super::*;
use crate::recording::{RecordedStep, Recording, RECORDING_STOP_ROW, STRETCH_PREFIX, STRETCH_ROW};
use crate::tree::{self, Act};

/// The rows that write a stretch, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 2] = [RECORDING_STOP_ROW, STRETCH_ROW];
const PROVENANCE: &str = "recording.stretch";

/// How many turns the kernel reads in one word; a longer commit is several words of one recipe.
const WORD: usize = 100_000;

/// What `recording.start` keeps until `recording.stop`: where the solver stood, after which action, and what the stretch
/// will be. It is no part of the solve: a mark that the program's end took away is set again in the history.
pub(super) struct Mark {
    number: u64,
    name: Option<String>,
    /// The name that it goes by until then.
    called: String,
    step: u64,
    order: u64,
}

/// A stretch that is marked, with the version of its record.
#[derive(Clone)]
struct Marked {
    version: u64,
    name: Option<String>,
    line: u64,
    first: u64,
    last: u64,
}

/// What a `RecordingRef` leads to.
#[derive(Clone)]
pub(super) struct Tape {
    /// The name under which its playback stands: a recording's own, or the one of a stretch's record.
    pub(super) key: String,
    /// What its playback is bound to ([`PlaybackState::recording`](crate::recording::PlaybackState)). Of a stretch it is its
    /// two ends, so another name leaves the playback as it stands.
    pub(super) digest: String,
    pub(super) steps: u64,
    of: Of,
}

#[derive(Clone)]
enum Of {
    Earlier(Arc<Recording>),
    Stretch { called: String, first: u64, last: u64 },
}

impl Tape {
    fn earlier(recording: &Arc<Recording>) -> Tape {
        let (key, steps) = (recording.name.clone(), recording.steps.len() as u64);
        Tape { key, digest: recording.digest(), steps, of: Of::Earlier(Arc::clone(recording)) }
    }

    /// The recording of the earlier form, when it is one.
    pub(super) fn stored(&self) -> Option<&Recording> {
        match &self.of {
            Of::Earlier(recording) => Some(recording),
            Of::Stretch { .. } => None,
        }
    }
}

fn record_of(n: u64) -> String {
    format!("{STRETCH_PREFIX}{n}")
}

fn write(n: u64, stretch: &Stretch) -> RecordWrite {
    let value = RecordValue { payload: stretch.to_payload(), provenance: PROVENANCE.to_owned() };
    RecordWrite { name: record_of(n), value: Some(value) }
}

/// The number and the stretch that the rows wrote as `held` of the record `name`, and `None` for anything else.
fn read(name: &str, held: &RecordValue) -> Option<(u64, Stretch)> {
    let n = numbered(name, STRETCH_PREFIX).filter(|_| held.provenance == PROVENANCE)?;
    Some((n, Stretch::from_payload(&held.payload)?))
}

/// The name that the solver gives a stretch; an empty text is none.
fn named(name: Option<&Value>) -> Result<Option<String>, Error> {
    let name = name.and_then(Value::as_str).unwrap_or_default();
    if !name.is_empty() && !nameable(name) {
        let why = "A name has at most {} characters on one line, with no space around it.";
        return none(code::ARGUMENT_FORM, why.replace("{}", &marks::NAME_LENGTH.to_string()));
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

impl<S: Store> CommandLayer<S> {
    /// The marked stretches by their numbers.
    fn all_marked(&self) -> BTreeMap<u64, Marked> {
        let records = self.records.range(STRETCH_PREFIX.to_owned()..);
        let records = records.take_while(|(name, _)| name.starts_with(STRETCH_PREFIX));
        let marked = records.filter_map(|(record, held)| {
            let (n, Stretch { name, line, first, last }) = read(record, held.value.as_ref()?)?;
            Some((n, Marked { version: held.version, name, line, first: first?, last: last? }))
        });
        marked.collect()
    }

    /// The stretches as the tree asks for them.
    pub(super) fn tree_stretches(&self) -> Vec<tree::Stretch> {
        let stretch = |(n, Marked { version, name, line, first, last })| tree::Stretch {
            record: tree::Ref { record: record_of(n), version },
            name,
            line,
            first,
            last,
        };
        self.all_marked().into_iter().map(stretch).collect()
    }

    /// The stretches with the names that they go by.
    fn called(&self) -> Vec<(String, u64, Marked)> {
        let mut taken: BTreeSet<String> = self.rec.recordings.keys().cloned().collect();
        let called = |(n, stretch): (u64, Marked)| {
            let own = stretch.name.clone().filter(|name| !name.starts_with(STRETCH_PREFIX));
            let own = own.filter(|name| taken.insert(name.clone()));
            (own.unwrap_or_else(|| record_of(n)), n, stretch)
        };
        self.all_marked().into_iter().rev().map(called).collect()
    }

    /// The names that a `RecordingRef` can have and how many steps each of the recordings and stretches has.
    pub fn recordings(&self) -> BTreeMap<String, u64> {
        let stretch = |(called, _, Marked { first, last, .. })| {
            (called, self.lines.tree.commits(first, last).unwrap_or_default())
        };
        let earlier = self.rec.recordings.iter().map(|(name, recording)| (name.clone(), recording.steps.len() as u64));
        self.called().into_iter().map(stretch).chain(earlier).collect()
    }

    /// What `name` leads to.
    pub(super) fn recorded(&self, name: &str) -> Result<Tape, Error> {
        if let Some(recording) = self.rec.recordings.get(name) {
            return Ok(Tape::earlier(recording));
        }
        let stretches = self.called();
        let found = stretches.iter().find(|(_, n, _)| record_of(*n) == name);
        let Some((called, n, stretch)) = found.or_else(|| stretches.iter().find(|(called, ..)| called == name)) else {
            return none(code::NAMED_OBJECT_INVALID, format!("no recording named `{name}`"));
        };
        let Marked { first, last, .. } = *stretch;
        let bound = json::object([
            ("first", nat_value(first)),
            ("identity", identity_json(&self.kernel.identity())),
            ("last", nat_value(last)),
            ("session", Value::String(self.revision.session.clone())),
        ]);
        let steps = self.lines.tree.commits(first, last).unwrap_or_default();
        let of = Of::Stretch { called: called.clone(), first, last };
        Ok(Tape { key: record_of(*n), digest: digest(&bound), steps, of })
    }

    /// The step `at` of `tape`, counted from 0.
    pub(super) fn step_of<'a>(&self, tape: &'a Tape, at: u64) -> Result<Option<Cow<'a, RecordedStep>>, Error> {
        match &tape.of {
            Of::Earlier(recording) => Ok(recording.steps.get(at as usize).map(Cow::Borrowed)),
            Of::Stretch { first, last, .. } => {
                let commits = self.lines.tree.commits_of(*first, *last).unwrap_or_default();
                commits.get(at as usize).map(|step| self.committed_step(*step).map(Cow::Owned)).transpose()
            }
        }
    }

    /// The whole of `tape`.
    pub(super) fn whole(&self, tape: &Tape) -> Result<Arc<Recording>, Error> {
        let (called, first, last) = match &tape.of {
            Of::Earlier(recording) => return Ok(Arc::clone(recording)),
            Of::Stretch { called, first, last } => (called, *first, *last),
        };
        let commits = self.lines.tree.commits_of(first, last).unwrap_or_default();
        Ok(Arc::new(Recording {
            name: called.clone(),
            session: self.revision.session.clone(),
            identity: identity_json(&self.kernel.identity()),
            started: commits.first().map_or(Value::Null, |first| self.state_before(*first)),
            steps: commits.into_iter().map(|step| self.committed_step(step)).collect::<Result<_, _>>()?,
        }))
    }

    /// The recording or the stretch to which `name` leads, with its steps.
    pub fn recording(&self, name: &str) -> Option<Recording> {
        self.recorded(name).and_then(|tape| self.whole(&tape)).ok().map(Arc::unwrap_or_clone)
    }

    /// The state that a commit was made in, as the history has it: the step before it and the digest.
    fn state_before(&self, step: u64) -> Value {
        let node = self.node_of(self.lines.tree.before(step).unwrap_or_default());
        json::object([
            ("digest", Value::String(self.nodes[&node].digest.clone())),
            ("head", Value::String(format!("e{node}"))),
            ("identity", Value::String(self.revision.identity.clone())),
            ("session", Value::String(self.revision.session.clone())),
        ])
    }

    /// The commit `step` of the history as a step of a recording. A partial undo is the turns that it left.
    fn committed_step(&self, step: u64) -> Result<RecordedStep, Error> {
        let (made, kept) = match self.lines.tree.act(step) {
            Some(Act::Kept { of, turns }) => (of, Some(turns as usize)),
            _ => (step, None),
        };
        let (node, before) = (&self.nodes[&self.node_of(made)], self.state_before(step));
        let revision = || ("revision", before.clone());
        let (row, arguments, word) = if let Some(recipe) = &node.recipe {
            let letters = self.kernel.letters(recipe)?;
            let word = |letters: &[i32]| {
                let moves = letters.iter().map(|&letter| Value::Int(letter.into()));
                json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(moves.collect()))])
            };
            let recipe = letters[..kept.unwrap_or(letters.len()).min(letters.len())].chunks(WORD).map(word).collect();
            let word = json::object([
                ("provenance", self.ledger.block(made).map_or(Value::Null, |block| Value::String(block.to_owned()))),
                ("recipe", Value::Array(recipe)),
                ("source", Value::Null),
            ]);
            ("operation.execute", json::object([]), Some(word))
        } else if !node.twists.is_empty() {
            let twists = &node.twists[..kept.unwrap_or(node.twists.len())];
            let letters = twists.iter().map(|twist| self.menu_letter(twist)).collect::<Result<Vec<_>, _>>()?;
            match &letters[..] {
                [(cap, letter)] if self.ledger.row(made) == Some(JUMBLE_TWIST_ROW) => {
                    let menu = json::object([("cap", cap.clone()), ("letter", letter.clone())]);
                    let arguments = [("cap", cap.clone()), ("letter", letter.clone()), revision()];
                    (JUMBLE_TWIST_ROW, json::object(arguments), Some(json::object([("menu", menu)])))
                }
                _ => {
                    let letter = |(cap, letter)| json::object([("cap", cap), ("letter", letter)]);
                    let letters = Value::Array(letters.into_iter().map(letter).collect());
                    (JUMBLE_WORD_ROW, json::object([("letters", letters), revision()]), None)
                }
            }
        } else {
            let on = self.ledger.row(made) == Some(JUMBLE_ON_ROW);
            (if on { JUMBLE_ON_ROW } else { JUMBLE_OFF_ROW }, json::object([revision()]), None)
        };
        let status = json::object([("name", Value::String("committed".to_owned()))]);
        Ok(RecordedStep {
            row: row.to_owned(),
            arguments,
            word,
            depends: vec![before],
            module: None,
            action: Some(step),
            command: String::new(),
            request: String::new(),
            outcome: Some(json::object([("status", status)])),
        })
    }

    /// The cap and the letter by which the pinned menu names `twist`.
    fn menu_letter(&self, twist: &Twist) -> Result<(Value, Value), Error> {
        let unnamed = || Error::new(code::ROW_NOT_BUILT, "a turn with Jumble on needs the host's pinned twist menu");
        let twists = self.twists.as_ref().ok_or_else(unnamed)?;
        let (menu, cap) = (&twists.menu, twist.grip);
        let item = menu.index_of_matrix(&twists.context, cap, &twist.matrix).ok_or_else(unnamed)?;
        let rotation = scramble::menu_rotation_json(menu, cap, item, twist);
        let binding = rotation.get("binding").and_then(Value::as_object).cloned();
        let mut letter = binding.expect("a rotation has a binding");
        let cap = letter.remove("cap").expect("a binding has a cap");
        Ok((cap, Value::Object(letter)))
    }

    // ----- the rows -----

    /// The name by which the running mark goes.
    pub fn capturing(&self) -> Option<&str> {
        self.rec.mark.as_ref().map(|mark| &*mark.called)
    }

    /// How many commits stand in the history since the mark.
    pub fn captured(&self) -> u64 {
        let ends = self.rec.mark.as_ref().and_then(|mark| self.lines.tree.since(mark.step, mark.order));
        ends.and_then(|(first, last)| self.lines.tree.commits(first, last)).unwrap_or_default()
    }

    /// The number of the next new stretch.
    fn next_stretch(&self) -> u64 {
        let records = self.records.range(STRETCH_PREFIX.to_owned()..).map(|(name, _)| name);
        let records = records.take_while(|name| name.starts_with(STRETCH_PREFIX));
        let given = records.filter_map(|name| numbered(name, STRETCH_PREFIX));
        given.chain(self.rec.mark.as_ref().map(|mark| mark.number)).max().unwrap_or_default() + 1
    }

    /// `recording.start {name}` (EV4.22): marks the present place as the beginning of a stretch. The name can be left empty
    /// and given at the end. A second start is refused with `EV4:input.recording_state`. Its answer is a transient
    /// `completed(workspace)` with no action.
    pub(super) fn recording_start(
        &mut self,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check_forms(row, args)?;
        let name = named(args.get("name"))?;
        if let Some(mark) = &self.rec.mark {
            return refused(code::RECORDING_STATE, format!("`{}` is being recorded", mark.called));
        }
        let (number, step) = (self.next_stretch(), self.lines.tree.current().step);
        let called = name.clone().unwrap_or_else(|| record_of(number));
        self.rec.mark = Some(Mark { number, name, called, step, order: self.order });
        Ok((None, self.workspace_completion(None)))
    }

    /// `recording.stop {recording}` (EV4.22): marks as a stretch what the solver committed since the start, in one durable
    /// write. Where nothing of it stands in the history there is nothing to mark, and the answer is a transient
    /// `completed(workspace)`. A stop without a start of that name is refused with `EV4:input.recording_state`, and a write
    /// that fails leaves the mark.
    pub(super) fn recording_stop(
        &mut self,
        meta: Meta,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check_forms(row, args)?;
        let name = args.get("recording").and_then(Value::as_str).unwrap_or_default();
        let Some(mark) = self.rec.mark.as_ref().filter(|mark| mark.called == name) else {
            return refused(code::RECORDING_STATE, format!("no recording named `{name}` is being recorded"));
        };
        let answer = match self.lines.tree.since(mark.step, mark.order) {
            None => (None, self.workspace_completion(None)),
            Some((first, last)) => {
                let (name, line) = (mark.name.clone(), self.lines.tree.current().line);
                let stretch = Stretch { name, line, first: Some(first), last: Some(last) };
                self.write_kept(meta, vec![write(mark.number, &stretch)], None)?
            }
        };
        if matches!(answer.1, Status::Completed(_)) {
            self.rec.mark = None;
        }
        Ok(answer)
    }

    /// The stretch that `reference` names, when it is the newest version of it and marked.
    fn stretch_at(&self, reference: &Value) -> Result<(u64, Stretch), Error> {
        let (record, version) = forms::record_ref(reference, STRETCH_PREFIX)
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`stretch` names a version of a stretch"))?;
        let held = self.records.get(record).and_then(|held| Some((held.version, held.value.as_ref()?)));
        match held.and_then(|(now, held)| Some((now, read(record, held)?))) {
            Some((_, (_, Stretch { last: None, .. }))) | None => {
                none(code::REVISION_GONE, "There is no such stretch in this session.")
            }
            Some((now, stretch)) if now == version => Ok(stretch),
            Some(_) => none(code::REVISION_GONE, "This stretch has changed since."),
        }
    }

    /// The write of `recording.stretch.set` with these arguments, or why it makes none. A new stretch has the number `new`.
    fn stretch_write(&self, args: &Value, new: u64) -> Result<RecordWrite, Error> {
        let form = |why| none(code::ARGUMENT_FORM, why);
        let old = args.get("stretch").map(|reference| self.stretch_at(reference)).transpose()?;
        let (n, old) = old.map_or((new, None), |(n, old)| (n, Some(old)));
        let end = |name| history::natural(args, name);
        let stretch = match (end("line"), end("first"), end("last"), &old) {
            (Some(_), None, None, Some(old)) => Stretch { name: None, first: None, last: None, ..*old },
            (Some(_), None, None, None) => return form("A new stretch has a first and a last step."),
            (Some(line), first @ Some(_), last @ Some(_), _) => {
                Stretch { name: named(args.get("name"))?, line, first, last }
            }
            _ => return form("A stretch has a line and both ends, or the mark goes away with neither end."),
        };
        if old.as_ref() == Some(&stretch) {
            return none(code::NAMED_OBJECT_INVALID, "This stretch is marked so already.");
        }
        let stands =
            old.is_some_and(|old| (old.line, old.first, old.last) == (stretch.line, stretch.first, stretch.last));
        if let (Some(first), Some(last), false) = (stretch.first, stretch.last, stands) {
            self.lines.tree.here(stretch.line).or_else(|why| none(code::REVISION_GONE, why))?;
            if let Some(why) = self.lines.tree.no_stretch(stretch.line, first, last) {
                return none(code::NAMED_OBJECT_INVALID, why);
            }
        }
        Ok(write(n, &stretch))
    }

    /// The check of the arguments of `recording.stretch.set`, for its availability.
    pub(super) fn check_stretch(&self, row: &str, args: &Value) -> Result<(), Error> {
        (row == STRETCH_ROW).then(|| self.stretch_write(args, self.next_stretch())).transpose().map(|_| ())
    }

    /// `recording.stretch.set {stretch?, line, name, first?, last?}`: one durable write that no undo reaches. A playback of
    /// the stretch that stood there ends where its ends are others now ([`CommandLayer::end_replaced`]).
    pub(super) fn write_stretch(
        &mut self,
        meta: Meta,
        row: &Row,
        args: &Value,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check(row, argument_names(row, args)?, &self.revision)?;
        let write = self.stretch_write(args, self.next_stretch())?;
        let answer = self.write_kept(meta, vec![write], None)?;
        self.end_replaced();
        Ok(answer)
    }

    /// Whether a stored action under one of the rows, or one that writes a stretch, is one that the solver's press made where
    /// the journal has it.
    pub(super) fn replay_stretch(&self, stored: &Transaction) -> Result<(), String> {
        let marked = |write: &RecordWrite| read(&write.name, write.value.as_ref()?);
        let rows = ROWS.contains(&&*stored.row);
        if !rows && !stored.record.iter().chain(&stored.records).any(|write| marked(write).is_some()) {
            return Ok(());
        }
        let made = stored.records.first().and_then(marked).filter(|_| rows).and_then(|(n, stretch)| {
            let held = self.records.get(&record_of(n));
            // A new one has the next number, or the one after it while a recording had that.
            if held.is_none() && n > self.next_stretch() + 1 {
                return None;
            }
            if stored.row == RECORDING_STOP_ROW {
                let (ends, tree) = (stretch.first.zip(stretch.last)?, &self.lines.tree);
                // A mark at the place before the first step gives these ends.
                let stood = held.is_none() && stretch.line == tree.current().line;
                let stood = stood && tree.since(tree.before(ends.0)?, u64::MAX) == Some(ends);
                let name = stretch.name.clone().map(Value::String);
                return (stood && named(name.as_ref()).ok()? == stretch.name).then(|| write(n, &stretch));
            }
            let mut args = BTreeMap::from([
                ("line".to_owned(), nat_value(stretch.line)),
                ("name".to_owned(), Value::String(stretch.name.clone().unwrap_or_default())),
            ]);
            for (name, end) in [("first", stretch.first), ("last", stretch.last)] {
                args.extend(end.map(|end| (name.to_owned(), nat_value(end))));
            }
            let reference =
                |version| json::object([("record", Value::String(record_of(n))), ("version", nat_value(version))]);
            args.extend(held.map(|held| ("stretch".to_owned(), reference(held.version))));
            self.stretch_write(&Value::Object(args), n).ok()
        });
        match made.is_some_and(|write| self.is_kept(stored, &[write])) {
            true => Ok(()),
            false => Err(format!("a stretch by `{}` that no press of the solver makes", stored.row)),
        }
    }
}

fn nat_value(n: u64) -> Value {
    Value::Int(n as i64)
}
