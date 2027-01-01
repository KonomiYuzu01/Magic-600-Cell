//! ES, the orbit-first solve of a long unit: what the record proves of each line of its bar, and what it leaves to a reader. The
//! README's "ES" says from which rows. `docs/progress/1.0/k2-expert-units.md` has the rules by which factors are counted.
use super::*;
use m1::{is, n, one, s, taken, Check, Outcome::{self, *}, Picture};
use record::{effort, Act, Press, Preview, Record, Save, Sight};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use unit::{rested, ended_launch};

mod ledger;
mod mechanics;
mod next;
mod reader;
pub(crate) mod record;
pub use mechanics::Model;
use mechanics::{word, Walk, Work};
use next::{Place, Words};

/// So many pieces of an orbit do not come home by chance while a word is meant for another one.
const CHANCE: u64 = 10;

/// The most inputs from a finished orbit to the first preview in the next one, by the table of automation.
const NEXT_ORBIT: u64 = 10;

/// So many letters in a row of the scramble, or of its inverse, stand in no other word by chance, and so many of its letters are not
/// taken back by chance either.
const RUN: usize = 8;

/// The recipe of an action and the provenance that its transaction carries, as the journal has them.
pub struct Made {
    pub recipe: Value,
    pub block: Option<String>,
}

/// The recipes of a closed solve by the number of their action.
pub fn made(folder: &Path) -> Result<BTreeMap<u64, Made>> {
    let mut journal = BufReader::new(File::open(folder.join("journal"))?);
    let mut made = BTreeMap::new();
    while let Some(frame) = input::frame(&mut journal)? {
        let Some(tx) = frame.value.get("transaction") else { continue };
        let Some(recipe) = tx.get("recipe").filter(|recipe| **recipe != Value::Null) else { continue };
        let block = tx.get("block").and_then(Value::as_str).map(str::to_owned);
        made.insert(nat(tx, "order")?, Made { recipe: recipe.clone(), block });
    }
    Ok(made)
}

/// What a launch lost behind its exit: the launch, the rows, and the commands among them.
pub type Lost = (u64, u64, u64);

/// A checked unit: the replay's report, the bodies of the two private files, the matched pictures and the driver's log.
pub struct Unit<'a> {
    /// The run's name, which stands first in the unit's.
    pub run: &'a str,
    pub report: &'a Value,
    pub rows: &'a [Value],
    pub choices: &'a [Value],
    pub pictures: &'a [Picture],
    pub log: &'a [Value],
    /// How many actions the start had.
    pub prepared: u64,
    pub made: &'a BTreeMap<u64, Made>,
    pub lost: &'a [Lost],
}

pub struct Judged {
    pub outcome: Outcome,
    /// What the record proves of each line. A line that passes here can still have a point for the reader in `facts`.
    pub lines: [Outcome; 4],
    pub failed: Vec<String>,
    pub open: Vec<String>,
    pub facts: Value,
}

struct Bar {
    orbits: Vec<usize>,
    commits: usize,
    timed: bool,
}

/// Run 1, also under a name with a part behind it (`run1b`). A run 10 is another one.
pub(crate) fn first_run(run: &str) -> bool {
    run.strip_prefix("run1").is_some_and(|part| !part.starts_with(|c: char| c.is_ascii_digit()))
}

/// Run 1 plays three orbits. Every other run is held against the whole puzzle.
fn bar(run: &str) -> Bar {
    if first_run(run) {
        Bar { orbits: vec![6, 21, 22], commits: 60, timed: false }
    } else {
        Bar { orbits: (0..c600_kernel::ORBITS).collect(), commits: 900, timed: true }
    }
}

/// What was found against each line. A line without a finding passes.
#[derive(Default)]
struct Findings(Vec<(usize, Outcome, String)>);

impl Findings {
    fn add(&mut self, line: usize, outcome: Outcome, why: impl Into<String>) {
        self.0.push((line, outcome, why.into()));
    }

    /// Takes the value of a check, or its fault as a finding.
    fn take<T>(&mut self, line: usize, check: Check<T>, why: &str) -> Option<T> {
        check.map_err(|outcome| self.add(line, outcome, why)).ok()
    }

    fn line(&self, line: usize) -> Outcome {
        let has = |outcome| self.0.iter().any(|found| found.0 == line && found.1 == outcome);
        [Contradiction, Failed, Unprovable].into_iter().find(|&outcome| has(outcome)).unwrap_or(Passed)
    }

