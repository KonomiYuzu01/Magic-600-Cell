//! The record of a solve as a file of the solver's (K2 SM-11, `file.solve.record.export`; draft): one JSON document that a
//! person reads too, with a line for each field and each row of a list.
//!
//! - It is made whole when its row is admitted, and the document service only writes it. So it is of that moment, whatever
//!   the solver does while the job waits, and it changes nothing of the session.
//! - It has the fields that this file writes and no other. Of what the solver typed it has nothing but the words that stand
//!   and the names of the macros, and those only with `words`: [`Made::texts`] counts both. A day is all that it says of a
//!   time. Null is what the record does not know, as in [`super::solve_record`].
//! - `solve` is the number of the step that began the solve, and an orbit that was never mixed in it has that one. `of` is
//!   `solve`, or `step` for the stretch after the finishing step `after` up to the step `step`. Only the file of a solve
//!   has `solved`, whether every label is at home, and then `step` is the one that did it.
//! - `turns` are those of the line that the record is of, and `tried` those that only other lines have: in the file of a
//!   step, those that were tried in the place of a step of the stretch. A file of a build before that field has no such line.
//! - `macros` lists at most ten, and `macros_omitted` says how many more there are. A file of a build before that field has
//!   no such line: when it lists ten macros, it does not say whether there were others.
//! - `orbits` are in the rail's order; one without a `step` is not finished. `state` is the digest of the last state.

use super::solve_record::{number, or_null, text, CompletionRecordRef, Counted};
use super::*;
use c600_kernel::{ORBITS, PUZZLE_NAME};

use crate::documents::Made;
use crate::tree::Counts;

/// The orbits as the rail has them: by their stages in `assets/seed_atlas.json`.
const RAIL: [usize; ORBITS] = [
    6, 0, 17, 15, 2, 22, 21, 8, 23, 9, 29, 25, 13, 11, 10, 34, 28, 26, 24, 16, 14, 12, 3, 33, 32, 31, 30, 27, 20, 19,
    18, 7, 5, 4, 1,
];

/// The name to propose for the file of a record that ends at `utc`: neutral, and without a time of day.
pub(super) fn file_name(utc: Option<&str>) -> String {
    let day = utc.and_then(|utc| utc.get(..10)).map(|day| format!("-{day}"));
    format!("600-cell-solve{}.json", day.unwrap_or_default())
}

fn quoted(said: &str) -> String {
    let mut out = String::from('"');
    for c in said.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out + "\""
}

/// `value` on one line, with its texts in the letters that the solver wrote.
fn line(value: &Value) -> String {
    match value {
        Value::String(said) => quoted(said),
        Value::Object(fields) => {
            let fields: Vec<String> =
                fields.iter().map(|(name, value)| format!("\"{name}\": {}", line(value))).collect();
            format!("{{{}}}", fields.join(", "))
        }
        plain => plain.canonical(),
    }
}

pub(super) fn document(fields: &[(&str, Value)]) -> String {
    let fields: Vec<String> = fields
        .iter()
        .map(|(name, value)| match value.as_array() {
            Some(rows) if !rows.is_empty() => {
                let rows: Vec<String> = rows.iter().map(|row| format!("    {}", line(row))).collect();
                format!("  \"{name}\": [\n{}\n  ]", rows.join(",\n"))
            }
            _ => format!("  \"{name}\": {}", line(value)),
        })
        .collect();
    format!("{{\n{}\n}}\n", fields.join(",\n"))
}

impl<S: Store> CommandLayer<S> {
    /// The record in `args`, of a solve or of a step that orbits are finished since. Words alone make no stretch.
    pub(super) fn filed(&self, args: &Value) -> Result<CompletionRecordRef, Error> {
        let at = args.get("record").and_then(CompletionRecordRef::from_json);
        let at = at.filter(|at| at.entry.is_none() || self.count_of(*at).is_some());
        let at =
            at.ok_or_else(|| Error::new(code::REVISION_GONE, "no orbit of the solve is finished since this step"))?;
        self.on_record(at).map(|()| at)
    }

    /// The digest of the last state of the record `of`, or of its stretch up to `entry`.
    fn last_state(&self, of: &Counted, entry: Option<u64>) -> Option<&str> {
        let within = |step: &u64| {
            let inside = |node: &Node| node.partial.is_some_and(|(inside, _)| Some(inside) == entry);
            entry.is_none_or(|entry| *step <= entry) || self.nodes.get(step).is_some_and(inside)
        };
        let way = self.lines.tree.way_to(of.at.step);
        way.iter().rfind(|step| within(step)).and_then(|step| self.nodes.get(step)).map(|node| node.digest.as_str())
    }

