//! The language path (S1 to S7): lessons that are readings of recorded files, by the steps of
//! `docs/progress/1.0/glossary/learning-path.json`. Each "reads recorded instances only, at their recorded digests, and its
//! answer is a value the learner reads or checks", so such a level has no practice copy and needs no solve.
//!
//! [`read`] gives the parts of the files that the table names, and nothing else of them: some of these files hold words of
//! turns, which no lesson shows. A formula is shown as its brackets. A file that is not the recorded one is refused.
//! [`check`] works the answers out from the same files at that moment; no answer is stored.
//!
//! Two files are the model's own and are read from its folder; the others are built into the host.

use std::fs;
use std::path::Path;

use c600_kernel::json::{self, Value};

use super::deeds::Point;
use super::table::{lessons, Ask, Page, Reading, Shows};

/// The files of the repository that are built in. The command table is the one that the command layer runs by.
const BUILT_IN: [(&str, &[u8]); 7] = [
    (
        "research/jumbling/restoration/15-lowering-machine/results/runs/s7302-pstar.json",
        include_bytes!(
            "../../../../../research/jumbling/restoration/15-lowering-machine/results/runs/s7302-pstar.json"
        ),
    ),
    ("rust/c600-editor/tests/ct_ev3_05.rs", include_bytes!("../../../../../rust/c600-editor/tests/ct_ev3_05.rs")),
    (
        "docs/progress/1.0/principle-records/full_600_cell.json",
        include_bytes!("../../../../../docs/progress/1.0/principle-records/full_600_cell.json"),
    ),
    ("docs/progress/1.0/command-table.json", c600_command::table::H08.as_bytes()),
    ("research/jumbling/manual/02-descent.md", include_bytes!("../../../../../research/jumbling/manual/02-descent.md")),
    ("rust/c600-library/src/seeds.6cs", include_bytes!("../../../../../rust/c600-library/src/seeds.6cs")),
    (
        "docs/progress/1.0/principle-records/guarded_setups.json",
        include_bytes!("../../../../../docs/progress/1.0/principle-records/guarded_setups.json"),
    ),
];
/// The folder of the model in the repository; its files stand in the program's `assets`.
const ASSETS: &str = "assets/";
/// What stands for a turn in a formula.
const TURN: char = '·';

/// A file as a reading shows it.
#[derive(Debug)]
pub struct Seen {
    pub file: &'static str,
    /// The digest of its bytes now.
    pub sha256: String,
    /// What is shown: where it stands in the file, and the text there.
    pub rows: Vec<(String, String)>,
}

impl Seen {
    /// The text of the row `name`.
    fn row(&self, name: &str) -> Option<&str> {
        self.rows.iter().find(|(at, _)| at == name).map(|(_, text)| text.as_str())
    }

    fn number(&self, name: &str) -> Option<Value> {
        self.row(name)?.parse().ok().map(Value::Int)
    }

    /// The names in the list at the row `name`.
    fn list(&self, name: &str) -> Option<Vec<&str>> {
        let text = self.row(name)?;
        Some(if text == NONE { Vec::new() } else { text.split(", ").collect() })
    }

    /// The first row that holds `words`.
    fn line(&self, words: &str) -> Option<&str> {
        self.rows.iter().find(|(_, text)| text.contains(words)).map(|(_, text)| text.as_str())
    }
}

const NONE: &str = "none";

pub fn of(level: &str) -> Option<&'static Reading> {
    lessons().reading(level)
}

/// The pages of `reading`, with the model's files from `assets`.
pub fn read(reading: &'static Reading, assets: &Path) -> Result<Vec<Seen>, String> {
    reading.pages.iter().map(|page| seen(page, assets)).collect()
}