    fn said(&self, failed: bool) -> Vec<String> {
        let of = self.0.iter().filter(|found| (found.1 != Unprovable) == failed);
        of.map(|(line, _, why)| format!("line {line}: {why}")).collect()
    }
}

/// One new entry in the history of moves, with what the record shows around it.
struct Commit<'a> {
    number: u64,
    entry: &'a Value,
    act: Check<Act<'a>>,
    press: Check<Press<'a>>,
    /// The picture of its preview. A direct turn has none and needs none.
    sight: Option<Check<Sight<'a>>>,
    maker: Maker,
}

/// Who made the word of a commit.
#[derive(Clone, Copy, PartialEq)]
enum Maker {
    Script,
    /// A script by its origin, and the row that ties it to a run is missing.
    Unsure,
    Macro,
    Hand,
}

fn list<'a>(v: &'a Value, k: &str) -> Check<&'a [Value]> {
    v.get(k).and_then(Value::as_array).ok_or(Unprovable)
}

fn sum(counts: &BTreeMap<usize, u64>) -> u64 {
    counts.values().sum()
}

/// The provenance of a word that a program of the solver's own gave, with the digest of its source.
fn program(block: &str) -> Option<(Value, String)> {
    let block = json::parse(block.as_bytes()).ok()?;
    let producer = block.get("producer")?;
    let own = s(&block, "author") == Ok("own") && s(producer, "kind") == Ok("program");
    let source = s(producer.get("module")?, "sha256").ok()?.to_owned();
    own.then(|| (producer.clone(), source))
}

impl<'a> Unit<'a> {
    fn entries(&self) -> impl Iterator<Item = &'a Value> + Clone {
        let entries = self.report.get("entries").and_then(Value::as_array).map_or(&[][..], |entries| entries);
        entries.iter().filter(|e| e.get("number").is_some())
    }

    fn played(&self) -> impl Iterator<Item = &'a Value> + Clone {
        let prepared = self.prepared;
        self.entries().filter(move |e| n(e, "number").is_ok_and(|number| number > prepared))
    }

    fn maker(&self, record: &Record<'a>, entry: &Value, act: &Check<Act<'a>>) -> Maker {
        let origin = entry.get("origin").unwrap_or(&Value::Null);
        match s(origin, "kind") {
            Ok("macro") => return if resolved(entry) { Maker::Macro } else { Maker::Unsure },
            Ok("script") => {}
            _ => return Maker::Hand,
        }
        // A script that was never saved has no document, and its source ties it as well.
        let block = n(entry, "number").ok().and_then(|number| self.made.get(&number)?.block.as_deref());
        let (Some(block), Ok(source)) = (block, s(origin, "source")) else { return Maker::Unsure };
        if program(block).is_none_or(|(_, own)| own != source) { return Maker::Hand }
        match act.as_ref().map_err(|&outcome| outcome).and_then(|act| record.ran(entry, act, block)) {
            Ok(()) => Maker::Script,
            Err(Unprovable) => Maker::Unsure,
            Err(_) => Maker::Hand,
        }
    }

    fn commits(&self, record: &Record<'a>) -> Vec<Commit<'a>> {
        let mut used = BTreeSet::new();
        let new = |e: &&Value| matches!(s(e, "kind"), Ok("turn" | "word" | "partial_undo"));
        self.played().filter(new).map(|entry| {
            let act = record.act(entry);
            let of = act.as_ref().map_err(|&outcome| outcome);
            let press = of.and_then(|act| record.press(act)).and_then(|press| {
                let own = (n(press.row, "launch")?, n(press.row, "press")?);
                if used.insert(own) { Ok(press) } else { Err(Failed) }
            });
            let seen = || record.sight(entry, of?, press.as_ref().map_err(|&outcome| outcome)?);
            let sight = is(entry, "word").then(seen);
            Commit { number: n(entry, "number").unwrap_or(0), entry, sight, maker: self.maker(record, entry, &act), act, press }
        }).collect()
    }

    /// Each entry names the head after it: itself where it made a step, and else the step to which an undo, a redo or a move to a
    /// line led. So the steps that stand are those below the last head, on whatever line that is, and all others were taken back.
    fn history(&self) -> Check<History<'a>> {
        let (mut tops, mut below) = (BTreeMap::new(), BTreeMap::new());
        // For each head the last entry with letters at it or below it.
        let (mut top, mut at) = (BTreeMap::from([(0, 0)]), 0);
        for entry in self.entries() {
            let (number, head) = (n(entry, "number")?, n(entry, "head")?);
            if head == number {
                let last = if list(entry, "steps").is_ok_and(|steps| !steps.is_empty()) {
                    below.insert(number, (at, entry));
                    number
                } else {
                    at
                };
                top.insert(number, last);
            }
            at = *top.get(&head).ok_or(Unprovable)?;
            if s(entry, "history") == Ok("moves") { tops.insert(number, at); }
        }
        let mut path = Vec::new();
        while let Some(&(before, entry)) = below.get(&at) {
            path.push(entry);
            at = before;
        }
        path.reverse();
        let stands: BTreeSet<u64> = path.iter().map(|e| n(e, "number")).collect::<Check<_>>()?;
        let mut undone: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
        for (_, &(before, entry)) in below.iter().filter(|(number, _)| !stands.contains(number)) {
            undone.entry(before).or_default().push(entry);
        }
        Ok(History { path, stands, undone, below, tops })
    }

    fn walk(&self, model: &Model, bar: &Bar, history: &Check<History>) -> Check<Walk> {
        let entries = list(self.report, "entries")?;
        if entries.iter().any(|e| s(e, "domain") != Ok("full")) { return Err(Unprovable) }
        let history = history.as_ref().map_err(|&outcome| outcome)?;
        model.walk(history, self.made, &bar.orbits, s(entries.last().ok_or(Unprovable)?, "after")?)
    }
}

