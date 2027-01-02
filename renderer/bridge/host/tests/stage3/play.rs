//! One entry's place: a copy of the context's solve, opened anew, and the steps that lead to the entry's start.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_kernel::json::{self, Value};
use c600_shell_host::filters::m6h_filter_prepare;
use c600_shell_host::fixture;
use c600_shell_host::preview::m6h_preview_build;

use crate::samples::live;
use crate::stand::{checkout, menu, word, Broken, Stand};

/// The solve of an entry, the documents beside it and what the steps before it answered.
pub struct Place {
    pub folder: PathBuf,
    /// Where the context's solve lies that this one is a copy of.
    pub from: PathBuf,
    /// What the steps that made the context's solve answered, by their names.
    pub template: Value,
    pub answers: BTreeMap<String, Value>,
    /// The status that the context's solve was made with.
    pub made: Value,
    /// Whether no solve is open here; the arguments that only an open one has then come from `made`.
    pub without: bool,
}

impl Place {
    pub fn solve(&self) -> PathBuf {
        self.folder.join("solve")
    }

    pub fn docs(&self) -> PathBuf {
        self.folder.join("docs")
    }

    /// `value` with its open places filled from what `stand` holds now.
    pub fn live(&self, stand: &Stand, value: &Value) -> Result<Value, String> {
        let known = json::object([
            ("status", if self.without { self.made.clone() } else { stand.status() }),
            ("made", self.made.clone()),
            ("preview", stand.preview_state()),
            ("filters", stand.filters()),
            ("jobs", stand.jobs()),
            ("template", self.template.clone()),
            ("answers", Value::Object(self.answers.clone())),
        ]);
        live(value, &known, &self.folder)
    }

    /// Does the steps in their order; each has to succeed.
    pub fn steps(&mut self, stand: &Stand, steps: &[Value]) -> Result<(), String> {
        steps.iter().try_for_each(|step| self.step(stand, step))
    }

    pub fn step(&mut self, stand: &Stand, step: &Value) -> Result<(), String> {
        let named = |name: &str| step.get("as").and_then(Value::as_str).unwrap_or(name).to_owned();
        let told = |Broken(code, why): Broken| format!("{}: {code}, {why}", step.canonical());
        if let Some(row) = step.get("row").and_then(Value::as_str) {
            let args = self.live(stand, step.get("args").unwrap_or(&json::object([])))?;
            let done = stand.done(row, args)?;
            self.answers.insert(named(row), done);
        } else if let Some(chord) = step.get("key").and_then(Value::as_str) {
            stand.press(chord);
        } else if let Some(letters) = step.get("word").and_then(Value::as_array) {
            let number = |letter: &Value, at: usize| Some(letter.as_array()?.get(at)?.as_i64()? as u32);
            let letters: Option<Vec<[u32; 2]>> = letters.iter().map(|l| Some([number(l, 0)?, number(l, 1)?])).collect();
            let letters = letters.ok_or("a word is a list of [cap, item]")?;
            // SAFETY: a live handle and readable pairs.
            stand.ok(unsafe { m6h_preview_build(stand.host, letters.as_ptr(), letters.len() as u32) }).map_err(told)?;
            self.answers.insert(named("word"), stand.answer());
            stand.settle();
        } else if let Some(request) = step.get("filter") {
            let request = request.canonical();
            // SAFETY: a live handle and readable bytes.
            stand.ok(unsafe { m6h_filter_prepare(stand.host, request.as_ptr(), request.len()) }).map_err(told)?;
            self.answers.insert(named("filter"), stand.answer());
        } else if let Some(request) = step.get("read") {
            let answer = stand.read(request).map_err(told)?;
            self.answers.insert(named("read"), answer);
        } else if step.get("present").is_some() {
            stand.present();
        } else if let Some(file) = step.get("file").and_then(Value::as_str) {
            let to = self.folder.join(file);
            std::fs::write(&to, word(step, "text")).map_err(|why| format!("{}: {why}", to.display()))?;
        } else if step.get("program").is_some() {
            stand.program()?;
        } else if let Some(turn) = step.get("lose") {
            let args = self.live(stand, step.get("args").unwrap_or(&json::object([])))?;
            self.lose(stand, turn.as_str().ok_or("a row is a text")?, &args)?;
        } else if let Some(name) = step.get("solve").and_then(Value::as_str) {
            // Another solve: the context's own, copied once more.
            let other = self.folder.join(name);
            copy(&self.from.join("solve"), &other)
                .and_then(|()| at_home(&other, &self.from, &self.folder))
                .map_err(|why| format!("the other solve: {why}"))?;
        } else if let Some(name) = step.get("fixture").and_then(Value::as_str) {
            practice(&self.folder.join(name))?;
        } else {
            return Err(format!("the player has no step {}", step.canonical()));
        }
        Ok(())
    }
}

impl Place {
    /// Sends `row` while its journal cannot be written nor cut back, so that nobody can say whether it landed: the solve goes
    /// into read-only recovery. The journal itself is whole again afterwards.
    fn lose(&self, stand: &Stand, row: &str, args: &Value) -> Result<(), String> {
        let (journal, aside) = (self.solve().join("journal"), self.solve().join("journal.aside"));
        std::fs::rename(&journal, &aside).map_err(|why| why.to_string())?;
        std::fs::create_dir(&journal).map_err(|why| why.to_string())?;
        let after = stand.latest();
        let sent = stand.send(row, args);
        std::fs::remove_dir(&journal).map_err(|why| why.to_string())?;
        std::fs::rename(&aside, &journal).map_err(|why| why.to_string())?;
        let outcome = stand.receipts(after).last().map(|receipt| word(receipt, "outcome"));
        if outcome.as_deref() != Some("unknown") {
            return Err(format!("the lost commit is {outcome:?} and not unknown: {sent:?}"));
        }
        stand.settle();
        Ok(())
    }
}

/// Makes the start of a practice solve in the new folder `out`.
fn practice(out: &Path) -> Result<(), String> {
    let assets = checkout().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).map_err(|why| format!("{why:?}"))?);
    fixture::write(kernel, &assets, &menu(), out, &["KeyJ"]).map(|_| ())
}

/// Lets the copy `solve` find its documents beside it in `to` and not in `from`, where the solve that it is a copy of has
/// them: a solve keeps the whole paths of their folders, and a name means the same folder at every sitting.
pub fn at_home(solve: &Path, from: &Path, to: &Path) -> std::io::Result<()> {
    let places = solve.join("saves").join("places.json");
    if !places.exists() {
        return Ok(());
    }
    let inner = |path: &Path| crate::stand::path(path).canonical().trim_matches('"').to_owned();
    // The program takes a real path alone for the folder of a name.
    let to = &std::fs::canonicalize(to)?;
    let mut kept = std::fs::read_to_string(&places)?;
    for from in [std::fs::canonicalize(from)?, from.to_owned()] {
        kept = kept.replace(&inner(&from), &inner(to));
    }
    std::fs::write(places, kept)
}

pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}
