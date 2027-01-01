//! The solver's own copies of shipped modules (K2's package C3b): what [`super::m6h_overlay_copies`] answers, and what the
//! overlay's preview takes to put a copy in the place of its shipped module or to take it back.
//!
//! - **A copy** is a line of the archive beside the overlay ([`Archive`]): the solver's text, and the record of where it came
//!   from, which is made here. A caller names a copy by its module and its digest, and never says an origin.
//! - **Its text** goes into a script of the session. Before the text is given away, the workspace record says that it is a copy
//!   ([`note`]), so the editor's document has the class and the lineage of one as soon as it is opened there, and what is typed
//!   into it does not make that better ([`crate::programs`]). [`keep`] takes a changed text only when that record has it as a
//!   copy of the same line, so an imported text never becomes one.
//! - **In use** is a copy only by its entry in the overlay, which has the preview, the confirmed write and the undo of every
//!   other one. [`Overlay::copies`] judges each entry at every lay: a copy that is damaged, that does more than its shipped
//!   module, or whose shipped module has another text by now is left out with the reason, and the shipped module stands.
//! - **The library** (P7-H2) is what the solver wrote from nothing and saved as a module: [`save`] takes the text of a script of
//!   the session with the class that the workspace record has for it, never a better one, and makes it the next version of its
//!   name, once the language takes it with all that it imports ([`shelve`]). The program keeps the versions in memory
//!   ([`Overlay::library`]) beside the copies in use: they are read at the first lay, and again beside the frame by each job
//!   that looks at the archive. A script names the version in its own text, so no save changes what an importer uses.
//! - **Packages and opened scripts of other authors**, and what the solver agreed to of them: [`packages`]. Whatever uses the
//!   library asks [`Permits`] first, so [`Known`] has the two together.
//! - **A practice copy** has an archive of its own, which begins as the solve's ([`super::practice`]). What the program has in
//!   memory is of one archive ([`Memory`]), and a job changes only that of the archive that it was asked for.
//! - **Nothing goes away by itself.** Each text that was kept stays in the archive, whatever the overlay names. A version that
//!   the solver removes is only taken off the library: the scripts of closed solves and the saved runs may name it, which
//!   nobody sees here, so the archive keeps its text and [`restore`] brings it back. In safe mode nothing is read or written
//!   there, and only the names of the shipped modules are listed.
//! - **No frame waits** (K2 gap 26w). Whatever reads a file or waits for a lock is a job of one thread ([`Jobs`]), which has
//!   what it needs of the program from the call that asked ([`Ground`]). Its answer goes out by its number, and a text only in
//!   the session in which it was asked for, since that one's record says what the text is. The end of the handle stops the job
//!   that runs, drops those that wait and joins the thread.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_module::fork::{
    catalogue, classes, exports, needed, newest, shelve, version, Became, Ingress, Kept, Script, Stand, Stands, UNREAD,
};
use c600_overlay::record::Finding;
use c600_overlay::{
    lay, replace, take_back, versioned, Archive, Came, Copies, Found, Held, Known as Texts, Library, Made, Own, Product,
    Store, Tool, Version,
};
use c600_run::provenance::Author;
use c600_session::documents::DocumentWorker;
use c600_tools::tool::{checker, contract};

use super::{held, layer, live_tools, refresh, refuse, text, File, Overlay, OVERLAY_VERSION};
use packages::LastRead;
use packages::Opened;
pub(crate) use packages::{leans, Ended, Lean, Permits};

use crate::computing::Worker;
use crate::{Failure, ShellHost, WorkerWatch, M6H_E_INVALID_ARGUMENT};

mod packages;

/// How long the class of a script that was just saved may take to be written down, which another thread does.
const WRITTEN: Duration = Duration::from_secs(2);

const NOT_READ: &str = "your own modules are not read yet";

/// The line of the archive as the module crate reads it.
fn kept(line: &[Own]) -> Result<Kept, String> {
    Kept::read(line.iter().map(|own| (own.record.as_bytes(), own.text.as_bytes()))).map_err(|misfit| misfit.words)
}

/// The same as the archive takes it.
fn own(kept: &Kept) -> Vec<Own> {
    let utf8 = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let one = |(record, text): &(_, Vec<u8>)| {
        let record: &c600_module::fork::Origin = record;
        Own { module: record.key().module.clone(), record: utf8(&record.bytes()), text: utf8(text) }
    };
    kept.line().iter().map(one).collect()
}

fn module(kept: &Kept) -> &str {
    &kept.line()[0].0.key().module
}

/// The shipped module that the line began with; empty for a module that is no copy.
fn place(kept: &Kept) -> &str {
    kept.line()[0].0.origin().map_or("", |origin| &origin.module)
}

/// The modules that the copy descends from: its parent first and the shipped module last.
fn lineage(kept: &Kept) -> Vec<String> {
    let parents = kept.line()[1..].iter().map(|(record, _)| record.key().module.as_str());
    parents.chain([place(kept)]).map(str::to_owned).collect()
}

/// Whether the copy, named `named`, takes the place of `place` in this program. One whose shipped module has another text by
/// now waits for a new step of the solver, also when it still fits: what was confirmed is a change of that text.
fn fits(kept: &Kept, named: &str, place: &str) -> Result<(), String> {
    kept.fits(named, place, contract(), checker()).map_err(|misfit| misfit.words)?;
    match kept.outdated() {
        false => Ok(()),
        true => Err(format!(
            "{place} has another text in this version of the program than when {named} was kept; keep {named} once more to \
             check it against the new one, and put it in its place again"
        )),
    }
}

/// What the start, or a list, did to the archive's own name, or why it could not, as a sentence for the solver.
pub(super) fn mended(archive: &Result<Archive, String>) -> Option<String> {
    let told = match archive.as_ref().ok()?.mend() {
        Ok(told) if told.is_empty() => return None,
        Ok(told) => told.join("; "),
        Err(why) => why,
    };
    Some(format!("Your own modules: {told}."))
}

/// What this program found of each copy, by the shipped module and the copy's digest: the digest stands for the whole line,
/// and the shipped modules are compiled in. Nobody holds the lock while one is judged.
#[derive(Clone, Default)]
pub(super) struct Judged(Arc<Mutex<BTreeMap<(String, String), Result<(), String>>>>);

impl Judged {
    fn of(&self, tool: &Tool, line: &[Own]) -> Result<(), String> {
        let judged = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (tool.replaces.clone(), tool.digest.clone());
        let known = judged().get(&key).cloned();
        known.unwrap_or_else(|| {
            let verdict = kept(line).and_then(|kept| fits(&kept, &tool.module, &tool.replaces));
            judged().insert(key, verdict.clone());
            verdict
        })
    }
}

impl Overlay {
    pub(crate) fn watch_copies(&mut self, watch: Option<WorkerWatch>) {
        self.jobs.watch = watch;
    }

    /// What the program finds of every copy that `file` names, for [`c600_overlay::lay()`]. The files of a copy are read each
    /// time. The judgement is kept: the digest stands for the whole line, and the shipped modules are compiled in.
    pub(super) fn copies(&self, file: &File) -> Copies {
        let none = |why: &str| file.tools.iter().map(|tool| (tool.clone(), Err(why.to_owned()))).collect();
        match self.store.as_ref().map(Store::archive) {
            Some(Ok(archive)) => archive.found(&[file], &mut |tool, line| self.judged.of(tool, line)),
            Some(Err(why)) => none(&why),
            None => none(NOT_READ),
        }
    }