/// The entries of the history of moves that have letters.
struct History<'a> {
    /// Those that stand at the end, in their order, and their numbers.
    path: Vec<&'a Value>,
    stands: BTreeSet<u64>,
    /// Those that were taken back or stand on a line that the solver left, by the number of the entry on which each was played, or 0 for
    /// the solved puzzle.
    undone: BTreeMap<u64, Vec<&'a Value>>,
    /// Each of them all by its number, with the number of the one on which it was played.
    below: BTreeMap<u64, (u64, &'a Value)>,
    /// The number of the last one that stood after each entry of this history.
    tops: BTreeMap<u64, u64>,
}

/// Line 2 beside the previews: nothing came from outside, the start stands, and the scramble is in no word of the solver's.
fn boundary(unit: &Unit, model: &Model, commits: &[Commit], history: &Check<History>, told: &mut Findings, facts: &mut Vec<(&'static str, Value)>) {
    let scramble = unit.entries().take_while(|e| n(e, "number").is_ok_and(|number| number <= unit.prepared))
        .find(|e| e.get("origin").is_some_and(|o| is(o, "scramble")));
    let astray = unit::astray(unit.entries(), unit.prepared);
    for entry in unit.played() {
        let number = n(entry, "number").unwrap_or(0);
        if s(entry, "caller") != Ok("shell") { told.add(2, Failed, format!("action {number} has a caller other than the window")); }
        match entry.get("import") {
            Some(Value::Null) => {}
            Some(Value::String(_)) => told.add(2, Failed, format!("action {number} used an imported macro")),
            _ => told.add(2, Unprovable, format!("nobody says whether action {number} used an imported macro")),
        }
        let at = |of: Option<&Value>, key: &str| of.is_some_and(|of| n(of, key).is_ok_and(|to| (1..=unit.prepared).contains(&to)));
        let commit = commits.iter().any(|c| c.number == number);
        // An undo of the solver's own entry can end at the solved puzzle, where the scramble began.
        let own = n(entry, "target").is_ok_and(|to| to > unit.prepared);
        // And a line of the solver's own can end there. Whether a move to a line leaves the start, the steps say.
        let away = !commit && !own && !is(entry, "branch") && scramble.is_some_and(|s| s.get("before") == entry.get("after")) && entry.get("before") != entry.get("after");
        // So can the return to a checkpoint. Where the solver saved it, they had been there already, and it took back only what they did since.
        let saved = |start: bool| unit.entries().any(|e| s(e, "row") == Ok("session.checkpoint.save") && e.get("after") == entry.get("after")
            && n(e, "number").is_ok_and(|kept| kept < number && (kept <= unit.prepared) == start));
        let away = away && !(is(entry, "return") && saved(false));
        if is(entry, "return") && saved(true) && saved(false) {
            told.add(2, Unprovable, format!("nobody knows whether action {number} went back to a checkpoint of the start or to the solver's own"));
        }
        if at(Some(entry), "target") || at(entry.get("partial"), "entry") || is(entry, "reset") || away || astray.contains(&number) {
            told.add(2, Failed, format!("action {number} took back what the start had"));
        }
    }
    let has = |kind: &str, bad: &dyn Fn(&Value) -> bool| unit.rows.iter().any(|r| is(r, kind) && bad(r));
    if has("refused", &|r| n(r, "actions") != Ok(0)) { told.add(2, Failed, "a refused command changed something"); }
    let rested = rested(unit.log, unit.rows, unit.choices, true);
    if unit.rows.iter().any(m1::unended) || has("exit", &|r| !ended_launch(r,&rested)) || m1::unsure(unit.choices.iter(), unit.choices, unit.rows)
        || m1::unanswered(unit.choices, unit.rows) {
        told.add(2, Unprovable, "a command, an input or a launch without a known end");
    }
    let Some((start, scramble, seed)) = scramble.and_then(|e| Some((n(e, "number").ok()?, word(e).ok()?, n(e.get("origin")?, "seed").ok()?))) else {
        return told.add(2, Unprovable, "the start has no scramble to hold the words against");
    };
    let words = told.take(2, spoken(commits, history), "the words of the commits or their order are not known").unwrap_or_default();
    let run = longest_run(&scramble, &words);
    if run >= RUN { told.add(2, Failed, format!("the commits hold {RUN} turns in a row of the scramble or of its inverse")); }
    // The same without its letters: in another order of turns that do not touch, or with another power of a letter.
    let back = history.as_ref().map_err(|&outcome| outcome).and_then(|history| model.taken_back(history, start));
    let back = told.take(2, back, "the words of the commits or their order are not known").unwrap_or(0);
    if back >= RUN && run < RUN { told.add(2, Failed, format!("the commits took back {back} turns of the scramble")); }
    let typed = unit.log.iter().filter(|r| is(r, "input")).filter_map(|r| r.get("action")).filter_map(|a| a.get("text")?.as_str());
    let seed = seed.to_string();
    let named = typed.flat_map(|text| text.split(|c: char| !c.is_ascii_digit())).any(|number| number == seed);
    if named { told.add(2, Unprovable, "the solver typed the scramble's seed, and a reader has to say what for"); }
    facts.extend([("scramble_back", int(back as u64)), ("scramble_run", int(run as u64)), ("seed_typed", Value::Bool(named))]);
}

/// What the solver played on the scramble: the commits that stand as one word, since short ones can take it back turn by turn, and
/// each that was taken back.
fn spoken(commits: &[Commit], history: &Check<History>) -> Check<Vec<Vec<i32>>> {
    let history = history.as_ref().map_err(|&outcome| outcome)?;
    let (mut whole, mut words) = (Vec::new(), Vec::new());
    for commit in commits {
        let word = word(commit.entry)?;
        if history.stands.contains(&commit.number) { whole.extend(word) } else { words.push(word) }
    }
    words.push(whole);
    Ok(words)
}

/// How many turns in a row of the scramble or of its inverse the words hold, up to `RUN`.
fn longest_run(scramble: &[i32], words: &[Vec<i32>]) -> usize {
    let inverse: Vec<i32> = scramble.iter().rev().map(|m| -m).collect();
    let held = |size: usize| {
        let known: HashSet<&[i32]> = scramble.windows(size).chain(inverse.windows(size)).collect();
        words.iter().any(|word| {
            if word.windows(size).any(|run| known.contains(run)) { return true }
            // Keep the raw witness too. Test every reduced prefix before a later move can cancel it.
            let mut reduced = Vec::new();
            for &m in word {
                if reduced.last() == Some(&-m) { reduced.pop(); continue }
                reduced.push(m);
                if reduced.len() >= size && known.contains(&reduced[reduced.len()-size..]) { return true }
            }
            false
        })
    };
    (1..=RUN).take_while(|&size| held(size)).count()
}

fn sights(commits: &[Commit], told: &mut Findings) {
    for commit in commits {
        let what = format!("commit {}", commit.number);
        if let Err(outcome) = commit.press { told.add(2, outcome, format!("{what} has no press of the solver's own that the record shows")); }
        match &commit.sight {
            Some(Err(Failed)) => told.add(2, Failed, format!("{what} followed a picture that does not show its preview")),
            Some(Err(outcome)) => told.add(2, *outcome, format!("no picture is known that shows the preview of {what}")),
            _ => {}
        }
    }
}

/// The two sides of the 95 per cent: the least and the most that the scripts can have earned, and so for the handwork.
#[derive(Default)]
struct Share {
    credits: [u64; 2],
    hand: [u64; 2],
}

fn enough(credits: u64, hand: u64) -> bool {
    credits >= 1 && credits >= 19 * hand
}

fn resolved(entry: &Value) -> bool {
    entry.get("origin").is_some_and(|o| n(o,"version").is_ok_and(|v| v > 0) && s(o,"record").is_ok_and(|r| r.starts_with("macro/")))
        && s(entry,"origin_digest").is_ok_and(digest)
}

fn share(unit: &Unit, commits: &[Commit], walk: &Walk) -> Share {
    let (mut share, mut macros) = (Share::default(), BTreeSet::new());
    for commit in commits {
        let turns = word(commit.entry).map_or(0, |word| word.len() as u64);
        let stands = walk.works.get(&commit.number);
        let (credits, home) = stands.map_or((0, 0), |work| (work.credits.len() as u64, sum(&work.home)));
        let hand = match commit.maker {
            Maker::Script => {
                share.credits[0] += credits;
                share.credits[1] += home;
                [0, 0]
            }
            Maker::Unsure => {
                share.credits[1] += home;
                [turns, 0]
            }
            Maker::Macro => {
                // It counts by its factors and by the pieces that it brought home also where it was taken back.
                let single = |work: &Work| work.factors.iter().filter(|orbits| !orbits.is_empty()).count() as u64;
                let own = walk.work(commit.number).map_or(turns, |work| single(work).max(work.brought));
                let block = unit.made.get(&commit.number).and_then(|made| made.block.as_deref());
                let origin = commit.entry.get("origin").map(|o| (o.get("record").map(Value::canonical), n(o, "version").ok()));
                let typed = block.and_then(program).is_none() && macros.insert(origin);
                [own + if typed { turns } else { 0 }; 2]
            }
            Maker::Hand => [turns; 2],
        };
        share.hand = [share.hand[0] + hand[0], share.hand[1] + hand[1]];
    }
    share
}

/// Line 3. The recipes tell a factor only where it has a step of its own, so the pieces that scripts brought home are the most that
/// they can have earned.
fn factors(unit: &Unit, record: &Record, bar: &Bar, commits: &[Commit], walk: &Walk, told: &mut Findings) -> Share {
    if commits.len() > bar.commits { told.add(3, Failed, format!("{} commits, and {} are allowed", commits.len(), bar.commits)); }
    for (orbit, (all, right)) in walk.orbits.iter().filter(|(_, (all, right))| all != right) {
        told.add(3, Failed, format!("orbit {orbit} is not exactly solved: {right} of {all} pieces are right"));
    }
    for (i,commit) in commits.iter().enumerate() {
        let next = commits.get(i+1).and_then(|c|c.act.as_ref().ok());
        let shown = commit.act.as_ref().map_err(|&outcome| outcome).and_then(|act| record.shown(commit.entry, act,next));
        if commit.entry.get("origin").is_some_and(|o| is(o,"macro")) && !resolved(commit.entry) {
            told.add(3,Unprovable,"no version proves whose macro this was");
        }
        let why = format!("the record does not show that the result of commit {} stood on the screen", commit.number);
        told.take(3, shown, &why);
    }
    let share = share(unit, commits, walk);
    if !enough(share.credits[0], share.hand[0]) {
        let outcome = if enough(share.credits[1], share.hand[1]) { Unprovable } else { Failed };
        let why = format!("the solver's own scripts earned {} to {} credits, against {} to {} units of handwork",
            share.credits[0], share.credits[1], share.hand[1], share.hand[0]);
        told.add(3, outcome, why);
    }
    if bar.timed { told.add(3, Unprovable, "the person's time needs the charges for thinking and reading, and the record has none"); }
    share
}

impl Unit<'_> {
    /// Whether one of these launches lost rows that can have told of a save or of a preview.
    fn hides(&self, launches: impl std::ops::RangeBounds<u64>) -> bool {
        let lost = self.lost.iter().filter(|(.., commands)| *commands > 0).map(|lost| lost.0);
        lost.chain(m1::broken(self.rows)).any(|launch| launches.contains(&launch))
    }
}

