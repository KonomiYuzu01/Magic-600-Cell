//! A run's word as a preview (ADR-D01.58; the owner's reading of 18 November 2026, items 1 and 4): the word that a program
//! gave becomes a preview inside the command that started its run, with its provenance block. The host offers the word with
//! what the run stood on, and the layer decides. Nothing is written on the way: no record, no draft and no history entry.
use super::*;
use crate::recording::RecordedStep;

/// A finished run's word, as its host offers it for a preview ([`CommandLayer::finish_run`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunWord {
    /// The command that started the run.
    pub command: String,
    /// The revision and the profile that the host gave the run.
    pub revision: Revision,
    pub profile: Profile,
    pub letters: Vec<i64>,
    /// The word's provenance block, as the run's boundary built it.
    pub block: String,
}

/// How a run with a word ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunEnd {
    /// The receipt of the command that started the run: `completed(query)`, or `failed` when the word was refused.
    pub receipt: Receipt,
    /// The preview of the word, or why there is none.
    pub preview: Result<u64, Error>,
}

/// Why a run on `then` counts for nothing at `now`, in words: a change of the session, the mode, the state or the
/// protection. A workspace write changes nothing that a run reads.
pub fn run_is_stale(then: &Revision, now: &Revision) -> Option<Error> {
    let what = if (&then.session, then.epoch) != (&now.session, now.epoch) {
        "session"
    } else if (&then.identity, then.mode) != (&now.identity, now.mode) {
        "mode"
    } else if (&then.head, then.state, &then.digest) != (&now.head, now.state, &now.digest) {
        "state"
    } else if then.protection != now.protection {
        "protection"
    } else {
        return None;
    };
    Some(changed(what))
}

fn changed(what: &str) -> Error {
    let detail = format!("the {what} changed after the run started, so its result is void");
    Error::new(code::REVISION_CHANGED, detail)
}

impl<S: Store> CommandLayer<S> {
    /// Reports program job `job` with the value its entry returned and previews its word, in one step inside the
    /// command that started the run. The word is refused, and the job fails with the reason, when it is another
    /// command's, when the session, the mode, the state, the protection or the profile is not what the run stood on
    /// (`KN5:stale.revision_changed`), or when the installed reader does not admit its block (KN5.26). Otherwise the job
    /// completes as a query, which changes nothing, and the word is the pending preview, unless the solver is shown
    /// one already (`KN5:capability.preview_shown`) or the run may not prepare one ([`Self::run_may_preview`]): then
    /// the slot stays as it was and the end says why. `None` for a job that is not running: its end is taken and
    /// counts for nothing, as [`CommandLayer::finish_program_job`] takes it.
    pub fn finish_run(&mut self, job: u64, value: Value, word: RunWord) -> Option<RunEnd> {
        let Some(program) = self.running.get(&job).cloned() else {
            self.finish_program_job(job, Ok(value));
            return None;
        };
        let recipe = match self.offered(&program, &word) {
            Ok(recipe) => recipe,
            Err(error) => {
                let receipt = self.finish_program_job(job, Err(error.clone()))?;
                return Some(RunEnd { receipt, preview: Err(error) });
            }
        };
        // The preview is built while the job runs: only then is its run inside the solver's command (ONE.34).
        let preview = self.preview_run(&program, &word, recipe);
        let receipt = self.finish_program_job(job, Ok(value))?;
        Some(RunEnd { receipt, preview })
    }

    /// The word's recipe, when the job's row keeps nothing and the word is of `program`'s command, stands on the current
    /// revision and profile and passes the installed reader.
    fn offered(&self, program: &ProgramJob, word: &RunWord) -> Result<Recipe, Error> {
        if !matches!(program.kind, Kind::Query | Kind::View) {
            let detail = format!("`{}` keeps what its job gives, so its run prepares no preview", program.row);
            return Err(Error::new(code::NOT_GRANTED, detail));
        }
        if word.command != program.command {
            let detail = format!("the word is of command `{}`, and job {} is not", word.command, program.job);
            return Err(Error::new(code::OUTSIDE_SOLVER_COMMAND, detail));
        }
        let stale = [&program.revision, &word.revision].into_iter().find_map(|then| run_is_stale(then, &self.revision));
        if let Some(stale) = stale.or_else(|| (word.profile != self.profile).then(|| changed("profile"))) {
            return Err(stale);
        }
        let unread = || Error::new(code::NOT_GRANTED, "a run's word needs the host's provenance reader (KN5.26)");
        self.provenance.as_ref().ok_or_else(unread)?.admit_kept(word.block.as_bytes(), &self.blocks)?;
        Ok(self.kernel.word(&word.letters)?)
    }