    /// The versions of the solver's library and the consents as they were read last. The first call reads them.
    fn known(&self) -> Arc<Known> {
        let mut known = self.jobs.memory.known();
        let read = || match self.store.as_ref().map(Store::archive) {
            Some(Ok(archive)) => match archive.library() {
                Ok(library) => {
                    let library = versions(&library);
                    Known { permits: Permits::of(&archive, &library), library }
                }
                Err(why) => Known::none(&why),
            },
            Some(Err(why)) => Known::none(&why),
            None => Known::none(NOT_READ),
        };
        Arc::clone(known.get_or_insert_with(|| Arc::new(read())))
    }

    /// The copies of the file in force that are in use, whole, and why another one is not, with the solver's library: what may
    /// be used of it by the consents, which come beside.
    pub(super) fn stands(&self) -> (Stands, Permits) {
        let (Some(store), Some(laid)) = (&self.store, &self.laid) else {
            return (Stands::new(), Permits::closed("your customisations are not in force yet"));
        };
        let whole = |tool: &Tool| {
            let kept = kept(&store.archive()?.line(&tool.module, &tool.digest)?)?;
            Ok(Stand { digest: tool.digest.clone(), kept })
        };
        let dropped = store.overlay().tools.iter().enumerate().filter_map(|(at, tool)| {
            let why = laid.dropped.iter().find(|one| one.place == format!("tools[{at}]"))?;
            Some((tool.replaces.clone(), Err(why.message.clone())))
        });
        let mut stands: Stands =
            dropped.chain(laid.tools.iter().map(|(place, tool)| (place.clone(), whole(tool)))).collect();
        let known = self.known();
        let permits = known.permits_after(&self.jobs.memory.recalled);
        stands.extend(permits.withhold(&known.library));
        (stands, permits)
    }

    /// What is in memory of the archive `of`: the one in force, or the account's while that of a practice copy is. Of a copy
    /// that was left there is nothing any more.
    fn memory_of(&mut self, of: &Arc<()>) -> Option<&mut Memory> {
        let account = self.account.as_mut().map(|account| &mut account.memory);
        std::iter::once(&mut self.jobs.memory).chain(account).find(|memory| Arc::ptr_eq(&memory.of, of))
    }
}

/// What the program has in memory of one archive: the account's, or that of a practice copy. Each has its own, so that nothing
/// that is saved, agreed to or ended in the one is in force in the other ([`super::practice`]).
#[derive(Default)]
pub(super) struct Memory {
    /// Which archive this is of, for the jobs that were asked for it.
    of: Arc<()>,
    /// [`Overlay::known`]; `None` until it is asked for.
    known: Mutex<Option<Arc<Known>>>,
    /// The texts that the solver agrees to with a job whose answer was not taken yet, each with the job's number.
    agreeing: BTreeMap<String, u64>,
    /// The texts whose consent ended, each with the number of the job that writes it down. Only a later consent takes one off,
    /// whatever became of that job.
    recalled: BTreeMap<String, (u64, Ended)>,
    /// Those of them that ended by themselves and that the disk did not take. The next request tries again.
    unwritten: BTreeSet<String>,
}

impl Memory {
    fn known(&self) -> MutexGuard<'_, Option<Arc<Known>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The copies in use of `stands` with the library that may be used, and the consents, by what is in memory. No file is read.
    pub(super) fn over(&self, stands: &Stands) -> (Stands, Permits) {
        let known = self.known().clone().unwrap_or_else(|| Arc::new(Known::none(NOT_READ)));
        let permits = known.permits_after(&self.recalled);
        (with_versions(stands, permits.withhold(&known.library)), permits)
    }

    /// The texts whose consent ended, each with whether its file changed.
    pub(super) fn ended(&self) -> BTreeMap<String, bool> {
        self.recalled.iter().map(|(digest, (_, ended))| (digest.clone(), *ended == Ended::Changed)).collect()
    }

    /// The archive is `archive` now: the same files in another folder.
    pub(super) fn goes_on_in(&mut self, archive: Option<Archive>) {
        if let Some(known) = &mut *self.known() {
            Arc::make_mut(known).permits.goes_on_in(archive);
        }
    }
}

/// The copies in use of `stands` with `versions` in the place of the library.
fn with_versions(stands: &Stands, versions: Stands) -> Stands {
    let copies = stands.iter().filter(|(name, _)| !name.contains('@'));
    let mut stands: Stands = copies.map(|(name, stand)| (name.clone(), stand.clone())).collect();
    stands.extend(versions);
    stands
}

/// The library and the consents of an archive.
#[derive(Clone)]
struct Known {
    /// Every version of the library, also those that may not run.
    library: Stands,
    permits: Permits,
}

impl Known {
    fn none(why: &str) -> Known {
        Known { library: unread(why), permits: Permits::closed(why) }
    }

    /// The permits with the texts stopped whose consent ended since the disk was read.
    fn permits_after(&self, recalled: &BTreeMap<String, (u64, Ended)>) -> Permits {
        let mut permits = self.permits.clone();
        recalled.iter().for_each(|(digest, (_, ended))| permits.recall(digest, *ended));
        permits
    }
}

/// A library that nobody can read now.
fn unread(why: &str) -> Stands {
    Stands::from([(UNREAD.to_owned(), Err(why.to_owned()))])
}

/// The versions of `library` for the imports that name them. The digest of a version covers its file, and the file has the
/// version's own record; what somebody put together otherwise is not used.
fn versions(library: &Library) -> Stands {
    let one = |(module, number, version): (&String, &u32, &Version)| {
        let read = |made: &Made| {
            let kept = kept(std::slice::from_ref(&made.own))?;
            let is = &kept.line()[0].0;
            let named = Script::read(made.own.text.as_bytes()).map_or_else(Vec::new, |script| script.versions());
            if is.origin().is_some() || is.key().module != *module || !named.iter().eq(made.uses.keys()) {
                return Err("its file does not belong to its text".to_owned());
            }
            Ok(Stand { digest: version.digest.clone(), kept })
        };
        (versioned(module, *number), version.held.as_ref().map_err(Clone::clone).and_then(read))
    };
    let all = library.iter().flat_map(|(module, of)| of.iter().map(move |(number, version)| (module, number, version)));
    all.map(one).collect()
}

/// Whether two libraries hold the same versions with the same reasons.
fn same(one: &Stands, other: &Stands) -> bool {
    let of = |stands: &Stands| -> Vec<_> {
        let digest =
            |stand: &Result<Stand, String>| stand.as_ref().map(|stand| stand.digest.clone()).map_err(Clone::clone);
        stands.iter().map(|(name, stand)| (name.clone(), digest(stand))).collect()
    };
    of(one) == of(other)
}

/// What a job answers: the answer or the words of its refusal.
#[derive(Clone)]
struct Told {
    answer: Result<Value, String>,
    /// Whether the disk has another state of the overlay by now than the program.
    moved: bool,
    /// The solver's library and the consents, where the job read them.
    known: Option<Arc<Known>>,
    /// The digest of the text that the solver agreed to with this job, now that the disk has the consent.
    agreed: Option<String>,
}