/// Line 4 as far as the record decides it.
fn finish(unit: &Unit, walk: &Walk, last: Option<&(u64, u64)>, saves: Option<&[Save]>, told: &mut Findings) {
    let locks = unit.entries().last().ok_or(Unprovable).and_then(|e| list(e, "orbits"));
    let locked = |orbit: usize| locks.is_ok_and(|locks| locks.contains(&int(orbit as u64)));
    if locks.is_err() { told.add(4, Unprovable, "the last action does not say which orbits are locked"); }
    for (orbit, (all, right)) in &walk.orbits {
        if all != right { told.add(4, Failed, format!("orbit {orbit} is not right at the end")); }
        if locks.is_ok() && !locked(*orbit) { told.add(4, Failed, format!("orbit {orbit} is not locked at the end")); }
    }
    match (saves, last) {
        (Some(saves), Some(last)) => {
            let after = || saves.iter().filter(|save| (save.launch, save.at) > *last);
            if after().next().is_none() {
                let outcome = if unit.hides(last.0..) { Unprovable } else { Failed };
                told.add(4, outcome, "no document was saved after the last commit, so no report compares the plan with it");
            } else if !after().any(|save| reader::sealed(unit.log, saves, save).is_some()) {
                told.add(4, Unprovable, "no name and digest are known of a document that was saved after the last commit");
            }
        }
        _ => told.add(4, Unprovable, "nobody knows whether a report was saved after the last commit"),
    }
}

