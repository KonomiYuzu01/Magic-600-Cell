//! Whose text a script is (BND.18 to BND.21): the class of the editor's document, and what the host knows of whole texts,
//! in this run of the program and from the workspace record ([`c600_overlay::record`]).
//!
//! - **The document** ([`Document`]) has the class that follows from how its text came, and what is typed into it makes that
//!   no better. It starts anew with each script that the editor opens.
//! - **An opened text** is looked up by its digest ([`Texts::find`]): what the host met in this run, then the record. One
//!   that neither knows came from a file, so it is `imported`; nobody says who wrote it. While the record does not read,
//!   it is `unknown`.
//! - **Written down** is the text of a script that was saved or kept with the session ([`Bench::kept`]), after its file is,
//!   and the text of a program that runs ([`Bench::ran`]), with the class that the text has. No caller names one.
//! - **The record's place** is the account's folder, which [`crate::overlay::m6h_overlay_open`] names, for the solver's own
//!   solves. A measured run and a practice copy have one of their own, in their session's folder, and what this run of the
//!   program met elsewhere is not known there. Without a folder the host knows only what it met in this run.

use std::collections::HashMap;
use std::path::Path;
use std::thread::JoinHandle;

use c600_command::documents::{
    DOCUMENT_CLOSE_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW,
};
use c600_digest::sha256_hex;
use c600_kernel::json::Value;
use c600_overlay::{Came, Finding, Record};
use c600_run::provenance::Author;

use super::Bench;
use crate::services::{Script, Services};

/// The author class of a text that came as `came`.
pub(super) fn author(came: &Came) -> Author {
    match came {
        Came::Own => Author::Own,
        Came::Forked { .. } => Author::ForkedBuiltIn,
        Came::Imported { .. } => Author::Imported,
        Came::Unknown => Author::Unknown,
    }
}

/// The modules that a fork descends from: its parent first and the shipped module it started from last.
pub(super) fn lineage(came: &Came) -> &[String] {
    match came {
        Came::Forked { lineage, .. } => lineage,
        _ => &[],
    }
}

/// How a text came that came by `route` ([`super::m6h_program_text`]). Its origin is the text itself, or, while its digest
/// has not come yet, the next one ([`Document::tell`]). A route that is not one of these is unknown.
fn came_by(route: &str, digest: Option<&str>, lineage: Vec<String>) -> Came {
    let origin = digest.unwrap_or_default().to_owned();
    match route {
        "typed" => Came::Own,
        "forked" => Came::Forked { origin, lineage },
        "imported" => Came::Imported { origin },
        _ => Came::Unknown,
    }
}

/// The editor's document as the host knows it: the digest of its text, and how its text came (BND.18, BND.19). The class
/// only gets less trusted, whatever is typed afterwards, until the document is emptied or another script is opened.
pub(super) struct Document {
    /// `None` before the first text, and after a change whose digest has not come yet.
    pub digest: Option<String>,
    /// How often the text changed: a run that a change met is void, also when the change was taken back.
    pub changes: u64,
    pub came: Came,
    /// The open script that the text was opened with, when one alone has it.
    pub script: Option<String>,
    /// Each text of this script that was not the solver's own, by its digest: it keeps its class when it comes back after
    /// the document was emptied, as an undo brings it. The editor's undo does not reach into another script, where the same
    /// text is a copy by hand (BND.20).
    known: HashMap<String, Came>,
}

impl Default for Document {
    fn default() -> Document {
        Document { digest: None, changes: 0, came: Came::Own, script: None, known: HashMap::new() }
    }
}

