//! One entry's place: a copy of the context's solve, opened anew, and the steps that lead to the entry's start.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_kernel::json::{self, Value};
use c600_shell_host::filters::{m6h_filter_prepare, m6h_filters};
use c600_shell_host::fixture;
use c600_shell_host::preview::m6h_preview_build;
use c600_shell_host::readings::m6h_solve_read;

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
        // SAFETY: a live handle.
        let filters = stand.ok(unsafe { m6h_filters(stand.host) }).map_or(Value::Null, |()| stand.answer());
        let known = json::object([
            ("status", stand.status()),
            ("preview", stand.preview_state()),
            ("filters", filters),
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
            let request = request.canonical();
            // SAFETY: a live handle and readable bytes.
            stand.ok(unsafe { m6h_solve_read(stand.host, request.as_ptr(), request.len()) }).map_err(told)?;
            self.answers.insert(named("read"), stand.answer());
        } else if step.get("present").is_some() {
            stand.present();
        } else if let Some(file) = step.get("file").and_then(Value::as_str) {
            let to = self.folder.join(file);
            std::fs::write(&to, word(step, "text")).map_err(|why| format!("{}: {why}", to.display()))?;
        } else if let Some(name) = step.get("solve").and_then(Value::as_str) {
            // Another solve: the context's own, copied once more.
            copy(&self.from.join("solve"), &self.folder.join(name)).map_err(|why| format!("the other solve: {why}"))?;
        } else if let Some(name) = step.get("fixture").and_then(Value::as_str) {
            practice(&self.folder.join(name))?;
        } else {
            return Err(format!("the player has no step {}", step.canonical()));
        }
        Ok(())
    }
}

/// Makes the start of a practice solve in the new folder `out`.
fn practice(out: &Path) -> Result<(), String> {
    let assets = checkout().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).map_err(|why| format!("{why:?}"))?);
    fixture::write(kernel, &assets, &menu(), out, &["KeyJ"]).map(|_| ())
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