impl From<Result<Value, String>> for Told {
    fn from(answer: Result<Value, String>) -> Told {
        Told { answer, moved: false, known: None, agreed: None }
    }
}

type Work = Box<dyn FnOnce() -> Told + Send>;

/// Who asked for a job.
struct Asked {
    number: u64,
    /// The archive that it was asked for ([`Memory`]).
    of: Arc<()>,
    list: bool,
    /// The text whose consent ended by itself, where the job writes that down. Nobody asked, so nobody is answered.
    ends: Option<String>,
    /// The session, where the answer has a text that goes into a script of it.
    into: Option<Option<Arc<()>>>,
}

/// The jobs of one handle: one runs, the others wait in their order.
#[derive(Default)]
pub(super) struct Jobs {
    stop: Arc<AtomicBool>,
    worker: Option<Worker<Work, Told>>,
    last: u64,
    runs: Option<Asked>,
    waits: VecDeque<(Asked, Work)>,
    done: VecDeque<(Asked, Told)>,
    watch: Option<WorkerWatch>,
    /// Of the archive in force.
    pub(super) memory: Memory,
    /// The ends of consents that the disk did not take, each with its archive, until [`write_again`] looks at them.
    failed: Vec<(Arc<()>, String)>,
    last_read: LastRead,
}

impl Drop for Jobs {
    /// The worker's own drop then joins its thread.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Jobs {
    /// Takes `work` on and gives its number. A newer list takes the place of one that waits, which nobody answers then.
    fn give(&mut self, list: bool, into: Option<Option<Arc<()>>>, work: Work) -> u64 {
        if list {
            self.waits.retain(|(asked, _)| !asked.list);
        }
        self.push(list, None, into, work)
    }

    fn push(&mut self, list: bool, ends: Option<String>, into: Option<Option<Arc<()>>>, work: Work) -> u64 {
        self.last += 1;
        let of = Arc::clone(&self.memory.of);
        self.waits.push_back((Asked { number: self.last, of, list, ends, into }, work));
        self.turn();
        self.last
    }

    /// Has the end of the consent for the text with `digest` written down, which its file brought.
    fn end(&mut self, digest: String, on: Ground) {
        let of = digest.clone();
        let work = Box::new(move || packages::outdate(&on, &of).into());
        let number = self.push(false, Some(digest.clone()), None, work);
        self.memory.recalled.insert(digest, (number, Ended::Changed));
    }

    /// Takes in what is finished and starts the next one. It never waits.
    fn turn(&mut self) {
        loop {
            if let Some(asked) = self.runs.take() {
                let told = match self.worker.as_ref().map(|worker| worker.done.try_recv()) {
                    Some(Ok(told)) => told,
                    Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                        self.runs = Some(asked);
                        return;
                    }
                    _ => {
                        self.worker = None;
                        Told::from(Err("the program could not do this beside the window; try again".to_owned()))
                    }
                };
                match asked.ends {
                    None => self.done.push_back((asked, told)),
                    Some(digest) if told.answer.is_err() => self.failed.push((asked.of, digest)),
                    Some(_) => {}
                }
            }
            let Some((asked, work)) = self.waits.pop_front() else { return };
            let lost = |_| Told::from(Err("this did not end, by a fault of the program; try again".to_owned()));
            let run = move |work: Work| catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(lost);
            self.worker = self.worker.take().or_else(|| Worker::start("c600-shell-copies", run));
            self.worker = self.worker.take().filter(|worker| worker.submit(work).is_ok());
            self.runs = Some(asked);
        }
    }
}

/// The finished answer that is the oldest, or that none is there ([`super::m6h_overlay_copies`]).
fn take(shell: &mut ShellHost) -> Result<Value, Failure> {
    // While keys are answered on their own thread, the session is with them.
    let settled = shell.settle_keys(crate::keys::Wait::No)?;
    let now = layer(shell).map(|layer| Arc::clone(layer.instance()));
    let jobs = &mut held(shell)?.jobs;
    jobs.turn();
    let done = if settled { jobs.done.pop_front() } else { None };
    let waits = jobs.runs.is_some() || !jobs.done.is_empty();
    let (number, Told { mut answer, moved, known, agreed }) = match &done {
        None => (Value::Null, Ok(Value::Null).into()),
        Some((asked, told)) => (Value::Int(asked.number as i64), told.clone()),
    };
    let of = done.as_ref().map(|(asked, _)| (asked.number, Arc::clone(&asked.of)));
    let into = done.and_then(|(asked, _)| asked.into);
    if into.is_some_and(|of| of.as_ref().map(Arc::as_ptr) != now.as_ref().map(Arc::as_ptr)) {
        answer = Err("another solve is open now, so this text is not given; ask for it again".to_owned());
    }
    if let (Some((number, of)), Some(overlay)) = (of, shell.overlay.as_mut()) {
        let in_force = Arc::ptr_eq(&of, &overlay.jobs.memory.of);
        if let Some(memory) = overlay.memory_of(&of) {
            memory.agreeing.retain(|_, by| *by != number);
            memory.recalled.retain(|recalled, (by, _)| agreed.as_ref() != Some(recalled) || *by > number);
            if let Some(known) = known {
                let had = memory.known().replace(Arc::clone(&known));
                let is_same = had.is_some_and(|had| same(&had.library, &known.library));
                let permits = known.permits_after(&memory.recalled);
                // What was asked for another archive is in force once that one is.
                if in_force && !(is_same && *shell.bench.permits() == permits) {
                    let stands = with_versions(&shell.bench.stands(), permits.withhold(&known.library));
                    shell.bench.stand(stands, permits);
                }
            }
        }
    }
    if moved {
        refresh(shell, None)?;
    }
    let (answer, refused) = answer.map_or_else(|why| (Value::Null, text(&why)), |answer| (answer, Value::Null));
    Ok(json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("number", number),
        ("answer", answer),
        ("refused", refused),
        ("waits", Value::Bool(waits)),
    ]))
}

/// The digest of a text as a request has it, with `sha256:` before it or without; empty for anything else.
fn of_a_text(digest: &str) -> String {
    let digest = digest.strip_prefix("sha256:").unwrap_or(digest);
    let is = digest.len() == 64 && digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if is {
        digest.to_owned()
    } else {
        String::new()
    }
}

