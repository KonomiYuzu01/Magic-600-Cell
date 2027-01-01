//! Pictures of a solve as files (K2 W8, picks S4.2 to S4.4; draft).
//!
//! [`m6h_pictures_start`] makes one picture of a step, or the three of a whole solve or of a stretch: the state that it began
//! from, the one after half of its steps, and its last one. They are drawn off screen, packed as PNG and written to a folder
//! that the solver opened ([`crate::services::m6h_open_folder`]). One job runs at a time.
//!
//! - A thread of the job reads the solve's history, replays it, makes the pictures' states, packs the pixels and writes the
//!   files. The frame thread hands a state to the graphics card and takes the pixels back, one of these in a frame, and
//!   waits for neither ([`ShellHost::sync_pictures`]). The job has no part in an open record: it takes neither its film nor
//!   the pictures of its pane.
//! - No file is written before the last picture is there. From then on a cancel comes too late ([`Gate`]): the files are
//!   written to their end, and the job tells which. Until then a cancel, a failure, a lost display and the end of the solve
//!   leave nothing behind.
//! - A file is written whole under its own name or not at all ([`c600_session::documents::Files::create`]). One that is
//!   there already ends the job as `asks`, at its start and again when the names are taken; the window asks the solver, and
//!   starts the job again with the names that they agreed to. When one of several files fails, those that the job made are
//!   taken away again. One that it replaced with the solver's yes stays replaced, and is told as written.
//! - A file holds the pixels and nothing else ([`png`]): no name, path, time or program.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use c600_command::replay::{PositionState, Prefix};
use c600_command::view::{film_source, FilmSource};
use c600_command::History;
use c600_digest::sha256_hex;
use c600_display::array::Array;
use c600_display::host::Backend;
use c600_display::produce::full_set;
use c600_kernel::json::{self, Value};
use c600_kernel::IdentityBlock;
use c600_render::abi::{Status, REFERENCE_MAX_PX, SLOTS};
use c600_render::RenderBackend;
use c600_render_ffi::DllCore;
use c600_session::command_store::HistoryReader;
use c600_session::documents::{Files, Folders, Place};

use crate::past::{build_bundle, Built, Job as Build, Key, UNBOUND};
use crate::services::{text, PLACES};
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE};

mod png;
use png::png;

const UNREAD: &str = "The solve's record could not be read.";
const LOST: &str = "The display was lost while the picture was made. No file was written.";
const CLOSED: &str = "The solve was closed before the picture was ready. No file was written.";
const NO_ROOM: &str = "The graphics card has no room for the picture. No file was written.";
const BROKEN: &str = "The picture could not be made. No file was written.";
const BROKE_OFF: &str = "Writing the picture broke off. Look in the folder for what is there.";
/// How long a picture waits for its room on the graphics card, where the pictures of an open record may stand.
const PATIENCE: Duration = Duration::from_secs(20);

/// Where the job's thread is, for a test that holds it there.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureStep {
    /// Before it looks for files of these names.
    Looks,
    /// Before it reads the history.
    Reads,
    /// Before the state of this picture goes to the frame thread.
    Draws(usize),
    /// Before this picture is packed.
    Packs(usize),
    /// Before the names are taken, when a cancel comes too late.
    Writes,
    /// After this file was written.
    Wrote(usize),
}
#[doc(hidden)]
pub type PictureWatch = Arc<dyn Fn(PictureStep) + Send + Sync>;

/// Which comes first, the end of a job or its first file: one of the two, and never both.
#[derive(Default)]
struct Gate(AtomicU8);

impl Gate {
    const ENDED: u8 = 1;
    const WRITES: u8 = 2;

