//! Whose text a script is (BND.18 to BND.21): the class of the editor's document, and what the host knows of whole texts,
//! in this run of the program and from the workspace record ([`c600_overlay::record`]).
//!
//! - **The document** ([`Document`]) has the class that follows from how its text came, and what is typed into it makes that
//!   no better. It starts anew with each script that the editor opens.
//! - **Its changes** ([`Changes`]) are counted for each open script by itself, so that a run is known to be of an older text.
//!   The editor shows one script at a time; which one that is changes no text. Each script cell of a notebook is such a script
//!   ([`crate::services::Script`]): an edit, a save or a closing of the notebook is one of each of its cells.
//! - **An opened text** is looked up by its digest ([`Texts::find`]): what the host met in this run, then the record. One
//!   that neither knows came from a file, so it is `imported`; nobody says who wrote it. While the record does not read,
//!   it is `unknown`.
//! - **What a consent is for** follows the text of another author's script into what is typed there: [`super::lines`].
//! - **Written down** is the text of a script that was saved or kept with the session ([`Bench::kept`]), after its file is,
//!   the text of a program that is activated ([`Bench::activated`]) and of one that runs ([`Bench::ran`]), with the class that the
//!   text has. No caller names one.
//! - **The record's place** is the account's folder, which [`crate::overlay::m6h_overlay_open`] names, for the solver's own
//!   solves. A measured run and a practice copy have one of their own, in their session's folder, and what this run of the
//!   program met elsewhere is not known there: only whether somebody has to agree to a text is asked of the account's record
//!   as well ([`Bench::is_the_solvers`]). Without a folder the host knows only what it met in this run.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;

use c600_command::documents::{
    DOCUMENT_CLOSE_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW,
};
use c600_digest::sha256_hex;
use c600_kernel::json::Value;
use c600_overlay::{Came, Finding, Record};
use c600_run::provenance::Author;

use super::{Bench, Held};
use crate::services::{place_of, Script, Services};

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
    /// How often the field had another text, that of another script too. The changes of one script are in [`Changes`].
    pub changes: u64,
    pub came: Came,
    /// The open script that the field shows, as far as the host can tell it: the one that had the text when it was opened,
    /// or that the solver's typing went into.
    pub script: Option<String>,
    /// Whether the solver typed and the session has not got the text yet: the change has its number already.
    typing: bool,
    /// Each text of this script that was not the solver's own, by its digest: it keeps its class when it comes back after
    /// the document was emptied, as an undo brings it. The editor's undo does not reach into another script, where the same
    /// text is a copy by hand (BND.20).
    known: HashMap<String, Came>,
}

impl Default for Document {
    fn default() -> Document {
        Document { digest: None, changes: 0, came: Came::Own, script: None, typing: false, known: HashMap::new() }
    }
}