    /// Builds the preview of `program`'s word, or says why the slot stays as it is.
    fn preview_run(&mut self, program: &ProgramJob, word: &RunWord, recipe: Recipe) -> Result<u64, Error> {
        let run = program.run();
        if self.profile != Profile::Solving {
            let detail = format!("a run prepares no preview in a `{}` session (BND.60)", self.profile.name());
            return Err(Error::new(code::NOT_GRANTED, detail));
        }
        self.retained_mode()?;
        // A preview that the solver saw stays until they end it, also while no frame shows it.
        let seen = |p: &&Preview| p.state == PreviewState::Presented || self.last_seen == Some(p.id);
        if let Some(open) = self.slot.as_ref().filter(seen) {
            return Err(Error::new(code::PREVIEW_SHOWN, format!("preview {} is open", open.id)));
        }
        self.run_may_preview(&run)?;
        self.exclusive_free()?;
        let id = self.next_job();
        // The draft digest covers the word with its block, so that equal words of two programs are two drafts.
        let draft = digest(&json::object([
            ("letters", Value::Array(word.letters.iter().map(|&letter| Value::Int(letter)).collect())),
            ("provenance", Value::String(word.block.clone())),
        ]));
        let (caller, origin) = (Caller::Runtime { run }, Some(word.block.clone()));
        match self.build_preview(id, &program.command, recipe, &draft, None, caller, origin) {
            Status::Failed(error) => Err(error),
            _ => Ok(id),
        }
    }

    /// The provenance block that a commit of `p` journals with its word (BND.35, PS1.32): a run's word brought its own,
    /// and a record's word has the record's, which is unchanged since the draft read it ([`Self::recheck`]). The host's
    /// reader checks it again before the commit is staged (PS1.16), and one that the journal form would not read back
    /// ([`crate::store::block_reads`]) is refused the same way. `None`, which reads `unknown` (BND.21), for a recipe
    /// that a draft spells out, which says nothing of its origin, and without a reader, which only a session outside
    /// the solving profile commits a record's word in.
    pub(super) fn word_block(&self, p: &Preview) -> Result<Option<String>, Error> {
        let record = || {
            let read = p.resolved.as_ref()?.reads.first()?;
            Some(&self.records.get(&read.record)?.value.as_ref()?.provenance)
        };
        let (Some(block), Some(reader)) = (p.origin.as_ref().or_else(record), &self.provenance) else {
            return Ok(None);
        };
        reader.check(block.as_bytes())?;
        if !crate::store::block_reads(block) {
            let detail = "the word's provenance block is not canonical JSON within the size of a record (FP.5, FP.9)";
            return Err(Error::new(code::PROVENANCE_INCOMPATIBLE, detail));
        }
        Ok(Some(block.clone()))
    }

    /// OV-5's label of a run's word (ADR-D01.8), read through the parts that the session keeps and those that the
    /// host's reader still holds: nothing kept them yet.
    pub(super) fn origin_label(&self, block: &str) -> Option<Value> {
        let mut kept = self.blocks.clone();
        for part in self.provenance.iter().flat_map(|reader| reader.parts(block.as_bytes())) {
            kept.entry(sha256_hex(part.as_bytes())).or_insert(part);
        }
        json::parse(crate::assistance::label(block.as_bytes(), &kept).as_bytes()).ok()
    }

    /// A captured commit step of a run's preview with the preview's block, which no record holds: the step never reads
    /// as a word that the solver typed (EV4.23, BND.21).
    pub(super) fn with_origin(&self, mut step: RecordedStep, invocation: &Invocation) -> RecordedStep {
        let preview = nat(invocation.args.get("preview")).filter(|_| step.row == "operation.execute");
        let origin = self.slot.as_ref().filter(|p| Some(p.id) == preview).and_then(|p| p.origin.clone());
        if let (Some(Value::Object(word)), Some(origin)) = (&mut step.word, origin) {
            word.insert("provenance".to_owned(), Value::String(origin));
        }
        step
    }
}