fn seen(page: &'static Page, assets: &Path) -> Result<Seen, String> {
    let file = page.file.as_str();
    let held;
    let bytes = match file.strip_prefix(ASSETS) {
        Some(name) => {
            held = fs::read(assets.join(name)).map_err(|e| format!("{file} does not read: {}", e.kind()))?;
            &held[..]
        }
        None => BUILT_IN.iter().find(|(name, _)| *name == file).ok_or(format!("{file} is not in this program"))?.1,
    };
    let sha256 = c600_digest::sha256_hex(bytes);
    if page.sha256.as_ref().is_some_and(|recorded| *recorded != sha256) {
        return Err(format!("{file} is another file than the recorded one"));
    }
    let shown = || -> Option<Vec<(String, String)>> {
        let (mut rows, mut parsed) = (Vec::new(), None);
        for show in &page.shows {
            match show {
                Shows::Digest => rows.push(("sha256".to_owned(), sha256.clone())),
                Shows::Lines { from, count } => {
                    let lines: Vec<&str> = std::str::from_utf8(bytes).ok()?.lines().collect();
                    let at = lines.iter().position(|line| line.contains(from.as_str()))?;
                    let lines = lines.iter().enumerate().skip(at).take(*count);
                    rows.extend(lines.map(|(at, line)| ((at + 1).to_string(), (*line).to_owned())));
                }
                Shows::Pointer(_) | Shows::Form(_) | Shows::Field { .. } => {
                    if parsed.is_none() {
                        parsed = Some(json::parse(bytes).ok()?);
                    }
                    rows.push(value(parsed.as_ref()?, show)?);
                }
            }
        }
        Some(rows)
    };
    let rows = shown().ok_or_else(|| format!("{file} has not the parts that the lesson shows"))?;
    Ok(Seen { file, sha256, rows })
}

fn value(file: &Value, show: &Shows) -> Option<(String, String)> {
    let at = |pointer: &str| {
        pointer.split('/').skip(1).try_fold(file, |value, part| match value {
            Value::Array(list) => list.get(part.parse::<usize>().ok()?),
            value => value.get(part),
        })
    };
    let name = |pointer: &str| pointer.trim_start_matches('/').to_owned();
    Some(match show {
        Shows::Pointer(pointer) => (name(pointer), plain(at(pointer)?)?),
        Shows::Form(pointer) => (name(pointer), shape(at(pointer)?.as_str()?)),
        Shows::Field { command, field } => {
            let named = |row: &&Value| row.get("id").and_then(Value::as_str) == Some(command);
            let row = file.get("commands")?.as_array()?.iter().find(named)?;
            (format!("{command}/{field}"), plain(row.get(field)?)?)
        }
        Shows::Lines { .. } | Shows::Digest => return None,
    })
}

/// A value as a reading shows it. An object is none: the table names the part of it.
fn plain(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => NONE.to_owned(),
        Value::Bool(yes) => yes.to_string(),
        Value::Int(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(list) if list.is_empty() => NONE.to_owned(),
        Value::Array(list) => list.iter().map(plain).collect::<Option<Vec<_>>>()?.join(", "),
        _ => return None,
    })
}

/// A formula without its turns and powers: `[[H0, T5'], T31]` is `[[·, ·], ·]`.
fn shape(formula: &str) -> String {
    let mut shape = String::new();
    for part in formula.chars() {
        match part {
            '[' | ']' | '(' | ')' | ',' | ' ' => shape.push(part),
            _ if shape.ends_with(TURN) => {}
            // A power and a prime belong to what stands before them.
            _ if shape.ends_with([']', ')']) => {}
            _ => shape.push(TURN),
        }
    }
    shape
}