/// A preview at which the count can end, and the replies and the inputs from the commit to it.
struct Stop<'a> {
    preview: Preview<'a>,
    effort: Option<[u64; 2]>,
}

/// From a commit that finished an orbit for good to the first preview in the next one. After the last orbit there is no next one, so there
/// is nothing to count.
struct Passage<'a> {
    commit: &'a Commit<'a>,
    /// The first preview that is known to be in the next orbit, and the open orbits that it moves. It ends the count.
    end: Option<(Stop<'a>, Vec<usize>)>,
    /// The first one before that of which nobody knows it, and why. The count may have ended there.
    doubt: Option<(Stop<'a>, String)>,
    /// How many before the end were none in the next orbit.
    elsewhere: u64,
    /// Whether an orbit was still open, so that somebody has to know the effort.
    left: bool,
    /// Whether an orbit that is still open had been worked on before, so that this preview need not be the first in it.
    begun: bool,
    /// Whether a still earlier preview can be among the rows that a launch lost in between.
    hidden: bool,
}

/// The action behind which each orbit stayed whole, and `u64::MAX` for one that is not whole. The start had what ends before the solver's
/// first action.
fn ends(walk: &Walk) -> BTreeMap<usize, u64> {
    walk.orbits.iter().map(|(&orbit, (all, right))| {
        let last = walk.works.iter().filter(|(_, work)| work.home.contains_key(&orbit)).map(|(&number, _)| number).max();
        (orbit, if all == right { last.unwrap_or(0) } else { u64::MAX })
    }).collect()
}

/// The passages, and the orbits that another action than a commit finished, such as the return to a checkpoint.
fn passages<'a>(unit: &Unit, words: &Words, record: &Record<'a>, commits: &'a [Commit<'a>], walk: &Walk, ends: &BTreeMap<usize, u64>) -> (Vec<Passage<'a>>, Vec<usize>) {
    let finished = |number: u64| ends.iter().filter(move |(_, &end)| end == number).map(|(&orbit, _)| orbit).collect::<Vec<_>>();
    let left = |number: u64| ends.iter().filter(move |(_, &end)| end > number).map(|(&orbit, _)| orbit).collect::<Vec<_>>();
    let passed = commits.iter().filter_map(|commit| {
        if finished(commit.number).is_empty() { return None }
        let open = left(commit.number);
        let on = |work: &Work| open.iter().any(|orbit| {
            work.factors.iter().any(|step| step.contains(orbit)) || work.home.get(orbit).is_some_and(|&home| home > CHANCE)
        });
        let until = unit.prepared + 1..=commit.number;
        let begun = walk.works.range(until.clone()).chain(walk.undone.range(until)).any(|(_, work)| on(work));
        let act = commit.act.as_ref().ok().filter(|_| !open.is_empty());
        let from = commit.press.as_ref().ok().and_then(|press| n(press.row, "row").ok());
        let stop = |preview: Preview<'a>| {
            let effort = from.zip(preview.input).filter(|(from, to)| from <= to).map(|(from, to)| effort(unit.log, from, to));
            Stop { preview, effort }
        };
        let (mut end, mut doubt, mut elsewhere) = (None, None, 0);
        for preview in act.and_then(|act| record.next_previews(act)).into_iter().flatten() {
            match words.place(&preview, commit.number, &open) {
                Place::Next(moves) => { end = Some((stop(preview), moves)); break }
                Place::Elsewhere => elsewhere += 1,
                Place::Unknown(why) => if doubt.is_none() { doubt = Some((stop(preview), why)) },
            }
        }
        let first = doubt.as_ref().map(|(stop, _)| stop).or(end.as_ref().map(|(stop, _)| stop));
        let hidden = act.zip(first).is_some_and(|(act, first)| unit.hides(act.launch..first.preview.launch));
        Some(Passage { commit, end, doubt, elsewhere, left: !open.is_empty(), begun, hidden })
    }).collect();
    let mine = |number: u64| commits.iter().any(|commit| commit.number == number);
    let others = ends.iter().filter(|(_, &end)| end > unit.prepared && end != u64::MAX && !mine(end) && !left(end).is_empty());
    (passed, others.map(|(&orbit, _)| orbit).collect())
}

