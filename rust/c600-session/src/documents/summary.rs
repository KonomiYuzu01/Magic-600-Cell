//! What a log file says of its solve before it is checked: the answer of `file.log.summary` (ADR-D01.88; package P7-H1).
//!
//! - It is read from the file's own words. No move is replayed, no state is made, no script runs, no document opens and
//!   nothing is kept, so a wrong log can say what is not so: that it holds is what `file.log.check` says.
//! - **What is not known is null** and is never a guess: everything of a file that does not read, and why it does not only
//!   the check says; what a 0.4 or an MPUlt log has no word for; the time of a 1.0 log, which has none; and the steps of a
//!   line that goes on from an imported solve, whose own steps the log does not have.
//! - `steps` and `turns` are those of the last solve on the line to the saved state, counted as the record of a solve counts
//!   them (`c600-command/src/layer/solve_record.rs`): the scramble is none, a partial undo leaves the rest of its step, and
//!   after a return to a mark the line goes on from there. A turn with Jumble on is one, and a crossing and an exit are none.
//! - `puzzle` is `jumble-on` where Jumble was on in that solve, as the record of a solve says it.
use super::*;
use c600_command::layer::marks::RESTORE_ROW;
use c600_command::macros::MACRO_PREFIX;
use c600_command::workspace::RecordWrite;
use c600_command::{LOG_IMPORT_ROW, SCRAMBLE_ROW};
use c600_kernel::Puzzle;
use c600_log::jumble::{JumbleAct, JumbleStep};
use c600_log::{notebooks, DocumentIdentity};

/// The rows whose commit begins another solve, beside a scramble's and an import's.
const BEGINS: [&str; 3] = ["session.new", "session.reset", "session.practice"];
/// The row that commits the draft, and so a scramble that stands in it.
const EXECUTE: &str = "operation.execute";
/// How the words begin that the note of a scramble's commit has in a log of this program ([`scrambled`]).
const SCRAMBLE: &str = "scramble ";
/// How the assistance of a scramble's commit begins in a log that was imported (`c600-log/src/mpult.rs`, and 0.4 itself).
const SCRAMBLED: &str = "recorded-scramble";

/// `None` is not known.
#[derive(Default)]
struct Summary {
    steps: Option<u64>,
    turns: Option<u64>,
    seconds: Option<u64>,
    /// The names of the scripts that it holds, each once.
    scripts: Option<Vec<String>>,
    /// How many macros it holds.
    macros: Option<u64>,
    /// How many notebooks it has for an import, and how many pictures with them. Not known where this build does not read
    /// them, and then `unread` has their name.
    notebooks: Option<(u64, u64)>,
    puzzle: Option<&'static str>,
    /// How many of the solver's own texts it says that it left out.
    left_out: Option<u64>,
    /// The extensions that this build does not read. A log of another program has none.
    unread: Option<Vec<String>>,
}