/// Answers `request` ([`super::m6h_overlay_copies`]).
pub(super) fn ask(shell: &mut ShellHost, request: &str) -> Result<Value, Failure> {
    let request = json::parse(request.as_bytes()).ok();
    let fields = request.as_ref().and_then(Value::as_object);
    let word = |name: &str| fields.and_then(|fields| fields.get(name)?.as_str()).unwrap_or_default().to_owned();
    let names: Vec<&str> = fields.into_iter().flat_map(BTreeMap::keys).map(String::as_str).collect();
    let (module, digest) = (word("module"), word("digest"));
    let what = word("do");
    let text_of = of_a_text(&digest);
    let job: Box<dyn FnOnce(Ground) -> Told + Send> = match (&*what, names.as_slice()) {
        ("stands", ["do"]) => return Ok(standing(&shell.bench.stands(), None)),
        ("stands", ["do", "text"]) => return Ok(standing(&shell.bench.stands(), Some(&word("text")))),
        ("take", ["do"]) => return take(shell),
        ("list", ["do"]) => Box::new(list),
        ("copy", ["do", "module"]) => Box::new(move |on| copy(&on, &module, None).into()),
        ("copy", ["digest", "do", "module"]) => Box::new(move |on| copy(&on, &module, Some(&digest)).into()),
        ("text", ["digest", "do", "module"]) => Box::new(move |on| {
            let given = match version(&module) {
                Some(_) => on.version((&module, &digest)),
                None => on.line((&module, &digest)).map(|(_, kept)| kept),
            };
            let given = given.and_then(|kept| note(&on, &kept).map(|()| kept));
            given.map(|kept| self::given(&kept, &digest, Vec::new())).into()
        }),
        ("check", ["digest", "do", "module"]) => Box::new(move |on| check(&on, (&module, &digest), None).into()),
        ("check", ["digest", "do", "module", "text"]) => {
            let changed = word("text");
            Box::new(move |on| check(&on, (&module, &digest), Some(&changed)).into())
        }
        ("keep", ["digest", "do", "module", "text"]) => {
            let changed = word("text");
            Box::new(move |on| keep(&on, (&module, &digest), &changed).into())
        }
        ("save", ["do", "text"]) => {
            let written = word("text");
            Box::new(move |on| after(&on, save(&on, &written)))
        }
        ("package", ["do", "text"]) => {
            let file = word("text");
            Box::new(move |on| packages::package(&on, &file).into())
        }
        ("withdraw" | "script", ["digest", "do"]) | ("agree", ["digest", "do", "sheet"]) if text_of.is_empty() => {
            return Err((M6H_E_INVALID_ARGUMENT, "`digest` is not the SHA-256 of a text".to_owned()));
        }
        ("script", ["digest", "do"]) => {
            shell.drain_keys()?;
            let opened = opened(shell, &text_of);
            Box::new(move |on| packages::script(&on, opened).into())
        }
        ("agree", ["digest", "do", "sheet"]) => {
            let (digest, sheet) = (text_of.clone(), of_a_text(&word("sheet")));
            if sheet.is_empty() {
                return Err((M6H_E_INVALID_ARGUMENT, "`sheet` is not one that the program showed".to_owned()));
            }
            shell.drain_keys()?;
            let opened = opened(shell, &digest);
            let services = shell.turns.as_mut().map(|turns| turns.services());
            let two = services.is_some_and(|services| shell.bench.has_two_texts(&digest, services));
            Box::new(move |on| {
                if two {
                    return Told::from(Err(format!("{}{}", packages::NO_CONSENT, packages::TWO_TEXTS)));
                }
                let answer = packages::agree(&on, &digest, &sheet, opened);
                let agreed = answer.as_ref().is_ok_and(|answer| answer.get("agreed") == Some(&Value::Bool(true)));
                Told { agreed: agreed.then_some(digest), ..after(&on, answer) }
            })
        }
        ("withdraw", ["digest", "do"]) => {
            let digest = text_of.clone();
            Box::new(move |on| after(&on, packages::withdraw(&on, &digest)))
        }
        ("remove", ["do", "name"]) => {
            let (name, open) = (word("name"), open_scripts(shell));
            // The program keeps no list of the modules that recordings name, so of the copies only a file that was set aside
            // goes.
            Box::new(move |on| match remove(&on, &name, &open) {
                Ok(()) => list(on),
                Err(why) => after(&on, Err(why)),
            })
        }
        ("restore", ["digest", "do", "name", "version"]) => {
            let number = fields.and_then(|fields| u32::try_from(fields.get("version")?.as_i64()?).ok());
            let number = number.ok_or((M6H_E_INVALID_ARGUMENT, "`version` is no number of a version".to_owned()))?;
            let name = word("name");
            Box::new(move |on| match on.archive().and_then(|archive| archive.restore(&name, number, &digest)) {
                Ok(()) => list(on),
                Err(why) => after(&on, Err(why)),
            })
        }
        _ => return Err((M6H_E_INVALID_ARGUMENT, "this is no request about your own copies".to_owned())),
    };
    shell.drain_keys()?;
    write_ends(shell);
    write_again(shell);
    let ground = Ground::of(shell)?;
    let now = layer(shell).map(|layer| Arc::clone(layer.instance()));
    let into = matches!(&*what, "copy" | "text").then_some(now);
    let number = held(shell)?.jobs.give(what == "list", into, Box::new(move || job(ground)));
    let has = shell.bench.permits().has_consent(&text_of);
    let memory = &mut held(shell)?.jobs.memory;
    if what == "agree" {
        memory.agreeing.insert(text_of, number);
    } else if what == "withdraw" && (has || memory.agreeing.contains_key(&text_of)) {
        // The text stops now. The disk has it once the job is done.
        memory.recalled.insert(text_of.clone(), (number, Ended::TakenBack));
        shell.bench.recall(&text_of, Ended::TakenBack);
    }
    Ok(json::object([("version", Value::Int(OVERLAY_VERSION)), ("number", Value::Int(number as i64))]))
}

/// Has the consents that ended with a change of their file written down as ended, beside the frame. Every frame calls it: it
/// waits for nothing, and before the overlay is laid the ends stay with the bench.
pub(crate) fn write_ends(shell: &mut ShellHost) {
    if shell.bench.has_ended() && Ground::of(shell).is_ok() {
        for digest in shell.bench.ended() {
            end(shell, digest);
        }
    }
    // Nobody asks after such a job.
    let waits = |jobs: &Jobs| jobs.waits.iter().any(|(asked, _)| asked.ends.is_some());
    if let Some(overlay) = shell.overlay.as_mut().filter(|overlay| waits(&overlay.jobs)) {
        overlay.jobs.turn();
    }
}

/// Tries once more to write down what the disk did not take. A text that the solver agrees to anew meanwhile waits for what
/// becomes of that.
fn write_again(shell: &mut ShellHost) {
    let Some(overlay) = shell.overlay.as_mut() else { return };
    for (of, digest) in std::mem::take(&mut overlay.jobs.failed) {
        // Those of the account wait until it is in force again.
        overlay.memory_of(&of).into_iter().for_each(|memory| memory.unwritten.extend([digest.clone()]));
    }
    let memory = &mut overlay.jobs.memory;
    memory.unwritten.retain(|digest| memory.recalled.contains_key(digest));
    let (wait, again) =
        std::mem::take(&mut memory.unwritten).into_iter().partition(|digest| memory.agreeing.contains_key(digest));
    memory.unwritten = wait;
    BTreeSet::into_iter(again).for_each(|digest| end(shell, digest));
}

fn end(shell: &mut ShellHost, digest: String) {
    if let (Ok(ground), Some(overlay)) = (Ground::of(shell), shell.overlay.as_mut()) {
        overlay.jobs.end(digest, ground);
    }
}