/// What the pages of `level` answer to each of its questions.
fn answers(level: &str, pages: &[Seen]) -> Option<Vec<(&'static str, Value)>> {
    let text = |text: &str| Value::String(text.to_owned());
    let names = |names: Vec<&str>| Value::Array(names.into_iter().map(text).collect());
    let first = pages.first()?;
    Some(match level {
        "S1" => {
            let of = |name: &str| first.number(&format!("run/steps/3/families/R/{name}"));
            let exhausted = first.row("run/steps/3/families/R/exhausted")? == "true";
            let (through, found) = (of("exhaustive_through")?, of("candidates")?);
            // EVD.32 and EVD.33: a search that covered its set gives a finite instance, and one that stopped before gives no
            // negative over it.
            let word = |letters: i64| {
                let covered = exhausted || through.as_i64()? >= letters;
                let word = if covered || found.as_i64()? > 0 { "finite instance" } else { "not found within budget" };
                Some(text(word))
            };
            vec![
                ("phi", first.number("run/phi")?),
                ("beam", of("beam")?),
                ("depth", of("depth")?),
                ("exhausted", Value::Bool(exhausted)),
                ("word", word(3)?),
                ("scope", text("the words of family R that this search looked at, at this stop")),
                ("narrower", word(2)?),
                ("through", through),
                ("candidates", found),
            ]
        }
        "S2" => {
            // EV3.7: only a literal can be edited and read back. EV5.5: a fork inherits no evidence, and keeps the cited
            // statements as references.
            let body = |name: &str| {
                let at = first.rows.iter().position(|(_, line)| line.contains(name))?;
                first.rows.get(at + 1)?.1.trim().strip_prefix("return ")?.strip_suffix(';')
            };
            let literal = |name: &&str| body(name).is_some_and(|value| value.parse::<i64>().is_ok());
            let mut editable = ["default_layer", "drawn_size"].into_iter().filter(literal);
            let (parameter, None) = (editable.next()?, editable.next()) else { return None };
            vec![
                ("parameter", text(parameter)),
                ("value", Value::Int(body(parameter)?.parse().ok()?)),
                ("refused", text("its value is computed")),
                ("cites", text(pages.get(1)?.row("justification/1/evidence/path")?)),
                ("inherits", text("none of it")),
                ("keeps", text("references")),
            ]
        }
        "S3" => vec![
            ("kind", text(first.row("keymap.edit/kind")?)),
            ("gates", names(first.list("keymap.edit/gates")?)),
            ("undo", text(first.row("keymap.edit/undo")?)),
        ],
        "S4" => {
            let shape = first.row("26/formula")?;
            let form = match shape.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')) {
                Some(inner) if inner.contains('[') => "nested commutator",
                Some(_) => "commutator",
                None => "word",
            };
            let orbits = first.list("26/collateral")?.into_iter().map(|orbit| orbit.parse().ok().map(Value::Int));
            vec![
                ("length", first.number("26/seed_length")?),
                ("form", text(form)),
                ("orbits", Value::Array(orbits.collect::<Option<_>>()?)),
            ]
        }
        "S5" => {
            let given = first.line("none is aligned")?;
            let before =
                |word: &str| -> Option<i64> { given.split_once(word)?.0.trim_end().rsplit(' ').next()?.parse().ok() };
            let (inside, outside) = (before("faces on its cut inside")?, before("outside")?);
            // N_c counts both sides, less twice the aligned pairs, of which there are none; the floor is their difference.
            vec![("count", Value::Int(inside + outside)), ("floor", Value::Int((inside - outside).abs()))]
        }
        "S6" => {
            let listed = |words: &str, before: &str| {
                let list = first.line(words)?.rsplit_once(before)?.1.split_once(']')?.0;
                Some(names(list.split(',').map(str::trim).filter(|name| !name.is_empty()).collect()))
            };
            vec![
                ("capabilities", listed("module seeds", "requires [")?),
                ("effects", listed("fn stage_order", "effects [")?),
            ]
        }
        "S7" => vec![
            ("match", Value::Bool(first.row("justification/0/evidence/sha256")? == pages.get(1)?.sha256)),
            ("shows", text("these are the cited bytes")),
        ],
        _ => return None,
    })
}

/// Whether `said` is the answer `right` in the form of `ask`.
fn says(ask: &Ask, said: &Value, right: &Value) -> bool {
    match ask.form.as_str() {
        "text" => said.as_str().map(str::trim) == right.as_str(),
        "choices" | "orbits" => {
            let (Some(said), Some(right)) = (said.as_array(), right.as_array()) else { return false };
            said.len() == right.len() && right.iter().all(|one| said.contains(one))
        }
        _ => said == right,
    }
}

/// Checks the answers of `reading` against its files, question by question.
pub fn check(reading: &'static Reading, assets: &Path, answer: &Value) -> Result<Vec<Point>, String> {
    let pages = read(reading, assets)?;
    let right = answers(&reading.level, &pages);
    let right = right.ok_or_else(|| format!("the files of {} do not answer it", reading.level))?;
    let point = |ask: &'static Ask| {
        let right = &right.iter().find(|(name, _)| *name == ask.name)?.1;
        let (done, says) = match answer.get(&ask.name) {
            None => (false, "This is not answered yet."),
            Some(said) if says(ask, said, right) => (true, "The files show this."),
            Some(_) => (false, "The files do not show this."),
        };
        Some(Point { name: &ask.name, done, says: says.to_owned() })
    };
    let points = reading.asks.iter().map(point).collect::<Option<_>>();
    points.ok_or_else(|| format!("the files of {} do not answer it", reading.level))
}