pub(super) fn summary(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let format = format_of(file);
    let format = format.ok_or_else(|| Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a log")))?;
    let (files, model) = held.with(|store| Ok((store.files.clone(), store.model.clone())))?;
    let bytes = files.read_most(file, most(file))?;
    let read = match format {
        LogFormat::Log => of_log(&model.kernel, &bytes),
        LogFormat::C600 => of_c600(&model.kernel, &bytes),
        LogFormat::Mpult => of_mpult(&model, &bytes),
    };
    // A log that this build refuses for an extension that it must read has the extension's name.
    let refused = || (format == LogFormat::Log).then(|| extensions(&bytes)).flatten();
    let says = read.unwrap_or_else(|| Summary { unread: refused(), ..Summary::default() });
    let at = (file.to_owned(), sha256_hex(&bytes));
    let number = |n: Option<u64>| n.and_then(|n| i64::try_from(n).ok()).map_or(Value::Null, Value::Int);
    let texts = |all: Option<Vec<String>>| {
        all.map_or(Value::Null, |all| Value::Array(all.into_iter().map(Value::String).collect()))
    };
    let ended = |check: &Check| {
        json::object([("passed", Value::Bool(check.passed)), ("problems", number(Some(check.problems as u64)))])
    };
    let checked = held.with(|store| Ok(store.checks.get(&at).map_or(Value::Null, ended)))?;
    Ok(json::object([
        ("sha256", text(&at.1)),
        ("steps", number(says.steps)),
        ("turns", number(says.turns)),
        ("seconds", number(says.seconds)),
        ("scripts", texts(says.scripts)),
        ("macros", number(says.macros)),
        ("notebooks", number(says.notebooks.map(|(notebooks, _)| notebooks))),
        ("pictures", number(says.notebooks.map(|(_, pictures)| pictures))),
        ("puzzle", says.puzzle.map_or(Value::Null, text)),
        ("left_out", number(says.left_out)),
        ("checked", checked),
        ("unread", texts(says.unread)),
    ]))
}

/// The extensions of a log that does not read, but for those that this build knows. `None` where nothing in it says them.
fn extensions(bytes: &[u8]) -> Option<Vec<String>> {
    let record = c600_log::wire::decode(bytes).ok()?;
    let names = record.get("extensions")?.as_array()?.iter().filter_map(|one| one.get("name")?.as_str());
    Some(names.filter(|name| *name != notebooks::NAME).map(str::to_owned).collect())
}

fn of_c600(kernel: &Kernel, bytes: &[u8]) -> Option<Summary> {
    let work = c600::work(kernel, bytes).ok()?;
    let (steps, turns) = (Some(work.transactions), work.letters);
    Some(Summary { steps, turns, puzzle: Some(PLAIN), unread: Some(Vec::new()), ..Summary::default() })
}

/// An MPUlt log reads only through the host's native profile.
fn of_mpult(model: &Model, bytes: &[u8]) -> Option<Summary> {
    let work = mpult::work(&model.kernel, model.profile.as_ref()?, bytes).ok()?;
    // An export of a solve whose time is not known has the timer 0.
    let seconds = (work.timer > 0).then_some(work.timer / 1000);
    let (steps, turns) = (Some(work.moves), Some(work.letters));
    Some(Summary { steps, turns, seconds, puzzle: Some(PLAIN), unread: Some(Vec::new()), ..Summary::default() })
}

const PLAIN: &str = "jumble-off";
const JUMBLED: &str = "jumble-on";

fn of_log(kernel: &Kernel, bytes: &[u8]) -> Option<Summary> {
    let log = c600_log::read(bytes).ok()?;
    let mut says = Summary {
        puzzle: match log.identity.puzzle {
            Puzzle::Jumbling => Some(JUMBLED),
            Puzzle::Full => (log.identity == kernel.identity()).then_some(PLAIN),
        },
        left_out: log.workspace.get("left_out").and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok()),
        ..Summary::default()
    };
    let solve = solve(kernel, &log);
    // Jumble can have been on in the solve only where it was on at all.
    says.puzzle = says.puzzle.filter(|_| solve.is_some() || log.solve.jumble.is_none());
    let solve = solve.unwrap_or_default();
    if solve.jumbled {
        says.puzzle = Some(JUMBLED);
    }
    if let Some(steps) = solve.steps {
        (says.steps, says.turns) = (Some(steps.len() as u64), Some(steps.iter().sum()));
    }

    let mut unread: Vec<String> = log.extensions.iter().map(|extension| extension.name.clone()).collect();
    let mut carried = Vec::new();
    match notebooks::read(&log) {
        Ok(notebooks::Held::None) => says.notebooks = Some((0, 0)),
        Ok(notebooks::Held::Here(all)) => {
            let pictures = all.iter().map(|one| one.pictures.len() as u64).sum();
            says.notebooks = Some((all.len() as u64, pictures));
            carried = all;
            unread.retain(|name| name != notebooks::NAME);
        }
        _ => {}
    }
    says.unread = Some(unread);
    let mut scripts: Vec<String> = log.scripts.iter().map(|script| script.name.clone()).collect();
    for document in &log.documents {
        let (DocumentIdentity::Path(name) | DocumentIdentity::Untitled(name)) = &document.identity;
        match DocumentKind::named(&document.kind) {
            Some(DocumentKind::Script) => {
                // The name of the file, and not of the folder that it was in.
                let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
                scripts.push(name.strip_suffix(SCRIPT_SUFFIX).unwrap_or(name).to_owned());
            }
            Some(DocumentKind::Notebook) => scripts.extend(modules(&document.contents)),
            _ => {}
        }
    }
    scripts.extend(carried.iter().flat_map(|notebook| modules(notebook.text.as_bytes())));
    let mut seen = BTreeSet::new();
    scripts.retain(|name| seen.insert(name.clone()));
    says.scripts = Some(scripts);

    says.macros = Some(records(&log).iter().filter(|name| name.starts_with(MACRO_PREFIX)).count() as u64);
    Some(says)
}