/// The open script that has the text with `digest`: the one that the field shows, or another.
fn opened(shell: &mut ShellHost, digest: &str) -> Option<Opened> {
    let (came, shown) = shell.bench.whose(digest);
    let services = shell.turns.as_mut()?.services();
    let mut scripts = services.scripts();
    scripts.retain(|script| script.digest == digest);
    let at = scripts.iter().position(|script| shown.as_ref() == Some(&script.id)).unwrap_or(0);
    let id = scripts.into_iter().nth(at)?.id;
    let (source, documents) = (services.script_text(&id)?, services.beside()?);
    Some(Opened { id, source, digest: digest.to_owned(), came, documents })
}

/// The open script whose consent what is made of `leans` runs by, if any, with its documents for a thread beside the frame. From
/// now on that consent ends with a change of its file.
pub(crate) fn file_of(shell: &mut ShellHost, permits: &Permits, leans: &[Lean]) -> Option<(String, DocumentWorker)> {
    permits.script(leans)?;
    let opened = opened(shell, leans.iter().find_map(Lean::own_text)?)?;
    shell.bench.goes_on(&opened.id, leans);
    Some((opened.id, opened.documents))
}

/// What a job has of the program and of the open session, as they were when it was asked for. It looks at neither itself.
struct Ground {
    store: Store,
    archive: Result<Archive, String>,
    product: Product,
    /// The copies in use, by their shipped modules.
    tools: BTreeMap<String, Tool>,
    judged: Judged,
    /// The copies in use and the library as the program has them in memory, without the versions that may not run.
    stands: Arc<Stands>,
    /// The texts whose consent ended in this sitting.
    recalled: Vec<(String, Ended)>,
    last_read: LastRead,
    /// The workspace record in which the open session has its texts looked up ([`crate::programs`]): the account's, or that
    /// of a measured run or a practice copy.
    texts: Result<Texts, String>,
    /// The account's, where that is another one.
    account: Option<Texts>,
    /// The digest of each open script that is saved.
    saved: Vec<String>,
    stop: Arc<AtomicBool>,
    watch: Option<WorkerWatch>,
}

impl Ground {
    fn of(shell: &mut ShellHost) -> Result<Ground, Failure> {
        let texts = shell.bench.texts().ok_or_else(|| "nothing tells here whose a text is".to_owned());
        let account = shell.bench.account_texts();
        let scripts = shell.turns.as_mut().map(|turns| turns.services().scripts()).unwrap_or_default();
        let stands = shell.bench.stands();
        let overlay = held(shell)?;
        let not_laid = || refuse("the overlay is not laid yet");
        let (laid, stop) = (overlay.laid.as_ref().ok_or_else(not_laid)?, Arc::clone(&overlay.jobs.stop));
        let (store, memory) = (overlay.store()?.clone(), &overlay.jobs.memory);
        Ok(Ground {
            texts: store.archive().and(texts),
            account,
            archive: store.archive().map(|archive| archive.until(&stop)),
            store,
            product: overlay.product.clone().ok_or_else(not_laid)?,
            tools: laid.tools.clone(),
            judged: overlay.judged.clone(),
            stands,
            recalled: memory.recalled.iter().map(|(digest, (_, ended))| (digest.clone(), *ended)).collect(),
            last_read: Arc::clone(&overlay.jobs.last_read),
            saved: scripts.into_iter().filter(|script| !script.unsaved).map(|script| script.digest).collect(),
            stop,
            watch: overlay.jobs.watch.clone(),
        })
    }

    fn archive(&self) -> Result<&Archive, String> {
        self.archive.as_ref().map_err(Clone::clone)
    }

    /// The copy that a caller names by its module and its digest, with every file of its line checked.
    fn line(&self, (module, digest): (&str, &str)) -> Result<(&Archive, Kept), String> {
        let archive = self.archive()?;
        Ok((archive, kept(&archive.line(module, digest)?)?))
    }

    /// The library as the archive has it now, and the same for the imports that name its versions.
    fn library(&self) -> Result<(Library, Stands), String> {
        let library = self.archive()?.library()?;
        let stands = versions(&library);
        Ok((library, stands))
    }

    /// The permits for `library`, all its versions as the archive has them now.
    fn permits(&self, library: &Stands) -> Permits {
        let mut permits =
            self.archive.as_ref().map_or_else(|why| Permits::closed(why), |archive| Permits::of(archive, library));
        self.recalled.iter().for_each(|(digest, ended)| permits.recall(digest, *ended));
        permits
    }

    /// The copies in use with what may be used of `library`.
    fn open(&self, library: &Stands) -> Stands {
        self.over(self.permits(library).withhold(library))
    }

    /// The copies in use with `versions` in the place of those of the program's memory.
    fn over(&self, versions: Stands) -> Stands {
        with_versions(&self.stands, versions)
    }

    /// The version that a caller names by [`versioned`] and its digest.
    fn version(&self, (name, digest): (&str, &str)) -> Result<Kept, String> {
        match self.library()?.1.remove(name) {
            Some(Ok(stand)) if stand.digest == digest => Ok(stand.kept),
            Some(Err(why)) => Err(format!("{name} cannot be used: {why}")),
            _ => Err(format!("there is no {name} with this digest; look at the list again")),
        }
    }