    fn first(&self, which: u8) -> bool {
        self.0.compare_exchange(0, which, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
    /// Ends the job before its first file; false when it writes already.
    fn end(&self) -> bool {
        self.first(Gate::ENDED) || self.ended()
    }
    fn ended(&self) -> bool {
        self.0.load(Ordering::Acquire) == Gate::ENDED
    }
}

/// Which states of a solve are wanted.
#[derive(Clone, Copy)]
enum Of {
    /// The state after one entry.
    Step(u64),
    /// Three, of the steps after the first entry up to the second.
    Between(u64, u64),
}

struct Wish {
    solve: u64,
    of: Of,
    names: Vec<String>,
    agreed: BTreeSet<String>,
    size: (u32, u32),
}

/// A file of the job.
#[derive(Clone)]
struct Out {
    name: String,
    /// The step whose state it shows, once that is known.
    entry: Option<u64>,
    /// It is there with this picture.
    written: bool,
    /// Something else has the name, and the solver did not agree to replace it.
    there: bool,
}

impl Out {
    fn new(name: &str) -> Out {
        Out { name: name.to_owned(), entry: None, written: false, there: false }
    }
}

/// How a job stands or ended.
#[derive(Clone, Default)]
struct Report {
    job: u64,
    solve: u64,
    /// `running`, `asks`, `done`, `cancelled` or `failed`; empty before the first job.
    status: &'static str,
    /// `reads`, `draws` or `writes` while it runs.
    step: Option<&'static str>,
    drawn: u64,
    files: Vec<Out>,
    /// What is to be said of files in a folder that could not confirm that they last.
    unconfirmed: Option<&'static str>,
    why: Option<String>,
}

enum Word {
    /// The steps of the pictures are known.
    Steps(Vec<Out>),
    /// A state, and the memory for its pixels.
    Draw(Box<Built>, Vec<u8>),
    /// The names are taken from now on.
    Writes,
    End { status: &'static str, why: Option<String>, unconfirmed: Option<&'static str>, files: Vec<Out> },
}

/// Why the thread stops: the solver or the session ended the job, or it failed.
enum Stop {
    Ended,
    Failed(String),
}

fn fails(why: &str) -> Stop {
    Stop::Failed(why.to_owned())
}

/// The thread's half of a job.
struct Work {
    wish: Wish,
    source: FilmSource,
    /// The session's reader. It holds the session's files open, so the end of the session takes it back.
    history: Arc<Mutex<Option<HistoryReader>>>,
    /// The session's folder and name, and how many actions it had when the job began.
    session: (PathBuf, String, u64),
    identity: IdentityBlock,
    folders: Folders,
    gate: Arc<Gate>,
    words: Sender<Word>,
    pixels: Receiver<Vec<u8>>,
    watch: Option<PictureWatch>,
}

impl Work {
    fn at(&self, step: PictureStep) {
        self.watch.iter().for_each(|watch| watch(step));
    }

    fn go(&self) -> Result<(), Stop> {
        if self.gate.ended() { Err(Stop::Ended) } else { Ok(()) }
    }

    fn run(self) {
        let (mut files, mut unconfirmed) = (self.wish.names.iter().map(|name| Out::new(name)).collect(), None);
        let (status, why) = match self.made(&mut files, &mut unconfirmed) {
            Ok(status) => (status, None),
            Err(Stop::Failed(why)) => ("failed", Some(why)),
            Err(Stop::Ended) => return,
        };
        let _ = self.words.send(Word::End { status, why, unconfirmed, files });
    }

    fn made(&self, files: &mut Vec<Out>, unconfirmed: &mut Option<&'static str>) -> Result<&'static str, Stop> {
        self.at(PictureStep::Looks);
        for file in files.iter_mut().filter(|file| !self.wish.agreed.contains(&file.name)) {
            self.go()?;
            file.there = self.folders.exists(&file.name).map_err(|e| Stop::Failed(e.detail))?;
        }
        if files.iter().any(|file| file.there) {
            return Ok("asks");
        }
        let pictures = self.pictures(files)?;
        self.at(PictureStep::Writes);
        if !self.gate.first(Gate::WRITES) {
            return Err(Stop::Ended);
        }
        let _ = self.words.send(Word::Writes);
        self.write(files, &pictures, unconfirmed)
    }

    /// Replays the solve, has its states drawn and packs them, one after the other.
    fn pictures(&self, files: &mut Vec<Out>) -> Result<Vec<Vec<u8>>, Stop> {
        self.at(PictureStep::Reads);
        let (solve, mut stop) = (self.wish.solve, || self.gate.ended());
        let (folder, session, actions) = &self.session;
        let prefix = Prefix::capture(folder, &mut stop);
        self.go()?;
        if !prefix.is_ok_and(|prefix| prefix.session == *session && prefix.actions >= *actions) {
            return Err(fails(UNREAD));
        }
        let reader = self.history.lock().unwrap_or_else(PoisonError::into_inner).take().ok_or(Stop::Ended)?;
        let history = reader.history();
        drop(reader);
        let whole = |history: &History| history.damaged.is_none() && history.transactions.len() as u64 >= *actions;
        let inputs = self.source.clone().with(history.ok().filter(whole).ok_or_else(|| fails(UNREAD))?);
        let steps = inputs.steps(solve, &mut stop, |_| fails(UNREAD));
        self.go()?;
        *files = self.shown(steps?.0, files).ok_or_else(|| fails("That step is not one of this solve."))?;
        let _ = self.words.send(Word::Steps(files.clone()));

        let full = Array::u8s(vec![SLOTS as u64], &full_set());
        let (exact, mut pictures) = (inputs.exact(), Vec::new());
        let keep = files.iter().filter_map(|file| file.entry).collect();
        let draw = |entry, state: PositionState, _| {
            let key = Key { film_id: 0, position: pictures.len() as u64, entry };
            pictures.push(self.draw(Build { key, recipe: state.into(), exact: exact.clone() }, &full)?);
            Ok(false)
        };
        let replayed = inputs.at(solve, keep, false, &mut stop, draw, |_| fails(UNREAD));
        self.go()?;
        replayed?;
        if pictures.len() == files.len() { Ok(pictures) } else { Err(fails(UNREAD)) }
    }

    /// The files with the steps that they show, where `steps` are those of the solve.
    fn shown(&self, steps: Vec<u64>, files: &[Out]) -> Option<Vec<Out>> {
        let of = |n: usize, entry| Out { entry: Some(entry), ..files[n].clone() };
        match self.wish.of {
            Of::Step(entry) => {
                (entry == self.wish.solve || steps.binary_search(&entry).is_ok()).then(|| vec![of(0, entry)])
            }
            Of::Between(from, to) => {
                let steps: Vec<u64> = steps.into_iter().filter(|step| (from + 1..=to).contains(step)).collect();
                // A stretch of one step has none in its middle.
                let half = (steps.len() / 2).checked_sub(1).map(|half| of(1, steps[half]));
                let last = steps.last().filter(|last| **last == to)?;
                Some([of(0, from)].into_iter().chain(half).chain([of(2, *last)]).collect())
            }
        }
    }

    fn draw(&self, state: Build, full: &Array) -> Result<Vec<u8>, Stop> {
        let (n, (width, height)) = (state.key.position as usize, self.wish.size);
        self.at(PictureStep::Draws(n));
        self.go()?;
        let built = build_bundle(&self.identity, full, state).map_err(|_| fails(BROKEN))?;
        // Written once here, so that the frame thread only copies into it.
        let memory = vec![0xff; width as usize * height as usize * 4];
        self.words.send(Word::Draw(Box::new(built), memory)).map_err(|_| Stop::Ended)?;
        let pixels = self.pixels.recv().map_err(|_| Stop::Ended)?;
        self.at(PictureStep::Packs(n));
        self.go()?;
        Ok(png(width, &pixels))
    }

    /// Gives the files their names. Those that are new come first, so that nothing is replaced while one of them may fail.
    fn write(
        &self,
        files: &mut [Out],
        pictures: &[Vec<u8>],
        unconfirmed: &mut Option<&'static str>,
    ) -> Result<&'static str, Stop> {
        let (mut places, mut new, disk) = (Vec::new(), Vec::new(), &self.folders);
        let outcome = self.name(files, pictures, &mut places, &mut new);
        *unconfirmed = places.iter().find_map(Place::unconfirmed);
        if outcome.as_ref().is_ok_and(|all| *all) {
            return Ok("done");
        }
        for (file, picture) in files.iter_mut().zip(pictures) {
            let sum = sha256_hex(picture);
            if let Some(place) = places.iter().find(|place| new.contains(&file.name) && place.name() == file.name) {
                let _ = disk.discard(place, &sum);
            }
            // What the disk says now, whatever became of the calls.
            file.written = !file.there && disk.read(&file.name).is_ok_and(|bytes| sha256_hex(&bytes) == sum);
        }
        outcome.map(|_| "asks").map_err(Stop::Failed)
    }

    /// False when something has one of the names that the solver did not agree to replace. `new` are the files that had
    /// none before.
    fn name(
        &self,
        files: &mut [Out],
        pictures: &[Vec<u8>],
        places: &mut Vec<Place>,
        new: &mut Vec<String>,
    ) -> Result<bool, String> {
        for file in files.iter() {
            let place = PLACES.acquire(&self.folders, &file.name).map_err(|e| e.detail)?;
            places.push(place.ok_or_else(|| format!("`{}` is being written by something else.", file.name))?);
        }
        let mut old = Vec::new();
        for (n, file) in files.iter_mut().enumerate() {
            let agreed = self.wish.agreed.contains(&file.name);
            if self.folders.create(&places[n], &pictures[n]).map_err(|e| e.detail)? {
                new.push(file.name.clone());
                file.written = true;
                self.at(PictureStep::Wrote(n));
            } else if agreed {
                old.push(n);
            } else {
                file.there = true;
                return Ok(false);
            }
        }
        for n in old {
            self.folders.write_at(places[n].clone(), &pictures[n], &mut || {}).map_err(|e| e.detail)?;
            files[n].written = true;
            self.at(PictureStep::Wrote(n));
        }
        Ok(true)
    }
}

/// What the frame thread does for the state that the thread gave it.
#[derive(Default)]
enum Card {
    #[default]
    Idle,
    /// It waits for its place on the graphics card.
    Waits(Box<Built>, Vec<u8>),
    /// It has the place `slot`, and is being drawn with the ticket.
    Drawn { slot: u64, ticket: Option<u64>, pixels: Vec<u8> },
}

/// The frame thread's half of a job.
struct Running {
    size: (u32, u32),
    camera: [f32; 16],
    gate: Arc<Gate>,
    history: Arc<Mutex<Option<HistoryReader>>>,
    words: Receiver<Word>,
    pixels: Sender<Vec<u8>>,
    thread: JoinHandle<()>,
    card: Card,
    /// When the state came.
    since: Instant,
}

type Backed = RenderBackend<DllCore>;

impl Running {
    /// One step on the graphics card; true when a picture is there.
    fn step(&mut self, backend: &mut Backed, patience: Duration) -> Result<bool, &'static str> {
        let late = |since: Instant| if since.elapsed() > patience { Err(NO_ROOM) } else { Ok(false) };
        match &mut self.card {
            Card::Idle => Ok(false),
            Card::Waits(built, pixels) => match backend.upload_reference(&built.bundle) {
                Ok(slot) => {
                    self.card = Card::Drawn { slot, ticket: None, pixels: std::mem::take(pixels) };
                    Ok(false)
                }
                Err(e) if e.context.get("status").is_some_and(|s| s == Status::REFERENCE_BUDGET.name()) => late(self.since),
                Err(_) => Err(BROKEN),
            },
            Card::Drawn { slot, ticket: ticket @ None, .. } => {
                let (width, height) = self.size;
                *ticket = backend.render_reference(*slot, &self.camera, width, height).map_err(|_| BROKEN)?;
                if ticket.is_some() { Ok(false) } else { late(self.since) }
            }
            Card::Drawn { slot, ticket: Some(ticket), pixels } => {
                if !backend.read_reference(*ticket, pixels).map_err(|_| BROKEN)? {
                    return Ok(false);
                }
                let (slot, pixels) = (*slot, std::mem::take(pixels));
                self.card = Card::Idle;
                let _ = backend.retire_reference(slot);
                let _ = self.pixels.send(pixels);
                Ok(true)
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Pictures {
    running: Option<Running>,
    report: Report,
    /// The threads of ended jobs, which stop at their next step.
    leaving: Vec<JoinHandle<()>>,
    watch: Option<PictureWatch>,
    patience: Option<Duration>,
}

impl Pictures {
    fn sync(&mut self, backend: &mut Backed) {
        for thread in std::mem::take(&mut self.leaving) {
            if thread.is_finished() { let _ = thread.join(); } else { self.leaving.push(thread); }
        }
        while let Some(run) = &mut self.running {
            match run.words.try_recv() {
                Ok(Word::Steps(files)) => (self.report.step, self.report.files) = (Some("draws"), files),
                Ok(Word::Draw(built, pixels)) => (run.card, run.since) = (Card::Waits(built, pixels), Instant::now()),
                Ok(Word::Writes) => self.report.step = Some("writes"),
                Ok(Word::End { status, why, unconfirmed, files }) => {
                    (self.report.files, self.report.unconfirmed) = (files, unconfirmed);
                    self.end(Some(backend), status, why);
                }
                Err(TryRecvError::Disconnected) => {
                    let why = if run.gate.end() { BROKEN } else { BROKE_OFF };
                    self.end(Some(backend), "failed", Some(why.to_owned()));
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let Some(run) = &mut self.running else { return };
        match run.step(backend, self.patience.unwrap_or(PATIENCE)) {
            Ok(drawn) => self.report.drawn += u64::from(drawn),
            Err(why) => {
                // The thread waits for these pixels, so it has written nothing and will not.
                run.gate.end();
                let lost = backend.describe_backend().is_err();
                self.end((!lost).then_some(backend), "failed", Some(if lost { LOST } else { why }.to_owned()));
            }
        }
    }

    /// The running job is over. What it has on the graphics card goes, unless that is lost.
    fn end(&mut self, backend: Option<&mut Backed>, status: &'static str, why: Option<String>) {
        let Some(run) = self.running.take() else { return };
        if let (Some(backend), Card::Drawn { slot, ticket, .. }) = (backend, run.card) {
            ticket.map(|ticket| backend.stop_reference(ticket));
            let _ = backend.retire_reference(slot);
        }
        self.leaving.push(run.thread);
        (self.report.status, self.report.step, self.report.why) = (status, None, why);
    }

    /// Ends the running job unless it writes already.
    fn stop(&mut self, backend: Option<&mut Backed>, status: &'static str, why: Option<&str>) {
        if self.running.as_ref().is_some_and(|run| run.gate.end()) {
            self.end(backend, status, why.map(str::to_owned));
        }
    }

    /// The display is lost, and with it what the job had there.
    pub(crate) fn on_device_lost(&mut self) {
        self.stop(None, "failed", Some(LOST));
    }

    /// The session ends. A job that writes already goes on without it.
    pub(crate) fn on_session_end(&mut self, backend: Option<&mut Backed>) {
        if let Some(run) = &self.running {
            drop(run.history.lock().unwrap_or_else(PoisonError::into_inner).take());
        }
        self.stop(backend, "cancelled", Some(CLOSED));
    }

    fn state(&self) -> Value {
        let (told, number) = (&self.report, |n: u64| Value::Int(n as i64));
        let or_null = |value: Option<Value>| value.unwrap_or(Value::Null);
        let file = |file: &Out| {
            json::object([
                ("file", text(&file.name)),
                ("entry", or_null(file.entry.map(number))),
                ("written", Value::Bool(file.written)),
                ("there", Value::Bool(file.there)),
            ])
        };
        let none = told.job == 0;
        json::object([
            ("version", number(1)),
            ("job", or_null((!none).then(|| number(told.job)))),
            ("solve", or_null((!none).then(|| number(told.solve)))),
            ("status", text(if none { "none" } else { told.status })),
            ("step", or_null(told.step.map(text))),
            ("drawn", number(told.drawn)),
            ("files", Value::Array(told.files.iter().map(file).collect())),
            ("unconfirmed", or_null(told.unconfirmed.map(text))),
            ("why", or_null(told.why.as_deref().map(text))),
        ])
    }
}

impl Drop for Pictures {
    /// The library must not go away under a thread. One that writes ends its files.
    fn drop(&mut self) {
        if let Some(run) = self.running.take() {
            run.gate.end();
            drop((run.pixels, run.words));
            self.leaving.push(run.thread);
        }
        self.leaving.drain(..).for_each(|thread| drop(thread.join()));
    }
}

/// The names of a job's files: that of the request, or three with a number before its ending.
fn names(file: &str, three: bool) -> Option<Vec<String>> {
    let (folder, leaf) = file.rsplit_once('/')?;
    let (stem, ending) = leaf.split_at_checked(leaf.len().checked_sub(4)?)?;
    if folder.is_empty() || stem.is_empty() || !ending.eq_ignore_ascii_case(".png") {
        return None;
    }
    let numbered = |n: u32| format!("{folder}/{stem}-{n}{ending}");
    Some(if three { (1..=3).map(numbered).collect() } else { vec![file.to_owned()] })
}

/// What a request asks for, before the solve's record is read.
enum Asked {
    Solve,
    Stretch(u64),
    Step(u64),
}

struct Request {
    solve: u64,
    of: Asked,
    names: Vec<String>,
    agreed: BTreeSet<String>,
    size: (u32, u32),
}

impl Request {
    fn read(request: &str) -> Result<Request, String> {
        let form = || "A picture is asked for with solve, of, file, width, height and replace.".to_owned();
        let value = json::parse(request.as_bytes()).map_err(|_| form())?;
        let fields = value.as_object().filter(|fields| fields.len() == 6).ok_or_else(form)?;
        let get = |name: &str| fields.get(name).ok_or_else(form);
        let number = |value: &Value| value.as_i64().and_then(|n| u64::try_from(n).ok());
        let of = match get("of")? {
            Value::String(of) if of == "solve" => Asked::Solve,
            Value::Object(of) if of.len() == 1 => match (of.get("stretch"), of.get("step")) {
                (Some(entry), _) => Asked::Stretch(number(entry).ok_or_else(form)?),
                (_, entry) => Asked::Step(entry.and_then(number).ok_or_else(form)?),
            },
            _ => return Err(form()),
        };
        let side = |name: &str| {
            let side = number(get(name)?).filter(|n| (1..=u64::from(REFERENCE_MAX_PX)).contains(n));
            side.map(|n| n as u32).ok_or_else(|| format!("A picture has 1 to {REFERENCE_MAX_PX} pixels a side."))
        };
        let names = names(get("file")?.as_str().ok_or_else(form)?, !matches!(of, Asked::Step(_)));
        let names = names.ok_or("A picture needs a name that ends in .png, in a folder that is open.")?;
        let agreed = get("replace")?.as_array().ok_or_else(form)?.iter().map(|name| name.as_str().map(str::to_owned));
        let agreed: BTreeSet<String> = agreed.collect::<Option<_>>().ok_or_else(form)?;
        if !agreed.iter().all(|name| names.contains(name)) {
            return Err("Only a file of this picture can be replaced.".to_owned());
        }
        Ok(Request { solve: number(get("solve")?).ok_or_else(form)?, of, names, agreed, size: (side("width")?, side("height")?) })
    }
}

/// Which states of the solve with this `record` are asked for.
fn wanted(record: &Value, solve: u64, of: Asked) -> Result<Of, &'static str> {
    let number = |value: &Value| value.as_i64().map(|n| n as u64);
    let rows = record.get("finished").and_then(Value::as_array).into_iter().flatten();
    let finished: BTreeSet<u64> = rows.filter_map(|row| number(row.get("entry")?)).collect();
    match of {
        Asked::Step(entry) => Ok(Of::Step(entry)),
        Asked::Solve => {
            let done = record.get("entry").and_then(number).filter(|_| record.get("complete") == Some(&Value::Bool(true)));
            let done = done.ok_or("That solve is not finished.")?;
            if done > solve { Ok(Of::Between(solve, done)) } else { Err("Nothing was turned in that solve.") }
        }
        Asked::Stretch(entry) if entry > solve && finished.contains(&entry) => {
            Ok(Of::Between(finished.range(..entry).next_back().copied().unwrap_or(solve), entry))
        }
        Asked::Stretch(_) => Err("No orbit of the solve is finished since that step."),
    }
}

impl ShellHost {
    /// Holds the thread of the next job at its steps.
    #[doc(hidden)]
    pub fn watch_pictures(&mut self, watch: Option<PictureWatch>) {
        self.pictures.watch = watch;
    }

    /// How many threads of ended jobs still run.
    #[doc(hidden)]
    pub fn pictures_leaving(&self) -> usize {
        self.pictures.leaving.len()
    }

    /// How long a picture waits for room on the graphics card.
    #[doc(hidden)]
    pub fn pictures_wait(&mut self, patience: Duration) {
        self.pictures.patience = Some(patience);
    }

    /// Takes what the job's thread says, and does one step for its picture on the graphics card. It waits for neither.
    pub(crate) fn sync_pictures(&mut self) {
        self.pictures.sync(&mut self.host.backend);
    }

    fn start_pictures(&mut self, request: &str, camera: [f32; 16]) -> Result<(), Failure> {
        if !self.past.bound {
            return Err((M6H_E_UNAVAILABLE, UNBOUND.to_owned()));
        }
        self.sync_pictures();
        if self.pictures.running.is_some() {
            return Err((M6H_E_UNAVAILABLE, "A picture is being made already.".to_owned()));
        }
        let bad = |why: String| (M6H_E_INVALID_ARGUMENT, why);
        let Request { solve, of, names, agreed, size } = Request::read(request).map_err(bad)?;
        if !camera.iter().all(|x| x.is_finite()) {
            return Err(bad("A camera has 16 finite numbers.".to_owned()));
        }
        let identity = self.geometry.identity.clone();
        let turns = self.turns()?;
        let folders = turns.services().documents()?.0.clone();
        let folder = turns.folder().to_owned();
        let layer = turns.layer().map_err(|e| (M6H_E_HOST, e))?;
        let record = layer.solve_record(solve).map_err(|_| bad("There is no record of that solve.".to_owned()))?;
        let of = wanted(&record, solve, of).map_err(|why| bad(why.to_owned()))?;
        let session = (folder, layer.revision().session.clone(), layer.position().order);
        let (source, history) = (film_source(layer), Arc::new(Mutex::new(Some(layer.store().history_reader()))));

        let (words, from_thread) = channel();
        let (to_thread, pixels) = channel();
        let gate = Arc::<Gate>::default();
        let (watch, kept) = (self.pictures.watch.clone(), (gate.clone(), history.clone()));
        let files = names.iter().map(|name| Out::new(name)).collect();
        let wish = Wish { solve, of, names, agreed, size };
        let work = Work { wish, source, history, session, identity, folders, gate, words, pixels, watch };
        let thread = Builder::new().name("c600-pictures".to_owned()).spawn(move || work.run());
        let thread = thread.map_err(|e| (M6H_E_HOST, format!("no thread for the picture: {e}")))?;
        let job = self.pictures.report.job + 1;
        self.pictures.report =
            Report { job, solve, status: "running", step: Some("reads"), files, ..Report::default() };
        self.pictures.running = Some(Running {
            size,
            camera,
            gate: kept.0,
            history: kept.1,
            words: from_thread,
            pixels: to_thread,
            thread,
            card: Card::Idle,
            since: Instant::now(),
        });
        Ok(())
    }
}

/// Begins to make pictures of a solve, as `camera` (16 numbers, column by column, as for [`crate::m6h_set_camera`]) turns
/// the puzzle. The request is `{"solve", "of", "file", "width", "height", "replace"}`:
///
/// - `of` is `"solve"` for the three pictures of a finished solve, `{"stretch": entry}` for the three of the stretch that
///   ended with the finishing step `entry`, and `{"step": entry}` for one picture, of the state after that step or of the
///   one that the solve began from, whose number is the solve's.
/// - `file` is `<folder>/<name>.png`, as [`crate::services::m6h_open_folder`] names the folder. Three pictures get `-1`,
///   `-2` and `-3` before the ending.
/// - `width` and `height` are 1 to 4096 pixels.
/// - `replace` lists those of these files that the solver agreed to replace.
///
/// The answer is that of [`m6h_pictures_state`]. One job runs at a time.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, `request` points to its readable bytes, and `camera` to 16
/// readable numbers.
#[no_mangle]
pub unsafe extern "C" fn m6h_pictures_start(
    handle: *mut ShellHost,
    request: *const u8,
    request_len: usize,
    camera: *const f32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = utf8(request, request_len, "request")?;
            if camera.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "no camera".to_owned()));
            }
            shell.start_pictures(request, camera.cast::<[f32; 16]>().read_unaligned())?;
            shell.answer = shell.pictures.state().canonical();
            Ok(())
        })
    }
}

/// How the newest job stands: `{"version", "job", "solve", "status", "step", "drawn", "files", "unconfirmed", "why"}`.
///
/// - `status` is `none` before the first job, `running`, `done`, `asks`, `cancelled` or `failed`; `why` has the words for a
///   failure.
/// - `step` is `reads`, `draws` or `writes` while it runs, and `drawn` counts the pictures that were drawn.
/// - `files` are `{"file", "entry", "written", "there"}`: `entry` is the step whose state the file shows, `written` whether
///   it is there with that picture, and `there` whether something else has the name. With `asks` nothing was written; the
///   window asks the solver about those that are `there`, and starts again with their names in `replace`.
/// - `unconfirmed` are the words for a folder that could not confirm that the files last, as a network folder cannot.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_pictures_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.sync_pictures();
            shell.answer = shell.pictures.state().canonical();
            Ok(())
        })
    }
}

/// Cancels the running job. The answer is that of [`m6h_pictures_state`]: `cancelled`, and no file is there or comes to be
/// there; or still `running` with the step `writes` when the cancel came too late, and the files are written to their end.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_pictures_cancel(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.sync_pictures();
            shell.pictures.stop(Some(&mut shell.host.backend), "cancelled", None);
            shell.answer = shell.pictures.state().canonical();
            Ok(())
        })
    }
}