/// The one threshold of automation that the record alone can miss. That it is kept says nothing of the others.
fn automation(passages: &[Passage], others: &[usize], told: &mut Findings) {
    for passage in passages.iter().filter(|p| p.left) {
        let from = format!("from commit {}, which finished an orbit", passage.commit.number);
        let most = passage.end.as_ref().and_then(|(stop, _)| stop.effort);
        // Wherever a preview belongs that came before, the count is not higher than up to the one that is known to be in the next orbit, and
        // not lower than up to the first one that can be in it.
        if most.is_some_and(|[_, inputs]| inputs <= NEXT_ORBIT) { continue }
        let least = passage.doubt.as_ref().map_or(most, |(stop, _)| stop.effort);
        match (least, &passage.doubt) {
            (Some([_, inputs]), _) if inputs > NEXT_ORBIT => {
                let why = format!("automation: {inputs} inputs {from}, to the first preview that can be in the next one, and {NEXT_ORBIT} are allowed");
                told.add(4, if passage.begun || passage.hidden { Unprovable } else { Failed }, why);
            }
            (_, Some((stop, why))) => {
                let id = n(stop.preview.row, "id").map_or("without a number".to_owned(), |id| id.to_string());
                told.add(4, Unprovable, format!("automation: nobody knows whether preview {id} ended the count {from}: {why}"));
            }
            _ => told.add(4, Unprovable, format!("automation: nobody knows the inputs {from}, to the first preview in the next one")),
        }
    }
    for orbit in others {
        told.add(4, Unprovable, format!("automation: no commit finished orbit {orbit}, so nobody counted the inputs behind it"));
    }
}