/// The records that stand in `log` at the saved state, by their names, with the macros that it lists for themselves.
pub(super) fn records(log: &Log) -> BTreeSet<String> {
    let mut records: BTreeSet<String> = log.macros.iter().map(|one| format!("{MACRO_PREFIX}{}", one.name)).collect();
    for write in log.line(log.saved.moves.as_deref()).into_iter().flat_map(|entry| writes(&entry.action).1) {
        match write.value {
            Some(_) => _ = records.insert(write.name),
            None => _ = records.remove(&write.name),
        }
    }
    records
}

/// The names of the scripts in a notebook. One that does not read has none that are known.
fn modules(contents: &[u8]) -> Vec<String> {
    let Ok(notebook) = notebook::read(contents) else { return Vec::new() };
    let module = |cell: &notebook::Cell| match &cell.body {
        notebook::Body::Script { module, .. } => Some(module.clone()),
        _ => None,
    };
    notebook.cells().iter().filter_map(module).collect()
}

/// The row of a workspace step, and the records that it wrote ([`session_log`]).
fn writes(action: &MoveAction) -> (Option<&str>, Vec<RecordWrite>) {
    let MoveAction::Workspace(step) = action else { return (None, Vec::new()) };
    let many = step.value.get("records").and_then(Value::as_array).into_iter().flatten();
    let all = many.chain(step.value.get("record")).filter_map(RecordWrite::from_json);
    (step.value.get("row").and_then(Value::as_str), all.collect())
}

/// The steps with Jumble on, the crossings and the exits, by their entries.
fn jumbled(log: &Log) -> BTreeMap<&str, &JumbleAct> {
    let steps = log.solve.jumble.iter().flat_map(|jumble| &jumble.steps);
    steps.map(|JumbleStep { entry, act }| (entry.as_str(), act)).collect()
}

/// The last solve on the line to the saved state.
#[derive(Default)]
struct Solve {
    /// The turns of each step that stands in it, or `None` where the log does not say.
    steps: Option<Vec<u64>>,
    /// Whether Jumble was on in it.
    jumbled: bool,
}