    fn texts(&self) -> Result<&Texts, String> {
        self.texts.as_ref().map_err(Clone::clone)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// `answer` with the library as it is after it: also a write that is refused may have changed a part.
fn after(on: &Ground, answer: Result<Value, String>) -> Told {
    let known =
        |(_, library): (Library, Stands)| Some(Known { permits: Permits::of(on.archive().ok()?, &library), library });
    Told { known: on.library().ok().and_then(known).map(Arc::new), ..answer.into() }
}

fn list(on: Ground) -> Told {
    let mut store = on.store.clone();
    // A file that does not read changes nothing of what is in force.
    let _ = store.refresh();
    // Before anything is looked up in the archive, whose files are nobody's without its name.
    let mended = mended(&on.archive);
    let file = File { tools: store.overlay().tools.clone(), ..File::default() };
    let judge = &mut |tool: &Tool, line: &[Own]| on.judged.of(tool, line);
    let copies = on.archive.as_ref().map(|archive| archive.found(&[&file], judge)).unwrap_or_default();
    let laid = lay(&Product { copies: Some(copies), ..on.product.clone() }, &file);
    let moved = store.overlay() != on.store.overlay() || laid.tools != on.tools;
    let or_null = |why: Option<&str>| why.map_or(Value::Null, text);
    let entry = |(at, tool): (usize, &Tool)| {
        let why = laid.dropped.iter().find(|one| one.place == format!("tools[{at}]"));
        json::object([
            ("replaces", text(&tool.replaces)),
            ("module", text(&tool.module)),
            ("digest", text(&tool.digest)),
            ("in_use", Value::Bool(laid.tools.get(&tool.replaces) == Some(tool))),
            ("reason", or_null(why.map(|one| &*one.message))),
        ])
    };
    let one = |archive: &Archive, name: &str, held: &Held| {
        on.watch.iter().for_each(|watch| watch());
        let (module, read) = match held {
            Held::Whole(own) => {
                let line = archive.line(&own.module, name);
                (Some(&*own.module), line.and_then(|line| Ok((kept(&line)?, line))))
            }
            Held::Damaged(why) => (None, Err(why.clone())),
            Held::SetAside => (None, Err("it was damaged, and nothing uses it".to_owned())),
        };
        let state = match (held, &read) {
            (Held::SetAside, _) => "set-aside",
            (_, Err(_)) => "damaged",
            (_, Ok(_)) => "whole",
        };
        let (of, line, outdated, why) = match read {
            Err(why) => (None, Vec::new(), false, Some(why)),
            Ok((kept, line)) => {
                let (replaces, module) = (place(&kept).to_owned(), line[0].module.clone());
                let why = on.judged.of(&Tool { replaces, module, digest: name.to_owned() }, &line).err();
                (Some(place(&kept).to_owned()), lineage(&kept), kept.outdated(), why)
            }
        };
        json::object([
            ("name", text(name)),
            ("state", text(state)),
            ("module", or_null(module)),
            ("replaces", or_null(of.as_deref())),
            ("line", Value::Array(line.iter().map(|name| text(name)).collect())),
            ("outdated", Value::Bool(outdated)),
            ("in_use", Value::Bool(laid.tools.values().any(|tool| tool.digest == name))),
            ("reason", or_null(why.as_deref())),
        ])
    };
    let ((copies, library), why) = match on.archive().and_then(|archive| Ok((archive.all()?, archive))) {
        Ok(((files, library), archive)) => {
            ((files.iter().map(|(name, held)| one(archive, name, held)).collect(), library), None)
        }
        Err(why) => ((Vec::new(), Library::new()), Some(why)),
    };
    let read = why.as_ref().map_or_else(|| versions(&library), |why| unread(why));
    let permits = why.as_ref().map_or_else(|| on.permits(&read), |why| Permits::closed(why));
    let stands = on.over(permits.withhold(&read));
    let told = mended.iter().chain(&why).map(|line| text(line)).collect();
    let modules = catalogue().iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| text(name)).collect();
    let answer = json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("safe_mode", Value::Bool(*store.found() == Found::SafeMode)),
        ("modules", Value::Array(modules)),
        ("entries", Value::Array(file.tools.iter().enumerate().map(entry).collect())),
        ("copies", Value::Array(copies)),
        ("library", shelf(&library, &read, &permits, &stands)),
        ("consents", permits.list(&read)),
        ("take", Value::Array(takes(&stands))),
        ("told", Value::Array(told)),
    ]);
    // What this sitting stopped is laid over it by whoever takes it in.
    let known = Known { permits: permits.of_the_disk(), library: read };
    Told { answer: Ok(answer), moved, known: Some(Arc::new(known)), agreed: None }
}

/// The solver's library for the window: each module with its versions, those that were removed too, and which versions use it.
/// `read` has all that can be read, and `stands` what `permits` lets be used of it.
fn shelf(library: &Library, read: &Stands, permits: &Permits, stands: &Stands) -> Value {
    // Whose a version is stays known where it may not run.
    let (origin, class, last) = (classes(read), classes(stands), newest(stands));
    let number = |number: u32| Value::Int(number.into());
    let version = |module: &str, of: u32, version: &Version| {
        let (name, class) = (versioned(module, of), class.get(&versioned(module, of)));
        let origin = origin.get(&name).and_then(|class| class.as_ref().ok());
        // Of a removed one it is said why it cannot be brought back, since none can be used.
        let (saved, why) = match &version.removed {
            Some(removed) => (removed.saved, removed.why.as_ref()),
            None => (version.held.as_ref().ok().map(|made| made.saved), class.and_then(|class| class.as_ref().err())),
        };
        let why = why.map(String::as_str);
        let kept = read.get(&name).and_then(|stand| stand.as_ref().ok());
        json::object([
            ("version", number(of)),
            ("digest", text(&version.digest)),
            ("removed", Value::Bool(version.removed.is_some())),
            ("saved", saved.map_or(Value::Null, Value::Int)),
            ("origin", origin.map_or(Value::Null, |class| text(class.name()))),
            ("reason", why.map_or(Value::Null, text)),
            ("consent", kept.map_or(Value::Null, |stand| permits.of_version(&stand.kept, stands))),
        ])
    };
    let mut used: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for (user, of) in library.iter().flat_map(|(user, versions)| versions.iter().map(move |of| (user, of))) {
        for name in of.1.held.iter().flat_map(|made| made.uses.keys()) {
            let Some((module, on)) = self::version(name) else { continue };
            used.entry(module).or_default().push(json::object([
                ("name", text(user)),
                ("version", number(*of.0)),
                ("on", number(on)),
                ("newest", last.get(module).map_or(Value::Null, |last| number(*last))),
            ]));
        }
    }
    let row = |(module, versions): (&String, &BTreeMap<u32, Version>)| {
        json::object([
            ("name", text(module)),
            ("versions", Value::Array(versions.iter().map(|(of, one)| version(module, *of, one)).collect())),
            ("used_by", Value::Array(used.remove(&**module).unwrap_or_default())),
        ])
    };
    Value::Array(library.iter().map(row).collect())
}

/// For the newest version of each module of the library, the edits of its text that take newer versions of what it imports.
fn takes(stands: &Stands) -> Vec<Value> {
    let of = |(module, number): (String, u32)| {
        let stand = stands.get(&versioned(&module, number))?.as_ref().ok()?;
        Some(newer(std::str::from_utf8(&stand.kept.line()[0].1).ok()?, stands, true))
    };
    newest(stands).into_iter().filter_map(of).flatten().collect()
}

/// The edits of `source` that take newer versions of the modules that it imports, one for each module: the place in Unicode
/// scalars, as the editor's field counts, and what comes there. With `judged`, `reason` says why the text would be refused after
/// that edit alone, where it is not now: that reads every module once more, so no frame asks for it.
fn newer(source: &str, stands: &Stands, judged: bool) -> Vec<Value> {
    let Some(script) = Script::read(source.as_bytes()) else { return Vec::new() };
    let wrong = |script: &Script| script.with(stands).1.into_iter().find_map(Result::err);
    let had = !judged || wrong(&script).is_some();
    let scalars = |at: usize| Value::Int(source[..at].chars().count() as i64);
    let offers = script.newer(stands).into_iter().map(|offer| {
        let next = [&source[..offer.at.start], &offer.text, &source[offer.at.end..]].concat();
        let why = Script::read(next.as_bytes()).filter(|_| !had).and_then(|next| wrong(&next));
        let reason = judged.then(|| ("reason", why.map_or(Value::Null, |why| text(&why.words))));
        let offer = [
            ("name", text(&script.module().unwrap_or_default())),
            ("module", text(&offer.module)),
            ("from", Value::Int(offer.from.into())),
            ("to", Value::Int(offer.to.into())),
            (
                "edit",
                json::object([
                    ("start", scalars(offer.at.start)),
                    ("end", scalars(offer.at.end)),
                    ("text", text(&offer.text)),
                ]),
            ),
        ];
        Value::Object(offer.into_iter().chain(reason).map(|(name, value)| (name.to_owned(), value)).collect())
    });
    offers.collect()
}