impl Document {
    /// The text is now the one with `digest`, or an unknown one, and came by `route`.
    pub fn tell(&mut self, digest: Option<&str>, route: &str, lineage: Vec<String>, texts: &mut Texts) {
        if route == "opened" {
            self.known.clear();
            self.came = Came::Own;
            // The text before is gone, also when its digest never came.
            if self.digest.is_none() && self.changes > 0 {
                self.changes += 1;
            }
            let came = digest.map_or(Came::Imported { origin: String::new() }, |digest| texts.find(digest));
            return self.set(digest, came, texts);
        }
        // Bytes that were written here before somebody sent them stay the solver's: they are the same bytes, and an import
        // of one's own script, from a backup or from a friend who had it, would otherwise take it away.
        let own = route == "imported" && digest.is_some_and(|digest| texts.find(digest) == Came::Own);
        let came = if own { Came::Own } else { came_by(route, digest, lineage) };
        if let (Came::Imported { origin }, Came::Imported { origin: new }) = (&mut self.came, &came) {
            // Nobody typed these bytes, so what the solver agreed to for the text before is not for them.
            origin.clone_from(new);
        }
        self.set(digest, came, texts);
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

/// A number for each change of an open script's text. A run holds the changes that it started with ([`super::Basis`]), and is
/// void once its script has another number: after each change of its text, one that was taken back too, and after its closing.
/// No number is given twice while the program runs, so a script never has the one of an earlier script with its id.
#[derive(Clone, Debug, Default)]
pub(super) struct Changes {
    /// The last number that was given.
    last: u64,
    /// The number of a script that nothing was heard of since the session began.
    began: u64,
    /// The last change that was typed into nobody knows which script: it counts for each of them.
    unknown: u64,
    scripts: HashMap<String, Heard>,
}

#[derive(Clone, Debug)]
struct Heard {
    /// The digest of the text that the session has; `None` once the script is closed.
    digest: Option<String>,
    change: u64,
}

impl Changes {
    /// The number of the last change of the script `id`.
    pub fn of(&self, id: &str) -> u64 {
        self.scripts.get(id).map_or(self.began, |heard| heard.change).max(self.unknown)
    }

    /// The digest of the text of the script `id`, as far as it was heard of; the inner one is `None` once the script is closed.
    fn text(&self, id: &str) -> Option<&Option<String>> {
        self.scripts.get(id).map(|heard| &heard.digest)
    }

    fn next(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// Another session begins: the scripts of the one before are closed.
    pub fn begin(&mut self) {
        self.began = self.next();
        self.scripts.clear();
    }

    /// The session has the script `id` with the text `digest`, or has it no more. One that nothing was heard of has not
    /// changed by that.
    pub fn has(&mut self, id: &str, digest: Option<&str>) {
        match self.scripts.get(id) {
            Some(heard) if heard.digest.as_deref() == digest => {}
            Some(_) => self.changed(id, digest),
            None => {
                let heard = Heard { digest: digest.map(str::to_owned), change: self.began };
                self.scripts.insert(id.to_owned(), heard);
            }
        }
    }

    /// The open document `document` has `scripts` and no other ones: a cell that is gone is a script that was closed.
    fn has_all(&mut self, document: &str, scripts: &[Script]) {
        scripts.iter().for_each(|script| self.has(&script.id, Some(&script.digest)));
        self.gone(document, scripts).iter().for_each(|id| self.has(id, None));
    }

    /// The scripts of `document` that were heard of and are not among `scripts`.
    fn gone(&self, document: &str, scripts: &[Script]) -> Vec<String> {
        let gone = |id: &&String| place_of(id).0 == document && !scripts.iter().any(|script| script.id == **id);
        self.scripts.keys().filter(gone).cloned().collect()
    }

    /// The text of the script `id` is another one now, that with `digest`, or the script is closed.
    fn changed(&mut self, id: &str, digest: Option<&str>) {
        let heard = Heard { digest: digest.map(str::to_owned), change: self.next() };
        self.scripts.insert(id.to_owned(), heard);
    }

    /// The solver typed into the script `id`, or nobody knows into which. The session has not got the text yet.
    fn typed(&mut self, id: Option<&str>) {
        let change = self.next();
        match id.and_then(|id| self.scripts.get_mut(id)) {
            Some(heard) => heard.change = change,
            None => self.unknown = change,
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

    /// The editor has a text that came as `came`. Of the same bytes the more trusted class stands, as in the record, and of two
    /// scripts of other authors the one that they were typed into last.
    fn met(&mut self, digest: &str, came: &Came) {
        let later = |had: &Came| matches!((had, came), (Came::Imported { .. }, Came::Imported { .. }));
        let better = self.met.get(digest).is_none_or(|had| came.rank() < had.rank() || later(had));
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

    /// Whether the solver wrote the text with `digest` or forked it, as far as this knows. That is no use of the text, and
    /// changes nothing here.
    pub fn has_own(&self, digest: &str) -> bool {
        let own = |came: &Came| matches!(came, Came::Own | Came::Forked { .. });
        let noted = || self.record.as_ref().map(|record| record.look(digest));
        self.met.get(digest).is_some_and(own) || matches!(noted(), Some(Finding::Came(came)) if own(&came))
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

impl Held {
    /// The editor's field has the text with `digest`, or one whose digest follows, and it came by `route`
    /// ([`super::m6h_program_text`]); for `opened`, `script` is the open script that has it. Showing a script changes none.
    pub(super) fn tell(&mut self, digest: Option<&str>, route: &str, lineage: Vec<String>, script: Option<String>) {
        let opened = route == "opened";
        let (document, texts) = self.texts();
        let before = document.changes;
        document.tell(digest, route, lineage, texts);
        if opened {
            document.script = script;
        }
        let (script, typed) = (document.script.clone(), !opened && document.changes != before);
        document.typing = typed && digest.is_none();
        let changes = Arc::make_mut(&mut self.changes);
        match &script {
            // A text of the session that nobody told of is heard of here.
            Some(id) if opened => changes.has(id, digest),
            _ if typed => changes.typed(script.as_deref()),
            _ => {}
        }
        self.settle();
    }

    /// What the solver typed into `document` is in the script whose text is another one by it, and of several in the one that the
    /// field shows. When the editor told of the change and not yet of the digest, this is it, so that a save in the same frame
    /// finds the text's class.
    fn typed(&mut self, document: &str, scripts: &[Script]) {
        let had = |script: &Script| self.changes.text(&script.id).cloned().flatten();
        let shown = |script: &&Script| self.document.script.as_ref() == Some(&script.id);
        let other = |script: &&Script| had(script).is_some_and(|had| had != script.digest);
        let others: Vec<&Script> = scripts.iter().filter(other).collect();
        let script = match others[..] {
            // What was typed was taken back, or it is in no script.
            [] => scripts.iter().find(|script| script.id == document || shown(script)),
            [one] => Some(one),
            _ => others.into_iter().find(shown),
        };
        let Some((script, before)) = script.map(|script| (script, had(script))) else { return };
        let (id, digest) = (&script.id, &script.digest);
        let (document, texts) = self.texts();
        let typing = std::mem::take(&mut document.typing);
        let counted = typing && document.script.as_ref().is_none_or(|script| script == id);
        if document.waits(id) {
            document.set(Some(digest), Came::Own, texts);
        }
        // Of two scripts that had one text, the edit says which one the field shows.
        let one_text = |script: &String| self.changes.text(script).is_some_and(|text| *text == before);
        if typing && self.document.script.as_ref().is_none_or(one_text) {
            self.document.script = Some(id.clone());
        } else if let Some(before) = before.filter(|_| typing && !counted && place_of(id).1.is_some()) {
            // The editor told of another cell than the one that it typed into. That one's text was somebody else's maybe, and
            // what is typed there makes it nobody's own.
            let (document, texts) = self.texts();
            document.worsen(texts.find(&before));
            document.script = Some(id.clone());
        }
        let changes = Arc::make_mut(&mut self.changes);
        match changes.scripts.get_mut(id) {
            Some(heard) if counted => heard.digest = Some(digest.clone()),
            _ => changes.has(id, Some(digest)),
        }
    }

    /// The digest of the text that the script `id` has now, or that the field has when no script is named.
    pub(super) fn digest(&self, script: Option<&str>) -> Option<String> {
        script.and_then(|id| self.changes.text(id)).unwrap_or(&self.document.digest).clone()
    }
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
        let changes = Arc::make_mut(&mut held.changes);
        scripts.iter().for_each(|script| changes.has(&script.id, Some(&script.digest)));
    }

    /// Looks at the script `id`, and at every other one of its document, as the session has it now. A change that no call told
    /// of is heard of here, so that no run counts for a text that is not there any more.
    pub(crate) fn look(&self, id: &str, services: &Services) {
        let document = place_of(id).0;
        let scripts = services.scripts_in(document);
        let mut held = self.lock();
        let changes = Arc::make_mut(&mut held.changes);
        changes.has_all(document, &scripts);
        if !scripts.iter().any(|script| script.id == id) {
            changes.has(id, None);
        }
    }

    /// The editor made an edit of the document `document`, which has `scripts` now.
    pub(crate) fn typed(&self, document: &str, scripts: &[Script]) {
        let mut held = self.lock();
        held.typed(document, scripts);
        Arc::make_mut(&mut held.changes).has_all(document, scripts);
        held.settle();
    }

    /// The row `row` of a document completed, and answered `document`. A script's file or the session's log was written
    /// before this: a crash in between leaves a text without an entry, which reads as imported, and never one whose class
    /// was written down for a file that is not there.
    pub(crate) fn kept(&self, row: &str, document: &Value, services: &Services) {
        let mut held = self.lock();
        if row == EXIT_ROW {
            let (shown, texts) = held.texts();
            services.scripts().iter().filter(|script| script.unsaved).for_each(|script| texts.keep(script, shown));
            return;
        }
        let Some(id) = document.get("document").and_then(Value::as_str) else { return };
        let scripts = services.scripts_in(id);
        let mut gone = held.changes.gone(id, &scripts);
        if scripts.is_empty() && !gone.iter().any(|gone| gone == id) {
            gone.push(id.to_owned());
        }
        // A new opening is another script, whatever had its id before.
        let made = document.get("made") == Some(&Value::Bool(true));
        if made || row == DOCUMENT_CLOSE_ROW {
            let changes = Arc::make_mut(&mut held.changes);
            scripts.iter().for_each(|script| changes.changed(&script.id, Some(&script.digest)));
            gone.iter().for_each(|id| changes.changed(id, None));
        }
        if made {
            scripts.iter().for_each(|script| held.reopened(&script.id, &script.digest));
        }
        let (shown, texts) = held.texts();
        let saves = matches!(row, DOCUMENT_SAVE_ROW | DOCUMENT_SAVE_AS_ROW);
        let closes = row == DOCUMENT_CLOSE_ROW;
        for id in scripts.iter().map(|script| &script.id).chain(&gone) {
            // The file that the script had before a Save As keeps its text.
            if closes || row == DOCUMENT_SAVE_AS_ROW || gone.contains(id) {
                texts.release(Some(id));
            }
            if saves || closes {
                texts.release(Some(&run_of(id)));
            }
        }
        if saves || row == DOCUMENT_OPEN_ROW {
            for script in &scripts {
                if saves {
                    texts.keep(script, shown);
                }
                texts.hold(&script.id, &script.digest);
            }
        }
    }

    /// The text with `digest`, which came as `came`, is the active version of `module` from now on, also in the next start of the
    /// program: it has its class there although it may stand in no script by then.
    pub(super) fn activated(&self, module: &str, digest: &str, came: &Came) {
        let mut held = self.lock();
        let (_, texts) = held.texts();
        texts.note(digest, came);
        texts.hold(&format!("active\0{module}"), digest);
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