/// The last solve on the line to the saved state, or `None` where the log does not say which steps lead there.
fn solve(kernel: &Kernel, log: &Log) -> Option<Solve> {
    let jumbled = jumbled(log);
    let (line, scrambles) = (line(kernel, log, &jumbled)?, scrambles(kernel, log));
    let new = || Solve { steps: Some(Vec::new()), jumbled: false };
    let mut solve = new();
    for entry in line {
        let (row, _) = writes(&entry.action);
        let begins = row.is_some_and(|row| BEGINS.contains(&row));
        match (&entry.action, jumbled.get(entry.id.as_str())) {
            (_, Some(JumbleAct::Off(_))) => {}
            (_, Some(act)) => {
                let turn = if let JumbleAct::Turn(turn) = act { Some(turn) } else { None };
                if begins || turn.is_some_and(|turn| turn.scramble.is_some()) {
                    solve = new();
                } else if let (Some(turn), Some(steps)) = (turn, &mut solve.steps) {
                    steps.push(turn.rotations.len() as u64);
                }
                solve.jumbled = true;
            }
            (MoveAction::Commit(commit), None) => {
                let (turns, row) = (commit.primitive_count, commit.name.as_str());
                let scramble = commit.assistance.starts_with(SCRAMBLED)
                    || says_scramble(commit)
                    || scrambles.contains(entry.id.as_str());
                if row == LOG_IMPORT_ROW {
                    solve = Solve::default();
                } else if row == PARTIAL_UNDO_ROW {
                    let last = solve.steps.as_ref().and_then(|steps| steps.last().copied());
                    solve.steps = shortened(solve.steps, last.and_then(|last| last.checked_sub(turns)));
                } else if scramble || BEGINS.contains(&row) {
                    solve = new();
                } else if let Some(steps) = solve.steps.as_mut().filter(|_| turns > 0) {
                    steps.push(turns);
                }
            }
            (MoveAction::PartialUndo(undo), None) => solve.steps = shortened(solve.steps, Some(undo.keep)),
            // A reset with everything at home turns nothing, and begins a solve all the same.
            (MoveAction::Workspace(_), None) if begins => solve = new(),
            (MoveAction::Workspace(_) | MoveAction::Cursor(_), None) => {}
        }
    }
    Some(solve)
}

/// What the note of the commit `t` of the word `letters` says when that word is one which `session.scramble` put in the draft
/// and which stands there still, among the records `stands`: `scramble c600-scramble-1 of 1000 turns, seed 5`.
pub(super) fn scrambled(stands: &BTreeMap<&str, &RecordWrite>, t: &Transaction, letters: &[i32]) -> Option<String> {
    let values = stands.values().filter(|_| t.row == EXECUTE).filter_map(|write| write.value.as_ref());
    let staged = values.filter(|value| {
        value.provenance.strip_prefix(SCRAMBLE_ROW).is_some_and(|rest| rest.starts_with('/'))
            && word(&value.payload).is_some_and(|word| word == letters)
    });
    let made = staged.filter_map(|value| value.payload.get("parts")?.as_array()?.first()?.get("scramble")).next()?;
    let (generator, seed) = (made.get("generator")?.as_str()?, made.get("seed")?.as_i64()?);
    Some(format!("{SCRAMBLE}{generator} of {} turns, seed {seed}", letters.len()))
}

/// Whether the note of `commit` has the words of [`scrambled`] for just its number of turns.
fn says_scramble(commit: &Commit) -> bool {
    let says = |part: &str| {
        let (generator, rest) = part.strip_prefix(SCRAMBLE)?.split_once(" of ")?;
        let (turns, seed) = rest.split_once(" turns, seed ")?;
        let whole = !generator.contains(' ') && seed.parse::<u64>().is_ok();
        (whole && turns.parse::<u64>() == Ok(commit.primitive_count)).then_some(())
    };
    commit.name == EXECUTE && commit.note.split("; ").any(|part| says(part).is_some())
}

