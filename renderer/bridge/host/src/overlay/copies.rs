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
//! - **Nothing goes away by itself.** Each text that was kept stays in the archive, whatever the overlay names. In safe mode
//!   nothing is read or written there, and only the names of the shipped modules are listed.
//! - **No frame waits** (K2 gap 26w). Whatever reads a file or waits for a lock is a job of one thread ([`Jobs`]), which has
//!   what it needs of the program from the call that asked ([`Ground`]). Its answer goes out by its number, and a text only in
//!   the session in which it was asked for, since that one's record says what the text is. The end of the handle stops the job
//!   that runs, drops those that wait and joins the thread.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_module::fork::{catalogue, exports, Became, Kept, Stand, Stands};
use c600_overlay::record::Finding;
use c600_overlay::{
    lay, note_now, replace, take_back, Archive, Came, Copies, Found, Held, Own, Product, Record, Store, Tool,
};
use c600_tools::tool::{checker, contract};

use super::{held, layer, live_tools, refresh, refuse, text, File, Overlay, OVERLAY_VERSION};
use crate::computing::Worker;
use crate::{Failure, ShellHost, WorkerWatch, M6H_E_INVALID_ARGUMENT};

/// How long the class of a script that was just saved may take to be written down, which another thread does.
const WRITTEN: Duration = Duration::from_secs(2);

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
            None => none("your own modules are not read yet"),
        }
    }

    /// The copies of the file in force that are in use, whole, and why another one is not.
    pub(super) fn stands(&self) -> Stands {
        let (Some(store), Some(laid)) = (&self.store, &self.laid) else { return Stands::new() };
        let whole = |tool: &Tool| {
            let kept = kept(&store.archive()?.line(&tool.module, &tool.digest)?)?;
            Ok(Stand { digest: tool.digest.clone(), kept })
        };
        let dropped = store.overlay().tools.iter().enumerate().filter_map(|(at, tool)| {
            let why = laid.dropped.iter().find(|one| one.place == format!("tools[{at}]"))?;
            Some((tool.replaces.clone(), Err(why.message.clone())))
        });
        dropped.chain(laid.tools.iter().map(|(place, tool)| (place.clone(), whole(tool)))).collect()
    }
}

/// What a job answers: the answer or the words of its refusal, and whether the disk has another state of the overlay by now
/// than the program.
type Told = (Result<Value, String>, bool);
type Work = Box<dyn FnOnce() -> Told + Send>;

