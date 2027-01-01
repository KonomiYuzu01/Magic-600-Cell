//! How the solver's consent for a script of another author goes on in the open script (P7-H2; [`crate::overlay::Permits`]).
//!
//! - **It goes on** for what is typed there: the class `imported` keeps the text that it began with ([`Came::Imported`]), and
//!   that one's consent is asked for whatever has none of its own. Once the solver agrees to a later text for more words, the
//!   script goes on from that one ([`Held::settle`]).
//! - **It ends** where the file of the script has another text than the program knows of: a look at the file found one
//!   ([`Bench::see_files`]), or the script was closed and its file opened with one ([`Held::reopened`]). That holds from the same
//!   call on; the archive gets it beside the frame ([`Bench::ended`]). Each look at the file is somebody else's: the window's, a
//!   save's, or that of a run before it begins ([`super::launch`]).
//! - The consents are known by the texts that they are for. Which open script goes on by which of them is only in memory: the
//!   name of an open script says nothing in another session.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use c600_overlay::Came;

use super::texts::Document;
use super::{Bench, Held};
use crate::overlay::{Ended, Lean};
use crate::services::Services;

/// The consents that the open scripts went on by.
#[derive(Default)]
pub(super) struct Lines {
    /// For each open script the texts that the solver agreed to, by their digests.
    scripts: HashMap<String, BTreeSet<String>>,
    /// Those that ended here and that the archive was not told of yet.
    ended: BTreeSet<String>,
}

impl Lines {
    /// Another session begins: the scripts of the one before are closed.
    pub fn begin(&mut self) {
        self.scripts.clear();
    }

    /// The script `id` goes on by the consent for the text with `digest`.
    pub fn add(&mut self, id: &str, digest: &str) {
        self.scripts.entry(id.to_owned()).or_default().insert(digest.to_owned());
    }
}

impl Held {
    /// Finds the consent that the shown text goes on by, after each change of the text or of the consents.
    pub(super) fn settle(&mut self) {
        let Document { digest: Some(digest), came: Came::Imported { origin }, script, .. } = &mut self.document else {
            return;
        };
        if self.permits.goes_further(digest, origin) {
            origin.clone_from(digest);
        }
        if let Some(id) = script.as_ref().filter(|_| self.permits.carries(origin)) {
            self.lines.add(id, origin);
        }
    }

    /// The script `id` was opened anew and has the text with `digest`. Where that is none that the solver agreed to, or typed
    /// into one, the consents of the script that was closed ended.
    pub(super) fn reopened(&mut self, id: &str, digest: &str) {
        let came = self.texts().1.find(digest);
        let goes_on = |line: &BTreeSet<String>| match &came {
            Came::Imported { origin } => line.contains(digest) || line.contains(origin),
            _ => false,
        };
        if self.lines.scripts.get(id).is_some_and(|line| !goes_on(line)) {
            self.end_line(id);
        }
    }

    /// Whether the solver wrote the text with `digest`, which came as `came`, or forked it from a module of the program. A
    /// measured run and a practice copy read what the solver saved elsewhere as imported, and their scripts are the solver's all
    /// the same: there the account's record says so, of the text or of the one that it was typed into.
    fn is_the_solvers(&self, digest: &str, came: &Came) -> bool {
        match came {
            Came::Own | Came::Forked { .. } => true,
            Came::Imported { origin } if self.own.is_some() => {
                [digest, origin].iter().any(|digest| self.account.has_own(digest))
            }
            Came::Imported { .. } | Came::Unknown => false,
        }
    }

    /// The file of the script `id` has another text: every consent that still holds for it ends.
    fn end_line(&mut self, id: &str) {
        let line = self.lines.scripts.get(id).into_iter().flatten();
        let ended: Vec<String> = line.filter(|digest| self.permits.carries(digest)).cloned().collect();
        for digest in ended {
            self.recall(&digest, Ended::Changed);
            self.lines.ended.insert(digest);
        }
    }

    /// Stops the text of another author with `digest` from now on.
    fn recall(&mut self, digest: &str, ended: Ended) {
        Arc::make_mut(&mut self.permits).recall(digest, ended);
        self.stands = Arc::new(self.permits.withhold(&self.stands));
    }

    /// Lays over the permits, which were read anew, what ended here and is not written down yet.
    pub(super) fn end_again(&mut self) {
        for digest in self.lines.ended.clone() {
            self.recall(&digest, Ended::Changed);
        }
    }
}

impl Bench {
    /// Stops the text of another author with `digest` from now on.
    pub(crate) fn recall(&self, digest: &str, ended: Ended) {
        self.lock().recall(digest, ended);
    }

    /// Ends the consents of each open script whose file was seen with another text. It reads no file.
    pub(crate) fn see_files(&self, services: &Services) {
        let mut held = self.lock();
        let changed = |id: &&String| services.has_two_texts(id);
        let changed: Vec<String> = held.lines.scripts.keys().filter(changed).cloned().collect();
        changed.iter().for_each(|id| held.end_line(id));
    }

    /// The program of `leans`, whose text came from the open script `id`, is active.
    pub(super) fn goes_on(&self, id: &str, leans: &[Lean]) {
        let mut held = self.lock();
        if let Some(digest) = held.permits.script(leans).map(str::to_owned) {
            held.lines.add(id, &digest);
        }
    }

    /// Whether the text with `digest` is one that an open script went on by whose file has another text now, so that the solver
    /// has to choose first.
    pub(crate) fn has_two_texts(&self, digest: &str, services: &Services) -> bool {
        let held = self.lock();
        let mut scripts = held.lines.scripts.iter().filter(|(_, line)| line.contains(digest));
        scripts.any(|(id, _)| services.has_two_texts(id))
    }

    /// The ends that the archive has to be told of, once.
    pub(crate) fn ended(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.lock().lines.ended)
    }

    /// Whether there are such ends.
    pub(crate) fn has_ended(&self) -> bool {
        !self.lock().lines.ended.is_empty()
    }

    /// Whether the text with `digest`, which came as `came`, is the solver's own, so that nobody has to agree to it.
    pub(super) fn is_the_solvers(&self, digest: &str, came: &Came) -> bool {
        self.lock().is_the_solvers(digest, came)
    }

    /// How the text with `digest`, which an open script has, came, and the script that the field shows. One of the solver's own
    /// is [`Came::Own`] here in a measured run and a practice copy too.
    pub(crate) fn whose(&self, digest: &str) -> (Came, Option<String>) {
        let mut held = self.lock();
        let shown = held.document.digest.as_deref() == Some(digest);
        let came = if shown { held.document.came.clone() } else { held.texts().1.find(digest) };
        let came = if held.is_the_solvers(digest, &came) { Came::Own } else { came };
        (came, held.document.script.clone())
    }
}
