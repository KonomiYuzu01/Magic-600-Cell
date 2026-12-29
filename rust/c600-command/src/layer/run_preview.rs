//! A run's word as a preview (ADR-D01.58; the owner's reading of 18 November 2026, items 1 and 4): the word that a program
//! gave becomes a preview inside the command that started its run, with its provenance block. The host offers the word with
//! what the run stood on, and the layer decides. Nothing is written on the way: no record, no draft and no history entry.
//!
//! [`CommandLayer::finish_run`] builds the preview where it stands. A long word's goes to the host's worker, as the
//! solver's do ([`computing`]): [`CommandLayer::take_run_preview`] hands it out, the run's job goes on until the preview is
//! there or is none ([`CommandLayer::run_preview`]), and only then [`CommandLayer::end_run`] gives the run its one answer.
use super::computing::PreviewJob;
use super::notes::script;
use super::*;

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
    /// The name, and never a path, of the document that holds the program's text, as the host knows it; `None` when it has
    /// none. The block says which program it was; it has no place for a name, so only the note of the commit keeps it
    /// ([`Origin::Script`]).
    pub document: Option<String>,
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

/// The command, in the space of `program`'s run, whose answer is the preview of the run's word.
fn word_key(program: &ProgramJob) -> Key {
    (Caller::Runtime { run: program.run() }.scope(), program.command.clone())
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
    /// one already or asked for one after the run began (`KN5:capability.preview_shown`), or the run may not prepare
    /// one ([`Self::run_may_preview`]): then the slot stays as it was and the end says why. A word that is not refused
    /// is handed out by this, preview or not, so it stays the script's when it comes back ([`Self::run_handed_out`]).
    /// `None` for a job that is not running: its end is taken and counts for nothing, as
    /// [`CommandLayer::finish_program_job`] takes it.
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
        self.word_handed_out(&word);
        // The preview is built while the job runs: only then is its run inside the solver's command (ONE.34).
        let preview = self.preview_run(&program, &word, recipe);
        let receipt = self.finish_program_job(job, Ok(value))?;
        Some(RunEnd { receipt, preview })
    }

    /// Hands out the preview of the word that running job `job` ended with, for a host's worker, as
    /// [`CommandLayer::take_preview_job`] hands out the solver's: when the word has more than `longer_than` letters and
    /// [`CommandLayer::finish_run`] would preview it now. The job goes on until [`CommandLayer::end_run`], so the preview is
    /// computed inside the solver's command (ONE.34), and whatever ends the job ends the computation
    /// ([`Self::end_run_word`]). With `None` nothing has changed, and `finish_run` gives the run its end, with the reason
    /// when its word is no preview.
    pub fn take_run_preview(&mut self, job: u64, word: &RunWord, longer_than: usize) -> Option<PreviewJob> {
        if word.letters.len() <= longer_than {
            return None;
        }
        let program = self.running.get(&job)?.clone();
        let recipe = self.offered(&program, word).ok()?;
        self.run_word_shows(job).and_then(|()| self.exclusive_free_for_runs()).ok()?;
        let key = word_key(&program);
        if self.receipts.contains_key(&key) {
            return None;
        }
        let preview = self.run_word_job(&program, word, recipe);
        let id = preview.id;
        // Its request is the digest of its draft, so that nobody finds the run's value under the names of this job.
        let JobKind::Preview { drafted, .. } = &preview.kind else { unreachable!("a run's word is a preview") };
        let request = drafted.digest.clone();
        let work = self.hand_out(self.jobs.len(), preview, Some(job)).ok()?;
        // The preview's own receipt, which its end settles as it settles the one of the solver's preview.
        let (command, status) = (key.1.clone(), Status::Running(id));
        let receipt = Receipt { command, request: request.clone(), job: Some(id), status };
        self.receipts.insert(key, Record { request, receipt, durable: false });
        Some(work)
    }

    /// What came of the preview that [`CommandLayer::take_run_preview`] handed out for running job `job`: its number, or
    /// why there is none. `None` while it is computed, and for a job that does not run or had none handed out.
    pub fn run_preview(&self, job: u64) -> Option<Result<u64, Error>> {
        let program = self.running.get(&job)?;
        let receipt = &self.receipts.get(&word_key(program))?.receipt;
        let id = receipt.job?;
        let ended = |code, how: &str| Err(Error::new(code, format!("preview {id} was {how} while it was computed")));
        Some(match &receipt.status {
            Status::Accepted | Status::Running(_) => return None,
            Status::Completed(_) | Status::Committed(_) => Ok(id),
            Status::Failed(error) | Status::Refused(error) => Err(error.clone()),
            Status::Cancelled(CancelReason::ByUser) => ended(code::BY_USER, "cancelled"),
            Status::Cancelled(CancelReason::Superseded(_)) => ended(code::PREVIEW_REPLACED, "replaced"),
            Status::Cancelled(_) | Status::UnknownOutcome => match run_is_stale(&program.revision, &self.revision) {
                Some(stale) => Err(stale),
                None => ended(code::REVISION_CHANGED, "discarded"),
            },
        })
    }

    /// Reports running job `job` with the value its entry returned, once [`CommandLayer::run_preview`] says what came of
    /// its word's preview. The job ends as [`CommandLayer::finish_run`] ends it, once: it fails when what the run stood on
    /// has changed, and otherwise it completes, with a preview or with the reason why there is none, and `word`, which
    /// `take_run_preview` was given, is handed out ([`Self::run_handed_out`]).
    pub fn end_run(&mut self, job: u64, value: Value, word: &RunWord) -> Option<RunEnd> {
        let preview = self.run_preview(job)?;
        let stale = run_is_stale(&self.running.get(&job)?.revision, &self.revision);
        let (result, preview) = match stale {
            Some(stale) => (Err(stale.clone()), Err(stale)),
            None => (Ok(value), preview),
        };
        let receipt = self.finish_program_job(job, result)?;
        // Only now does the solver get the word. A run that was stopped or is void gave none.
        if matches!(receipt.status, Status::Completed(_)) {
            self.word_handed_out(word);
        }
        Some(RunEnd { receipt, preview })
    }

    /// Ends the computation of the word of run job `job`, which is over, so that its preview never comes.
    pub(super) fn end_run_word(&mut self, job: u64, reason: CancelReason) {
        if self.jobs.iter().any(|held| matches!(&held.kind, JobKind::Computing(held) if held.run == Some(job))) {
            self.end_computing(reason);
        }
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
        // One word step up to its limit, as ever, and above it as many as the way of a reset takes.
        match word.letters.len() > WORD_CHUNK {
            true => self.word_steps(&word.letters),
            false => Ok(self.kernel.word(&word.letters)?),
        }
    }

    /// Whether the word that the run of job `job` ended with may take the slot now, whoever computed its preview.
    pub(super) fn run_word_shows(&self, job: u64) -> Result<(), Error> {
        if self.profile != Profile::Solving {
            let detail = format!("a run prepares no preview in a `{}` session (BND.60)", self.profile.name());
            return Err(Error::new(code::NOT_GRANTED, detail));
        }
        self.retained_mode()?;
        // A preview that the solver saw stays until they end it, also while no frame shows it. So does one that was
        // asked for after the run began, unless the run itself asked: the newer request is what the solver wants.
        let run = run_name(job);
        let stays = |slot: &&Slot| {
            let own = matches!(&slot.caller, Caller::Runtime { run: of } if *of == run);
            slot.state == PreviewState::Presented || self.last_seen == Some(slot.id) || slot.id > job && !own
        };
        if let Some(open) = self.slot.as_ref().filter(stays) {
            return Err(Error::new(code::PREVIEW_SHOWN, format!("preview {} is open", open.id)));
        }
        self.run_may_preview(&run)
    }

    fn word_handed_out(&mut self, word: &RunWord) {
        let literal = crate::macros::literal_digest(Alphabet::Full, &word.letters);
        self.run_handed_out(vec![literal], &word.block, word.document.clone());
    }

    /// Builds the preview of `program`'s word, or says why the slot stays as it is.
    fn preview_run(&mut self, program: &ProgramJob, word: &RunWord, recipe: Recipe) -> Result<u64, Error> {
        self.run_word_shows(program.job)?;
        self.exclusive_free_for_runs()?;
        let job = self.run_word_job(program, word, recipe);
        let id = job.id;
        match self.build_preview(job) {
            Status::Failed(error) => Err(error),
            _ => Ok(id),
        }
    }

    /// The job that builds the preview of `program`'s word.
    fn run_word_job(&mut self, program: &ProgramJob, word: &RunWord, recipe: Recipe) -> Job {
        let id = self.next_job();
        // The draft digest covers the word with its block, so that equal words of two programs are two drafts.
        let draft = digest(&json::object([
            ("letters", Value::Array(word.letters.iter().map(|&letter| Value::Int(letter)).collect())),
            ("provenance", Value::String(word.block.clone())),
        ]));
        // The note's origin is read from the block's own label, so the two name one program.
        let label = self.block_source(&word.block).map_or(Value::Null, |(label, _)| label);
        let origin = notes::Entered::Known(Some(script(&label, word.document.clone())));
        let import = self.block_import(&word.block);
        let block = Some(word.block.clone());
        let drafted = Drafted { digest: draft, resolved: None, origin, import, whole: None, prepared: true, block };
        let (scope, command) = word_key(program);
        let kind = JobKind::Preview { recipe, drafted, caller: Caller::Runtime { run: program.run() } };
        Job { id, command, scope, lane: Lane::Exclusive, kind }
    }

    /// The provenance block that a commit of `p` journals with its word (BND.35, PS1.32), which a recording keeps too: a
    /// run's word brought its own, one that was handed out kept it ([`Self::run_handed_out`]), and a record's word has the
    /// one of its records ([`Self::word_block`]), which are unchanged since the draft read them ([`Self::recheck`]). The host's reader checks it again before the commit is
    /// staged (PS1.16), and one that the journal form would not read back ([`crate::store::block_reads`]) is refused the
    /// same way. `None`, which reads `unknown` (BND.21), for the solver's own turns and a recipe that a draft spells out,
    /// which say nothing of their origin, for a word of several records that the host gives no block for, and without a
    /// reader, which only a session outside the solving profile commits a record's word in.
    pub(super) fn commit_block(&self, p: &Preview) -> Result<Option<String>, Error> {
        let block = self.preview_block(p).filter(|block| !block.is_empty());
        let (Some(block), Some(reader)) = (block, &self.provenance) else {
            return Ok(None);
        };
        reader.check(block.as_bytes())?;
        if !crate::store::block_reads(&block) {
            let detail = "the word's provenance block is not canonical JSON within the size of a record (FP.5, FP.9)";
            return Err(Error::new(code::PROVENANCE_INCOMPATIBLE, detail));
        }
        Ok(Some(block))
    }

    /// The block of `p`'s word as a captured commit step keeps it (EV4.10, EV4.23), so that the step never reads as a word
    /// that the solver typed (BND.21).
    pub(super) fn preview_block(&self, p: &Preview) -> Option<String> {
        Some(self.part_block(self.word_maker(p)?, p.import))
    }

    /// The block for a word of which `import` says what a file has in it. A word with only a part of an imported macro keeps
    /// that macro's block as a part, never as its own: whoever reads the block later, a saved macro, an entry or a log, would
    /// call the whole word an import.
    pub(super) fn part_block(&self, block: String, import: Option<Import>) -> String {
        if import != Some(Import::Parts) || self.block_import(&block) != Some(Import::Whole) {
            return block;
        }
        let blocks = [block];
        let made = self.provenance.as_ref().and_then(|r| r.assemble("draft", None, &blocks).ok());
        made.unwrap_or_else(|| blocks.into_iter().next().unwrap_or_default())
    }

    fn word_maker(&self, p: &Preview) -> Option<String> {
        // A block that names no program would say of a way of the table that the solver alone wrote it.
        let table = matches!(p.head.origin, Some(Origin::Way { .. }));
        if let Some(block) = &p.block {
            return Some(block.clone());
        }
        let word = p.resolved.as_ref()?;
        let blocks = self.kept_blocks(word.reads.iter().map(|r| r.record.as_str()));
        self.joined(&blocks).filter(|b| !table || p.import.is_some() || self.block_source(b).is_some())
    }
}