/// Line 1 as far as the record decides it: a document of known text was saved before the first action on the puzzle.
fn plan(unit: &Unit, first: Option<&(u64, u64)>, saves: Option<&[Save]>, told: &mut Findings) {
    let (Some(saves), Some(first)) = (saves, first) else {
        return told.add(1, Unprovable, "the rows of the saves or of the first action on the puzzle are missing");
    };
    let before = |save: &&Save| (save.launch, save.at) < *first;
    if !saves.iter().any(|save| before(&save)) {
        let outcome = if unit.hides(..first.0) { Unprovable } else { Failed };
        told.add(1, outcome, "no document was saved before the first action on the puzzle");
    } else if !saves.iter().filter(before).any(|save| reader::sealed(unit.log, saves, save).is_some()) {
        told.add(1, Unprovable, "no name and digest are known of a document that was saved before the first action on the puzzle");
    }
}

/// The launch and the time of an action.
fn place(record: &Record, entry: Option<&Value>) -> Option<(u64, u64)> {
    let act = record.act(entry?).ok()?;
    Some((act.launch, n(act.action, "at").ok()?))
}

fn read(unit: &Unit, model: &Model, told: &mut Findings, facts: &mut Vec<(&'static str, Value)>) -> Check<()> {
    match n(unit.report, "exit")? { 0 => {} 2 => return Err(Contradiction), _ => return Err(Unprovable) }
    let (bar, record) = (bar(unit.run), Record::new(unit.rows, unit.choices, unit.pictures)?);
    let commits = unit.commits(&record);
    let action = unit.played().find(|e| s(e, "history") == Ok("moves"));
    if action.is_none() || commits.is_empty() {
        let ends = bar.orbits.iter().map(|&orbit| (orbit, u64::MAX)).collect();
        facts.push(("transitions", ledger::lines(unit, model, &record, &commits, &ends, &[])));
        return Err(Failed);
    }
    let (first, last) = (place(&record, action), place(&record, commits.last().map(|c| c.entry)));
    let saves = record.saves(unit.log).ok();
    plan(unit, first.as_ref(), saves.as_deref(), told);
    let history = unit.history();
    boundary(unit, model, &commits, &history, told, facts);
    sights(&commits, told);
    let walk = unit.walk(model, &bar, &history);
    let share = match (&walk, &history) {
        (Ok(walk), Ok(history)) => {
            finish(unit, walk, last.as_ref(), saves.as_deref(), told);
            let ends = ends(walk);
            let (passed, others) = passages(unit, &Words::new(unit, model, walk, history), &record, &commits, walk, &ends);
            automation(&passed, &others, told);
            facts.push(("transitions", ledger::lines(unit, model, &record, &commits, &ends, &passed)));
            Some(factors(unit, &record, &bar, &commits, walk, told))
        }
        (Err(outcome), _) | (_, Err(outcome)) => {
            for line in [3, 4] { told.add(line, *outcome, "the steps of the commits do not lead to the state at the end"); }
            None
        }
    };
    facts.extend(reader::numbers(&commits, walk.as_ref().ok(), share.as_ref()));
    facts.extend(reader::timeline(unit, &record, &commits));
    let saves = saves.unwrap_or_default();
    facts.push(("first_action", action.and_then(|e| e.get("number")).cloned().unwrap_or(Value::Null)));
    facts.push(("commits", reader::commits(unit, &commits, walk.as_ref().ok())));
    facts.push(("documents", reader::documents(unit, &saves, first, last)));
    facts.push(("reader", reader::points(unit, &record, &commits)));
    Ok(())
}

pub fn judge(unit: &Unit, model: &Model) -> Judged {
    let (mut told, mut facts) = (Findings::default(), Vec::new());
    if let Err(outcome) = read(unit, model, &mut told, &mut facts) {
        let why = if outcome == Failed { "nothing was done on the puzzle" } else { "the record does not hold together" };
        for line in 1..=4 { told.add(line, outcome, why); }
    }
    if !facts.iter().any(|(name, _)| *name == "transitions") { facts.push(("transitions", Value::Null)); }
    let gap = |&(launch, rows, commands): &Lost| object([
        ("commands", int(commands)), ("launch", int(launch)), ("name", text(&format!("rows.{launch}"))), ("rows", int(rows)),
        ("why", text("lost behind the completed app.exit, where the journal has the pause of the running time and nothing else")),
    ]);
    let broken = |launch: u64| object([
        ("commands", Value::Null), ("launch", int(launch)), ("name", text(&format!("rows.{launch}"))), ("rows", Value::Null),
        ("why", text("a launch whose end nobody saw, as the record names it: its last rows are lost, and nobody knows how many")),
    ]);
    facts.push(("gaps", Value::Array(unit.lost.iter().map(gap).chain(m1::broken(unit.rows).into_iter().map(broken)).collect())));
    let lines = [1, 2, 3, 4].map(|line| told.line(line));
    let worst = [Contradiction, Failed].into_iter().find(|outcome| lines.contains(outcome));
    let mut open = told.said(false);
    open.extend(reader::open(&lines));
    // Two of the lines have a point that no row decides, so the record alone never passes the unit.
    Judged { outcome: worst.unwrap_or(Unprovable), lines, failed: told.said(true), open, facts: object_of(facts) }
}

fn object_of(fields: Vec<(&'static str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