    /// The file of the record in `args`.
    pub(super) fn record_file(&self, args: &Value) -> Result<Made, Error> {
        let at @ CompletionRecordRef { solve, entry } = self.filed(args)?;
        let chosen = args.get("words") == Some(&Value::Bool(true));
        let read = self.solve_record(solve)?;
        let get = |name: &str| read.get(name).cloned().unwrap_or(Value::Null);
        let day = |order: u64| or_null(self.utc_of(solve, order).and_then(|utc| utc.get(..10)).map(text));

        let (of, members) = (self.count_of(at), self.orbit_members()?);
        let finished = of.as_ref().and_then(|of| of.finished.as_ref());
        let step = |orbit: usize| finished.and_then(|rows| rows[1 + orbit]).map(|step| step.max(solve));
        let after = entry.and_then(|entry| (0..ORBITS).filter_map(step).filter(|step| *step < entry).max());
        let after = after.unwrap_or(solve);
        let Counts { made: mut commits, mut tried } =
            of.as_ref().map(|of| self.lines.tree.counts(of.at)).unwrap_or_default();
        commits.retain(|order, _| *order > after && entry.is_none_or(|entry| *order <= entry));
        // What was tried after a step was tried in the place of the next one.
        tried.retain(|order, _| entry.is_none_or(|entry| (after..entry).contains(order)));
        let first = if entry.is_none() { Some(&solve) } else { commits.keys().next() };
        let last = of.as_ref().and(commits.keys().next_back().or(Some(&solve)));

        let orbits = RAIL.iter().filter(|orbit| entry.is_none() || step(**orbit) == entry).map(|&orbit| {
            json::object([
                ("date", step(orbit).map_or(Value::Null, day)),
                ("orbit", number(orbit as u64)),
                ("pieces", number(members[orbit].len() as u64)),
                ("step", or_null(step(orbit).map(number))),
            ])
        });
        let said = |entry: Option<u64>| {
            let words = self.words(&CompletionRecordRef { solve, entry }.record())?;
            let said = words.get("text").filter(|said| said.as_str() != Some(""))?;
            Some(json::object([("step", or_null(entry.map(number))), ("text", said.clone())]))
        };
        let words: Vec<Value> = match entry {
            Some(_) => said(entry).into_iter().collect(),
            None => std::iter::once(None).chain(self.worded(solve).into_iter().map(Some)).filter_map(said).collect(),
        };
        let work = self.work(solve, after, &commits, tried.values().sum(), chosen);
        // The macros are the only list in it.
        let names: usize = work.iter().filter_map(|(_, value)| value.as_array()).map(<[Value]>::len).sum();
        let texts = if chosen { words.len() + names } else { 0 };

        let mut fields = vec![
            ("format", text("c600-solve-record")),
            ("version", number(1)),
            ("practice", get("practice")),
            ("of", text(if entry.is_none() { "solve" } else { "step" })),
            ("solve", number(solve)),
        ];
        fields.extend(match entry {
            Some(entry) => vec![("after", number(after)), ("step", number(entry))],
            None => vec![
                ("solved", get("complete")),
                ("step", get("entry")),
                ("start", get("start")),
                ("unfinished", get("unfinished")),
            ],
        });
        let jumble = get("puzzle").as_str().map(|puzzle| Value::Bool(puzzle == "jumble-on"));
        fields.extend([
            ("puzzle", text(PUZZLE_NAME)),
            ("model", text(&self.kernel.identity().model_id)),
            ("jumble", or_null(jumble)),
            ("first", first.map_or(Value::Null, |order| day(*order))),
            ("last", last.map_or(Value::Null, |order| day(*order))),
        ]);
        fields.extend(work);
        fields.push(("orbits", Value::Array(orbits.collect())));
        fields.push(("state", or_null(of.and_then(|of| self.last_state(&of, entry)).map(text))));
        fields.extend(chosen.then_some(("words", Value::Array(words))));
        fields.push(("program", text(&crate::build())));
        Ok(Made { format: "solve-record", bytes: document(&fields).into_bytes(), holds: ("texts", texts) })
    }
}