impl Document {
    /// The text is now the one with `digest`, or an unknown one, and came by `route`.
    pub fn tell(&mut self, digest: Option<&str>, route: &str, lineage: Vec<String>, texts: &mut Texts) {
        if route == "opened" {
            self.known.clear();
            self.came = Came::Own;
            let came = digest.map_or(Came::Imported { origin: String::new() }, |digest| texts.find(digest));
            return self.set(digest, came, texts);
        }
        // Bytes that were written here before somebody sent them stay the solver's: they are the same bytes, and an import
        // of one's own script, from a backup or from a friend who had it, would otherwise take it away.
        let own = route == "imported" && digest.is_some_and(|digest| texts.find(digest) == Came::Own);
        self.set(digest, if own { Came::Own } else { came_by(route, digest, lineage) }, texts);
    }

    fn set(&mut self, digest: Option<&str>, came: Came, texts: &mut Texts) {
        if digest.is_none() || (self.digest.is_some() && self.digest.as_deref() != digest) {
            self.changes += 1;
        }
        self.digest = digest.map(str::to_owned);
        if digest == Some(&*sha256_hex(b"")) {
            self.came = Came::Own;
            return;
        }
        self.worsen(came);
        let Some(digest) = digest else { return };
        if let Some(came) = self.known.get(digest).cloned() {
            self.worsen(came);
        }
        if let Came::Forked { origin, .. } | Came::Imported { origin } = &mut self.came {
            if origin.is_empty() {
                digest.clone_into(origin);
            }
        }
        if self.came != Came::Own {
            self.known.insert(digest.to_owned(), self.came.clone());
        }
        texts.met(digest, &self.came);
    }

    /// Whether the editor told of a change of the script `id` and not yet of its text's digest.
    fn waits(&self, id: &str) -> bool {
        self.digest.is_none() && self.changes > 0 && self.script.as_deref().is_none_or(|script| script == id)
    }

    /// Takes the less trusted of the two; a text forked from two tools has no lineage that the policy reads.
    fn worsen(&mut self, came: Came) {
        match (&self.came, &came) {
            (Came::Forked { lineage: one, .. }, Came::Forked { lineage: other, .. }) if one != other => {
                self.came = Came::Unknown;
            }
            (had, new) if new.rank() > had.rank() => self.came = came,
            _ => {}
        }
    }
}

/// What the host knows of whole texts.
#[derive(Default)]
pub(super) struct Texts {
    /// Every text that the editor had in this run of the program, by its digest.
    met: HashMap<String, Came>,
    record: Option<Record>,
}

impl Texts {
    /// The texts of a measured run or a practice copy, with the record in its session's `folder`. Nothing is read or
    /// written there before a script is.
    pub fn of_session(folder: &Path) -> Texts {
        Texts { met: HashMap::new(), record: Some(Record::new(folder)) }
    }

    /// Takes the account's record, in `folder`, and has it read off this thread.
    pub fn keep_in(&mut self, folder: &Path) {
        let mut record = Record::new(folder);
        record.preload();
        self.record = Some(record);
    }

    /// The editor has a text that came as `came`. Of the same bytes the more trusted class stands, as in the record.
    fn met(&mut self, digest: &str, came: &Came) {
        let better = self.met.get(digest).is_none_or(|had| came.rank() < had.rank());
        if better {
            self.met.insert(digest.to_owned(), came.clone());
        }
    }

    /// How a text came that a script brings.
    pub fn find(&mut self, digest: &str) -> Came {
        let met = self.met.get(digest).cloned();
        if met == Some(Came::Own) || digest == sha256_hex(b"") {
            return Came::Own;
        }
        let found = match self.record.as_mut().map_or(Finding::Nothing, |record| record.find(digest)) {
            Finding::Came(came) => came,
            Finding::Nothing => Came::Imported { origin: digest.to_owned() },
            Finding::Unreadable => Came::Unknown,
        };
        met.filter(|met| met.rank() <= found.rank()).unwrap_or(found)
    }

    /// The text with `digest`, which came as `came`, was saved, kept with the session or run.
    fn note(&mut self, digest: &str, came: &Came) {
        self.met(digest, came);
        if let Some(record) = &mut self.record {
            record.note(digest, came);
        }
    }