/// Makes a copy of the shipped module `module`, or of the copy with `digest`, under the next free name of its shipped module.
fn copy(on: &Ground, module: &str, digest: Option<&str>) -> Result<Value, String> {
    let (archive, from) = match digest {
        None => (on.archive()?, None),
        Some(digest) => on.line((module, digest)).map(|(archive, kept)| (archive, Some(kept)))?,
    };
    let shipped = from.as_ref().map_or(module, place);
    let (there, library) = archive.all()?;
    let mut names: BTreeSet<String> = on.store.overlay().tools.iter().map(|tool| tool.module.clone()).collect();
    names.extend(library.into_keys());
    names.extend(there.into_iter().filter_map(|(_, held)| match held {
        Held::Whole(own) => Some(own.module),
        _ => None,
    }));
    let free = |id: &String| !names.contains(id) && !catalogue().contains_key(id);
    let id = (2..).map(|n| format!("{shipped}_{n}")).find(free).expect("a free name");
    let copy = from.as_ref().map_or_else(|| Kept::of_shipped(shipped, &id), |from| from.copy(&id));
    let copy = copy.map_err(|why| format!("{module} is no module that may be copied ({})", why.code))?;
    // What the text is comes before the text, and both before anybody gets it.
    note(on, &copy)?;
    let saved = archive.keep(&own(&copy))?;
    Ok(given(&copy, &saved.digest, saved.told))
}

/// The answer of what stands in for the shipped modules and of the solver's library, for the editor's library
/// (`m6e_set_modules`). For the script `source` it has the texts of the versions that this one uses, only the names of the
/// others that can be used ([`needed`]), and the edits that take newer ones.
fn standing(stands: &Stands, source: Option<&str>) -> Value {
    let row = |(place, stand): (&String, &Result<Stand, String>)| {
        let of = |own: &Own| json::object([("record", text(&own.record)), ("text", text(&own.text))]);
        let (digest, line, why) = match stand {
            Ok(stand) => (text(&stand.digest), own(&stand.kept).iter().map(of).collect(), Value::Null),
            Err(why) => (Value::Null, Vec::new(), text(why)),
        };
        json::object([("replaces", text(place)), ("digest", digest), ("line", Value::Array(line)), ("reason", why)])
    };
    let rows = |stands: &Stands| Value::Array(stands.iter().map(row).collect());
    let mut answer = vec![("version", Value::Int(OVERLAY_VERSION))];
    match source {
        None => answer.push(("stands", rows(stands))),
        Some(source) => answer.extend([
            ("stands", rows(&needed(source.as_bytes(), stands))),
            ("take", Value::Array(newer(source, stands, false))),
        ]),
    }
    Value::Object(answer.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// The answer that names a copy and has its text.
fn given(kept: &Kept, digest: &str, told: Vec<String>) -> Value {
    json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("module", text(module(kept))),
        ("digest", text(digest)),
        ("replaces", text(place(kept))),
        ("line", Value::Array(lineage(kept).iter().map(|name| text(name)).collect())),
        ("text", text(&own(kept)[0].text)),
        ("told", Value::Array(told.iter().map(|one| text(one)).collect())),
    ])
}

/// What `text`, or the copy's own text, would be in the place of the shipped module. Nothing is written.
fn check(on: &Ground, of: (&str, &str), changed: Option<&str>) -> Result<Value, String> {
    let (_, had) = on.line(of)?;
    let next = changed.map_or_else(|| Ok(had.clone()), |text| had.revised(text.as_bytes()).map_err(|why| why.words));
    let why = next.and_then(|next| fits(&next, module(&next), place(&next))).err();
    let source = changed.map_or(&*had.line()[0].1, str::as_bytes);
    let export = |(name, became): (String, Became)| {
        let became = match became {
            Became::Same => "same",
            Became::Other => "other",
            Became::Added => "added",
        };
        json::object([("name", text(&name)), ("became", text(became))])
    };
    let exports = exports(place(&had), source).unwrap_or_default().into_iter().map(export).collect();
    Ok(json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("module", text(of.0)),
        ("replaces", text(place(&had))),
        ("fits", Value::Bool(why.is_none())),
        ("reason", why.as_deref().map_or(Value::Null, text)),
        ("exports", Value::Array(exports)),
    ]))
}

/// Keeps `changed` as the next text of the copy `of`, beside the one before, on the shipped module as it is now. Nothing is in
/// use by it.
fn keep(on: &Ground, of: (&str, &str), changed: &str) -> Result<Value, String> {
    let (archive, had) = on.line(of)?;
    let next = had.revised(changed.as_bytes()).map_err(|why| why.words)?;
    fits(&next, of.0, place(&next))?;
    known(on, changed, &next)?;
    let saved = archive.keep(&own(&next))?;
    Ok(given(&next, &saved.digest, saved.told))
}

/// Saves `written`, the text of a script of the session that the solver wrote or got from somebody, as the next version of the
/// module that it names. Its class is the one that [`found`] has for it, and stays with the version.
fn save(on: &Ground, written: &str) -> Result<Value, String> {
    let archive = on.archive()?;
    let library = on.library()?.1;
    let permits = on.permits(&library);
    let why = match found(on, written)? {
        // The solver agreed to these very bytes as another author's.
        Finding::Came(Came::Own) if permits.has_consent(&sha256_hex(written.as_bytes())) => Ok(Ingress::Import),
        Finding::Came(Came::Own) => Ok(Ingress::Local),
        Finding::Came(Came::Imported { .. }) => Ok(Ingress::Import),
        Finding::Came(Came::Forked { lineage, .. }) => {
            Err(format!("it is a copy of {}, which is kept as a copy and has no versions", lineage.join(", from ")))
        }
        Finding::Came(Came::Unknown) => Err(UNKNOWN.to_owned()),
        Finding::Nothing => Err(SAVE_FIRST.to_owned()),
        Finding::Unreadable => Err(NO_RECORD.to_owned()),
    };
    let ingress = why.map_err(|why| format!("this text was not saved as a module: {why}"))?;
    let kept = Kept::own(written.as_bytes(), ingress).map_err(|why| why.words)?;
    let name = module(&kept).to_owned();
    if on.store.overlay().tools.iter().any(|tool| tool.module == name) {
        let why = "your copy of a module of the program has this name; give yours another";
        return Err(format!("{name} was not saved: {why}"));
    }
    let shelved = shelve(&kept, &on.over(permits.withhold(&library))).map_err(|why| why.words)?;
    let (number, saved) = archive.save(&own(&kept)[0], &shelved.uses)?;
    Ok(json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("module", text(&name)),
        ("number", Value::Int(number.into())),
        ("digest", text(&saved.digest)),
        ("origin", text(shelved.author.name())),
        ("told", Value::Array(saved.told.iter().map(|one| text(one)).collect())),
    ]))
}

/// The open scripts of the session: what the solver calls each, and its text.
fn open_scripts(shell: &mut ShellHost) -> Vec<(String, String)> {
    let Some(turns) = shell.turns.as_mut() else { return Vec::new() };
    let services = turns.services();
    let Ok((_, documents)) = services.documents() else { return Vec::new() };
    let one = |script: crate::services::Script| {
        let contents =
            documents.with(|store| store.document(&script.id).ok()?.get("contents")?.as_str().map(str::to_owned));
        let name = services.document_name(&script.id);
        Some((
            name.map_or_else(|| "a script without a file".to_owned(), |name| format!("the script {name}")),
            contents?,
        ))
    };
    services.scripts().into_iter().filter_map(one).collect()
}