/// Who asked for a job.
struct Asked {
    number: u64,
    list: bool,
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
        self.last += 1;
        self.waits.push_back((Asked { number: self.last, list, into }, work));
        self.turn();
        self.last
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
                        (Err("the program could not do this beside the window; try again".to_owned()), false)
                    }
                };
                self.done.push_back((asked, told));
            }
            let Some((asked, work)) = self.waits.pop_front() else { return };
            let lost = |_| (Err("this did not end, by a fault of the program; try again".to_owned()), false);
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
    let (number, (mut answer, moved)) = match &done {
        None => (Value::Null, (Ok(Value::Null), false)),
        Some((asked, told)) => (Value::Int(asked.number as i64), told.clone()),
    };
    let into = done.and_then(|(asked, _)| asked.into);
    if into.is_some_and(|of| of.as_ref().map(Arc::as_ptr) != now.as_ref().map(Arc::as_ptr)) {
        answer = Err("another solve is open now, so this text is not given; ask for it again".to_owned());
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

/// Answers `request` ([`super::m6h_overlay_copies`]).
pub(super) fn ask(shell: &mut ShellHost, request: &str) -> Result<Value, Failure> {
    let request = json::parse(request.as_bytes()).ok();
    let fields = request.as_ref().and_then(Value::as_object);
    let word = |name: &str| fields.and_then(|fields| fields.get(name)?.as_str()).unwrap_or_default().to_owned();
    let names: Vec<&str> = fields.into_iter().flat_map(BTreeMap::keys).map(String::as_str).collect();
    let (module, digest) = (word("module"), word("digest"));
    let what = word("do");
    let job: Box<dyn FnOnce(Ground) -> Told + Send> = match (&*what, names.as_slice()) {
        ("stands", ["do"]) => return Ok(standing(&shell.bench.stands())),
        ("take", ["do"]) => return take(shell),
        ("list", ["do"]) => Box::new(list),
        ("copy", ["do", "module"]) => Box::new(move |on| (copy(&on, &module, None), false)),
        ("copy", ["digest", "do", "module"]) => Box::new(move |on| (copy(&on, &module, Some(&digest)), false)),
        ("text", ["digest", "do", "module"]) => Box::new(move |on| {
            let given = on.line((&module, &digest)).and_then(|(_, kept)| {
                note(&on, &kept)?;
                Ok(given(&kept, &digest, Vec::new()))
            });
            (given, false)
        }),
        ("check", ["digest", "do", "module"]) => Box::new(move |on| (check(&on, (&module, &digest), None), false)),
        ("check", ["digest", "do", "module", "text"]) => {
            let changed = word("text");
            Box::new(move |on| (check(&on, (&module, &digest), Some(&changed)), false))
        }
        ("keep", ["digest", "do", "module", "text"]) => {
            let changed = word("text");
            Box::new(move |on| (keep(&on, (&module, &digest), &changed), false))
        }
        ("remove", ["do", "name"]) => {
            let name = word("name");
            // The program keeps no list of the modules that recordings name, so only a file that was set aside goes.
            Box::new(move |on| match on.archive().and_then(|archive| archive.remove(&name, None)) {
                Ok(()) => list(on),
                Err(why) => (Err(why), false),
            })
        }
        _ => return Err((M6H_E_INVALID_ARGUMENT, "this is no request about your own copies".to_owned())),
    };
    shell.drain_keys()?;
    let ground = Ground::of(shell)?;
    let now = layer(shell).map(|layer| Arc::clone(layer.instance()));
    let into = matches!(&*what, "copy" | "text").then_some(now);
    let number = held(shell)?.jobs.give(what == "list", into, Box::new(move || job(ground)));
    Ok(json::object([("version", Value::Int(OVERLAY_VERSION)), ("number", Value::Int(number as i64))]))
}

/// What a job has of the program and of the open session, as they were when it was asked for. It looks at neither itself.
struct Ground {
    store: Store,
    archive: Result<Archive, String>,
    product: Product,
    /// The copies in use, by their shipped modules.
    tools: BTreeMap<String, Tool>,
    judged: Judged,
    /// The folder of the workspace record in which the open session has its texts looked up ([`crate::programs`]), where that
    /// is not the account's: a measured run and a practice copy have one of their own.
    texts: Option<PathBuf>,
    /// The digest of each open script that is saved.
    saved: Vec<String>,
    stop: Arc<AtomicBool>,
    watch: Option<WorkerWatch>,
}

impl Ground {
    fn of(shell: &mut ShellHost) -> Result<Ground, Failure> {
        let solver = shell.lifecycle.of_the_solver();
        let texts = shell.turns.as_ref().filter(|_| !solver).map(|turns| turns.folder().to_owned());
        let scripts = shell.turns.as_mut().map(|turns| turns.services().scripts()).unwrap_or_default();
        let overlay = held(shell)?;
        let not_laid = || refuse("the overlay is not laid yet");
        let (laid, stop) = (overlay.laid.as_ref().ok_or_else(not_laid)?, Arc::clone(&overlay.jobs.stop));
        let store = overlay.store()?.clone();
        Ok(Ground {
            archive: store.archive().map(|archive| archive.until(&stop)),
            store,
            product: overlay.product.clone().ok_or_else(not_laid)?,
            tools: laid.tools.clone(),
            judged: overlay.judged.clone(),
            texts,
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

    fn texts(&self) -> Result<PathBuf, String> {
        self.texts.clone().map_or_else(|| Ok(self.archive()?.folder().to_owned()), Ok)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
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
    let (copies, why) = match on.archive().and_then(|archive| Ok((archive.list()?, archive))) {
        Ok((files, archive)) => (files.iter().map(|(name, held)| one(archive, name, held)).collect(), None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let told = mended.iter().chain(&why).map(|line| text(line)).collect();
    let modules = catalogue().iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| text(name)).collect();
    let answer = json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("safe_mode", Value::Bool(*store.found() == Found::SafeMode)),
        ("modules", Value::Array(modules)),
        ("entries", Value::Array(file.tools.iter().enumerate().map(entry).collect())),
        ("copies", Value::Array(copies)),
        ("told", Value::Array(told)),
    ]);
    (Ok(answer), moved)
}

/// Makes a copy of the shipped module `module`, or of the copy with `digest`, under the next free name of its shipped module.
fn copy(on: &Ground, module: &str, digest: Option<&str>) -> Result<Value, String> {
    let (archive, from) = match digest {
        None => (on.archive()?, None),
        Some(digest) => on.line((module, digest)).map(|(archive, kept)| (archive, Some(kept)))?,
    };
    let shipped = from.as_ref().map_or(module, place);
    let there = archive.list()?;
    let mut names: BTreeSet<String> = on.store.overlay().tools.iter().map(|tool| tool.module.clone()).collect();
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

/// The answer of what stands in for the shipped modules, for the editor's library (`m6e_set_modules`).
fn standing(stands: &Stands) -> Value {
    let row = |(place, stand): (&String, &Result<Stand, String>)| {
        let of = |own: &Own| json::object([("record", text(&own.record)), ("text", text(&own.text))]);
        let (digest, line, why) = match stand {
            Ok(stand) => (text(&stand.digest), own(&stand.kept).iter().map(of).collect(), Value::Null),
            Err(why) => (Value::Null, Vec::new(), text(why)),
        };
        json::object([("replaces", text(place)), ("digest", digest), ("line", Value::Array(line)), ("reason", why)])
    };
    let rows = Value::Array(stands.iter().map(row).collect());
    json::object([("version", Value::Int(OVERLAY_VERSION)), ("stands", rows)])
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

/// Writes down that the text of `kept` is a copy with its lineage.
fn note(on: &Ground, kept: &Kept) -> Result<(), String> {
    let folder = on.texts()?;
    let origin = sha256_hex(&kept.line()[0].1);
    let came = Came::Forked { origin: origin.clone(), lineage: lineage(kept) };
    let written = note_now(&folder, &origin, &came, &|| on.stopped());
    match Record::new(&folder).find(&origin) {
        Finding::Came(Came::Forked { lineage: of, .. }) if written.is_ok() && of == lineage(kept) => Ok(()),
        _ => Err(format!(
            "the text of {} is not given yet: the program could not write down that it is a copy{}; try again",
            module(kept),
            written.err().map(|why| format!(" ({why})")).unwrap_or_default()
        )),
    }
}

/// Refuses `text` unless the workspace record has it as a copy with the lineage of `kept`.
fn known(on: &Ground, text: &str, kept: &Kept) -> Result<(), String> {
    let (folder, digest) = (on.texts()?, sha256_hex(text.as_bytes()));
    let until = Instant::now() + if on.saved.contains(&digest) { WRITTEN } else { Duration::ZERO };
    let found = loop {
        match Record::new(&folder).find(&digest) {
            Finding::Nothing if Instant::now() < until && !on.stopped() => {
                std::thread::sleep(Duration::from_millis(10));
            }
            found => break found,
        }
    };
    let why = match found {
        Finding::Came(Came::Forked { lineage: of, .. }) if of == lineage(kept) => return Ok(()),
        Finding::Came(Came::Forked { lineage: of, .. }) => format!("it is a copy of {}", of.join(", from ")),
        Finding::Came(Came::Own) => "the program knows it as your own text and not as a copy".to_owned(),
        Finding::Came(Came::Imported { .. }) => "it was imported".to_owned(),
        Finding::Came(Came::Unknown) => "it is not known where it came from".to_owned(),
        Finding::Nothing => "save its script first, so that the program writes down where it came from".to_owned(),
        Finding::Unreadable => "the program's list of your scripts does not read now; try again later".to_owned(),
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