    /// The text of the script that was saved or kept, with the class that the host knows it by: the document's, when that
    /// is its text. One that the host never met has none to write down.
    fn keep(&mut self, script: &Script, document: &Document) {
        let shown = (document.digest.as_ref() == Some(&script.digest)).then(|| document.came.clone());
        if let Some(came) = shown.or_else(|| self.met.get(&script.digest).cloned()) {
            self.note(&script.digest, &came);
        }
    }

    /// The open script `id` has the text with `digest` now, and no longer the one before.
    fn hold(&mut self, id: &str, digest: &str) {
        if let Some(record) = &mut self.record {
            record.hold(id, digest);
        }
    }

    /// The script `id` was closed, or every script.
    pub fn release(&mut self, id: Option<&str>) {
        if let Some(record) = &mut self.record {
            record.release(id);
        }
    }

    /// What the solver must be told of the record, once.
    pub fn take_line(&mut self) -> Option<String> {
        self.record.as_mut()?.take_line()
    }

    /// Ends the record: the thread that still writes, for the caller to join where it may wait.
    pub fn end(self) -> Option<JoinHandle<()>> {
        self.record?.end()
    }
}

/// Under which name the text of an unsaved script's last run is held, beside the script's own.
fn run_of(id: &str) -> String {
    format!("run\0{id}")
}

impl Bench {
    /// The overlay of the account opened in `folder`: the account's record lies there too.
    pub(crate) fn account_in(&self, folder: &Path) {
        self.lock().account.keep_in(folder);
    }

    /// The session began with `scripts` open: the unsaved ones of its last exit.
    pub(crate) fn came_back(&self, scripts: &[Script]) {
        let mut held = self.lock();
        let (_, texts) = held.texts();
        scripts.iter().for_each(|script| texts.hold(&script.id, &script.digest));
    }

    /// The editor put `contents` into its script `id`. When it told of the change and not yet of the digest, this is it, so
    /// that a save in the same frame finds the text's class.
    pub(crate) fn typed(&self, id: &str, contents: &str) {
        let mut held = self.lock();
        let (document, texts) = held.texts();
        if document.waits(id) {
            document.set(Some(&crate::services::text_digest(contents)), Came::Own, texts);
        }
    }

    /// The row `row` of a document completed, and answered `document`. A script's file or the session's log was written
    /// before this: a crash in between leaves a text without an entry, which reads as imported, and never one whose class
    /// was written down for a file that is not there.
    pub(crate) fn kept(&self, row: &str, document: &Value, services: &Services) {
        let mut held = self.lock();
        let (shown, texts) = held.texts();
        if row == EXIT_ROW {
            services.scripts().iter().filter(|script| script.unsaved).for_each(|script| texts.keep(script, shown));
            return;
        }
        let Some(id) = document.get("document").and_then(Value::as_str) else { return };
        let saves = matches!(row, DOCUMENT_SAVE_ROW | DOCUMENT_SAVE_AS_ROW);
        // The file that the script had before a Save As keeps its text.
        if matches!(row, DOCUMENT_CLOSE_ROW | DOCUMENT_SAVE_AS_ROW) {
            texts.release(Some(id));
        }
        if saves || row == DOCUMENT_CLOSE_ROW {
            texts.release(Some(&run_of(id)));
        }
        if saves || row == DOCUMENT_OPEN_ROW {
            let Some(script) = services.script(id) else { return };
            if saves {
                texts.keep(&script, shown);
            }
            texts.hold(id, &script.digest);
        }
    }

    /// A program runs whose text has `digest` and came as `came`, from the open script `id`. The text that an unsaved script
    /// had at the run before is one of the first to go from the record.
    pub(super) fn ran(&self, digest: &str, came: &Came, id: Option<&str>, services: &Services) {
        let script = id.and_then(|id| services.script(id)).filter(|script| script.unsaved && script.digest == digest);
        let mut held = self.lock();
        let (_, texts) = held.texts();
        texts.note(digest, came);
        if let Some(script) = script {
            texts.hold(&run_of(&script.id), digest);
        }
    }
}