/// Removes the file `name`: a version of the library that no other version and no open script names, or one that was set
/// aside. Nobody knows here what the scripts of closed solves and the saved runs name, since the program keeps no list of
/// them; so the archive keeps the text of a version.
fn remove(on: &Ground, name: &str, open: &[(String, String)]) -> Result<(), String> {
    let archive = on.archive()?;
    let library = archive.library()?;
    let mut all = library.iter().flat_map(|(module, of)| of.iter().map(move |(number, one)| (module, number, one)));
    if let Some((module, number, _)) = all.find(|(.., one)| one.digest == name && one.removed.is_none()) {
        let name = versioned(module, *number);
        let uses = |text: &str| Script::read(text.as_bytes()).is_some_and(|script| script.versions().contains(&name));
        if let Some((script, _)) = open.iter().find(|(_, text)| uses(text)) {
            return Err(format!("your module {name} stays: {script}, which is open, uses it"));
        }
    }
    archive.remove(name, None)
}

/// Writes down how the text of `kept` came: that it is a copy with its lineage, or the class that a version was saved with.
fn note(on: &Ground, kept: &Kept) -> Result<(), String> {
    let texts = on.texts()?;
    let (record, source) = &kept.line()[0];
    let origin = sha256_hex(source);
    let came = match (record.origin(), kept.with(|document| document.author())) {
        (Some(_), _) => Came::Forked { origin: origin.clone(), lineage: lineage(kept) },
        (None, Author::Own) => Came::Own,
        (None, Author::Imported) => Came::Imported { origin: origin.clone() },
        (None, _) => Came::Unknown,
    };
    let written = texts.note_now(&origin, &came, &|| on.stopped());
    let what = if record.origin().is_some() { "that it is a copy" } else { "whose text it is" };
    match (texts.look(&origin), &came) {
        (Finding::Came(Came::Forked { lineage: of, .. }), Came::Forked { lineage, .. })
            if written.is_ok() && of == *lineage =>
        {
            Ok(())
        }
        // The same bytes may be known as better ones here: the solver wrote them, whoever sent them since.
        (Finding::Came(is), _) if written.is_ok() && record.origin().is_none() && is.rank() <= came.rank() => Ok(()),
        _ => Err(format!(
            "the text of {} is not given yet: the program could not write down {what}{}; try again",
            module(kept),
            written.err().map(|why| format!(" ({why})")).unwrap_or_default()
        )),
    }
}

const UNKNOWN: &str = "it is not known where it came from";
const SAVE_FIRST: &str = "save its script first, so that the program writes down where it came from";
const NO_RECORD: &str = "the program's list of your scripts does not read now; try again later";

/// What the workspace record has for `text`. The class of a script that was just saved is waited for.
///
/// A measured run has a record of its own, for which a text of the solver's is anybody's, and that of a practice copy knows
/// only what the solve knew when it was made. There the account's record says what the solver wrote or copied, of the text or
/// of the one that it was typed into, as for a run (`Bench::is_the_solvers`).
fn found(on: &Ground, text: &str) -> Result<Finding, String> {
    let (noted, digest) = (noted(on, text)?, sha256_hex(text.as_bytes()));
    let Some(account) = &on.account else { return Ok(noted) };
    let of = match &noted {
        Finding::Nothing => vec![&digest],
        Finding::Came(Came::Imported { origin }) => vec![&digest, origin],
        _ => return Ok(noted),
    };
    let is_own = |found: &Finding| matches!(found, Finding::Came(Came::Own | Came::Forked { .. }));
    let own = of.into_iter().map(|digest| account.look(digest)).find(is_own);
    Ok(own.unwrap_or(noted))
}

/// The same of the record in which the open session has its texts looked up.
fn noted(on: &Ground, text: &str) -> Result<Finding, String> {
    let (texts, digest) = (on.texts()?, sha256_hex(text.as_bytes()));
    let until = Instant::now() + if on.saved.contains(&digest) { WRITTEN } else { Duration::ZERO };
    loop {
        match texts.look(&digest) {
            Finding::Nothing if Instant::now() < until && !on.stopped() => {
                std::thread::sleep(Duration::from_millis(10));
            }
            found => return Ok(found),
        }
    }
}

/// Refuses `text` unless the workspace record has it as a copy with the lineage of `kept`.
fn known(on: &Ground, text: &str, kept: &Kept) -> Result<(), String> {
    let why = match found(on, text)? {
        Finding::Came(Came::Forked { lineage: of, .. }) if of == lineage(kept) => return Ok(()),
        Finding::Came(Came::Forked { lineage: of, .. }) => format!("it is a copy of {}", of.join(", from ")),
        Finding::Came(Came::Own) => "the program knows it as your own text and not as a copy".to_owned(),
        Finding::Came(Came::Imported { .. }) => "it was imported".to_owned(),
        Finding::Came(Came::Unknown) => UNKNOWN.to_owned(),
        Finding::Nothing => SAVE_FIRST.to_owned(),
        Finding::Unreadable => NO_RECORD.to_owned(),
    };
    Err(format!("this text is not kept as {}: {why}", module(kept)))
}

/// The overlay that a preview's `request` asks for: `{"tool": {"replaces", "module", "digest"}}` puts that copy in the place of
/// the shipped module, `{"shipped": <a module>}` takes one back and `{"shipped": null}` all. `None` for another request.
pub(super) fn asked(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<Option<File>, Failure> {
    let (tool, shipped) = (request.get("tool"), request.get("shipped"));
    if tool.is_none() && shipped.is_none() {
        return Ok(None);
    }
    let overlay = held(shell)?;
    let now = overlay.store()?.overlay();
    let next = match (tool.and_then(Value::as_object), shipped, request.len()) {
        (Some(tool), None, 1) if tool.len() == 3 => {
            let word = |name: &str| tool.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
            let tool = Tool { replaces: word("replaces"), module: word("module"), digest: word("digest") };
            let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
            let wanted = File { tools: [&now.tools[..], std::slice::from_ref(&tool)].concat(), ..File::default() };
            replace(&Product { copies: Some(overlay.copies(&wanted)), ..product.clone() }, now, tool)
        }
        (None, Some(Value::String(place)), 1) => take_back(now, place),
        (None, Some(Value::Null), 1) if now.tools.is_empty() => {
            Err("every module is the built-in one already".to_owned())
        }
        (None, Some(Value::Null), 1) => Ok(File { tools: Vec::new(), ..now.clone() }),
        _ => return Err((M6H_E_INVALID_ARGUMENT, "expected one copy to use, or a module to take back".to_owned())),
    };
    next.map(Some).map_err(refuse)
}

/// Refuses the whole file `next` when it names a copy that the file in force does not and that would not be in use: such an
/// entry would come into use later, without a step of its own.
pub(super) fn entering(shell: &mut ShellHost, next: &File) -> Result<(), Failure> {
    let tools = live_tools(shell);
    let overlay = held(shell)?;
    let Ok(laid) = overlay.over(next, &tools) else { return Ok(()) };
    let had = &overlay.store()?.overlay().tools;
    let new = next.tools.iter().enumerate().filter(|(_, tool)| !had.contains(tool));
    for (at, _) in new {
        if let Some(why) = laid.dropped.iter().find(|one| one.place == format!("tools[{at}]")) {
            return Err(refuse(&*why.message));
        }
    }
    Ok(())
}