/// The commits of a log whose steps have the draft, as an earlier build wrote it: those whose word is that of a scramble which
/// stands in the draft where they are made. What stands there is what the nodes above one wrote: a return to a mark takes
/// none of it back, unlike the line of the steps ([`line`]).
fn scrambles<'a>(kernel: &Kernel, log: &'a Log) -> BTreeSet<&'a str> {
    type Standing = Arc<BTreeMap<String, Vec<i32>>>;
    let mut standing: BTreeMap<&str, Standing> = BTreeMap::new();
    let mut found = BTreeSet::new();
    for entry in log.moves.iter().filter(|entry| entry.action.is_node()) {
        let above = entry.action.parent().flatten().and_then(|above| standing.get(above));
        let mut here = above.cloned().unwrap_or_default();
        let (row, writes) = writes(&entry.action);
        for write in writes {
            // The record of a phase of the draft, and the scramble that this action put there.
            match write.value.as_ref().filter(|_| row == Some(SCRAMBLE_ROW)).and_then(|value| word(&value.payload)) {
                Some(word) => _ = Arc::make_mut(&mut here).insert(write.name, word),
                None if here.contains_key(&write.name) => _ = Arc::make_mut(&mut here).remove(&write.name),
                None => {}
            }
        }
        match &entry.action {
            MoveAction::Commit(commit) if commit.name == EXECUTE && !here.is_empty() => {
                let made = kernel.recipe(&commit.recipe).and_then(|recipe| kernel.letters(&recipe));
                if made.is_ok_and(|made| here.values().any(|word| *word == made)) {
                    found.insert(entry.id.as_str());
                }
            }
            _ => {}
        }
        standing.insert(&entry.id, here);
    }
    found
}

/// `steps` with only `keep` turns of the last one, which a partial undo went back in.
fn shortened(steps: Option<Vec<u64>>, keep: Option<u64>) -> Option<Vec<u64>> {
    let (mut steps, keep) = (steps?, keep?);
    let last = steps.pop().filter(|last| keep <= *last)?;
    steps.extend(Some(keep.min(last)).filter(|&keep| keep > 0));
    Some(steps)
}

/// The word of the scramble that a phase of the draft holds.
fn word(phase: &Value) -> Option<Vec<i32>> {
    let part = phase.get("parts")?.as_array()?.first()?;
    part.get("scramble")?;
    part.get("letters")?.as_array()?.iter().map(|letter| i32::try_from(letter.as_i64()?).ok()).collect()
}

/// The nodes that lead to the saved state. A return to a mark is none of them: the line goes on from the step that led to the
/// state it returned to. The log does not have the mark, so that is not known where more than one step did.
fn line<'a>(kernel: &Kernel, log: &'a Log, jumbled: &BTreeMap<&str, &'a JumbleAct>) -> Option<Vec<&'a MoveEntry>> {
    let (mut nodes, mut led) = (BTreeMap::new(), BTreeMap::<&str, Vec<Option<&str>>>::new());
    let start = match &log.start {
        Start::Solved => kernel.solved().digest().to_owned(),
        Start::Labels(labels) => kernel.state_from_labels(labels.clone())?.digest().to_owned(),
    };
    led.entry(start.as_str()).or_default().push(None);
    let mut line = Vec::new();
    for (index, entry) in log.moves.iter().enumerate().filter(|(_, entry)| entry.action.is_node()) {
        let mut before = entry.action.parent().flatten();
        let mut returned = false;
        let led_to = match &entry.action {
            MoveAction::Commit(commit) => Some((commit.name.as_str(), commit.post.as_str())),
            action => jumbled.get(entry.id.as_str()).map(|act| (writes(action).0.unwrap_or(""), act.states()[1])),
        };
        if let Some((row, post)) = led_to {
            returned = row == RESTORE_ROW;
            if returned {
                // `Err` where nobody can say.
                match led.get(post).map(Vec::as_slice) {
                    Some([one]) => before = *one,
                    _ => {
                        nodes.insert(entry.id.as_str(), (index, entry, returned, Err(())));
                        continue;
                    }
                }
            } else {
                led.entry(post).or_default().push(Some(&entry.id));
            }
        }
        nodes.insert(entry.id.as_str(), (index, entry, returned, Ok(before)));
    }
    let (mut at, mut last) = (log.saved.moves.as_deref(), usize::MAX);
    while let Some(id) = at {
        let (index, entry, returned, before) = nodes.get(id)?;
        // Every step goes back in the file, so this ends.
        (*index < last).then_some(())?;
        last = *index;
        at = (*before).ok()?;
        line.extend((!returned).then_some(*entry));
    }
    line.reverse();
    Some(line)
}
