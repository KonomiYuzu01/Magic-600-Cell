//! The ends of a session's last runs, for the window's Console ([`super::m6h_program_ends`]). The newest run and the last valid
//! result say what stands now: a run that waited starts in the call that takes the end of the one before it, so no look at them
//! need ever find that end. Here each end stays under a number that rises by one, and the window asks for those that it has not.

use std::collections::VecDeque;

use c600_command::Error as LayerError;
use c600_kernel::json::{self, Value as Json};

use super::inputs::{filled_json, Filled};
use super::{shares_json, text, words, Installed};
use crate::services::place_of;

/// How many ends are kept, and how many bytes of what their runs left.
pub(super) const KEPT: usize = 32;
pub(super) const BYTES: usize = 2 << 20;

/// What a run left: a text as itself, and any other value as canonical JSON.
#[derive(Default)]
pub(super) struct Left {
    text: bool,
    kept: String,
    /// How many bytes of it are gone.
    cut: usize,
}

impl Left {
    /// Of a run's output, made on the run's thread, since it may be long.
    pub(super) fn of(output: &str) -> Left {
        let output = output.trim_end();
        let (text, kept) = match json::parse(output.as_bytes()) {
            Ok(Json::String(text)) => (true, text),
            _ => (false, output.to_owned()),
        };
        let mut left = Left { text, kept, cut: 0 };
        left.shorten(BYTES);
        left
    }

    /// Leaves at most `room` bytes: the last whole lines of a text, and the beginning of another value.
    fn shorten(&mut self, room: usize) {
        let before = self.kept.len();
        if before <= room {
            return;
        }
        self.kept = if self.text {
            let last = &self.kept[self.kept.ceil_char_boundary(before - room)..];
            last.split_once('\n').map_or(last, |(_, lines)| if lines.is_empty() { last } else { lines }).to_owned()
        } else {
            self.kept[..self.kept.floor_char_boundary(room)].to_owned()
        };
        self.cut += before - self.kept.len();
    }
}

/// How a run ended.
pub(super) struct End {
    pub job: u64,
    pub program: Installed,
    /// The name that the program's script had when the run started; `None` while it was untitled or open nowhere.
    pub script: Option<String>,
    /// The inputs that the solver gave it, and whether the turning of a control started it.
    pub filled: Filled,
    pub control: bool,
    /// The shares of steps and of time that the solver gave it.
    pub shares: [u64; 2],
    pub status: &'static str,
    pub left: Left,
    /// Why the run failed or is void, or why what it left is no preview.
    pub why: Option<LayerError>,
}

impl End {
    fn answer(&self, number: u64) -> Json {
        let (code, detail) = words(self.why.as_ref());
        let named = |name: &Option<String>| name.clone().map_or(Json::Null, Json::String);
        let left = &self.left;
        let (document, cell) = self.program.document.as_deref().map(place_of).unzip();
        let mut answer = json::object([
            ("number", Json::Int(number as i64)),
            ("job", Json::Int(self.job as i64)),
            ("module", text(self.program.module.clone())),
            ("entry", text(self.program.entry.clone())),
            ("document", document.map_or(Json::Null, text)),
            ("script", named(&self.script)),
            ("inputs", filled_json(&self.filled)),
            ("control", Json::Bool(self.control)),
            ("shares", shares_json(self.shares)),
            ("status", text(self.status)),
            ("output", text(if left.text { text(left.kept.clone()).canonical() } else { left.kept.clone() })),
            ("type", named(&self.program.returns)),
            ("cut", Json::Int(left.cut as i64)),
            ("code", code),
            ("detail", detail),
        ]);
        if let (Json::Object(fields), Some(cell)) = (&mut answer, cell.flatten()) {
            fields.insert("cell".to_owned(), text(cell));
        }
        answer
    }
}

/// The last ends of one session, the oldest first.
#[derive(Default)]
pub(super) struct Ends {
    kept: VecDeque<End>,
    /// The number of the newest one: how many runs of the session have ended.
    last: u64,
}

impl Ends {
    pub(super) fn push(&mut self, end: End) {
        self.last += 1;
        self.kept.push_back(end);
        if self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        let mut over = self.kept.iter().map(|end| end.left.kept.len()).sum::<usize>().saturating_sub(BYTES);
        // The oldest first; the newest alone is within the bound.
        for End { left, .. } in &mut self.kept {
            let before = left.kept.len();
            left.shorten(before.saturating_sub(over));
            over = over.saturating_sub(before - left.kept.len());
        }
    }

    /// What the run `job` asked of the shell was refused after its end, with the reason `why`.
    pub(super) fn refused(&mut self, job: u64, why: &LayerError) {
        if let Some(end) = self.kept.iter_mut().find(|end| end.job == job) {
            end.why = Some(why.clone());
        }
    }

    /// The shares that the run `job` had, when its end is kept.
    pub(super) fn of(&self, job: u64) -> Option<[u64; 2]> {
        self.kept.iter().find(|end| end.job == job).map(|end| end.shares)
    }

    /// The ends after the number `after`.
    pub(super) fn after(&self, after: u64) -> Json {
        let first = self.last - self.kept.len() as u64 + 1;
        let numbered = (first..).zip(&self.kept).filter(|(number, _)| *number > after);
        Json::Array(numbered.map(|(number, end)| end.answer(number)).collect())
    }
}
