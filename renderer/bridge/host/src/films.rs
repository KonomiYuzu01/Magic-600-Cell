//! A record is display data only. The worker never owns the session, renderer or live command layer.
use crate::{services::text, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT};
use c600_command::replay::{self, PositionState};
use c600_command::view::FilmInputs;
use c600_jumble::state::Pose;
use c600_kernel::json::{self, Value};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Weak};

#[derive(Clone)]
pub(crate) struct Job {
    pub inputs: FilmInputs,
    pub journal: Journal,
    pub finishes: BTreeSet<u64>,
    pub solve: u64,
    pub from: u64,
    pub to: Option<u64>,
}

/// The solve's folder, and how many actions of which session were durable in it when the record was asked for.
#[derive(Clone)]
pub(crate) struct Journal {
    pub folder: std::path::PathBuf,
    pub session: String,
    pub actions: u64,
}

impl Journal {
    /// Whether the folder still holds these actions. The solve may have gone on since.
    fn stands(&self, stop: &mut dyn FnMut() -> bool) -> bool {
        replay::Prefix::capture(&self.folder, stop)
            .is_ok_and(|prefix| prefix.session == self.session && prefix.actions >= self.actions)
    }
}

/// Piece indices in the second variant refer to this position's exact pose table.
pub enum Picture {
    Labels(Arc<[i32]>),
    Poses(Arc<[i32]>, Arc<[Pose]>),
}

/// Checkpoint plus at most 29 XOR deltas so the bundle worker copies labels off the frame thread.
pub(crate) struct Recipe {
    pub(crate) base: Arc<[i32]>,
    pub(crate) deltas: Vec<Arc<[(u32, i32)]>>,
    pub(crate) poses: Option<Arc<[Pose]>>,
}

impl Recipe {
    pub(crate) fn materialize(self) -> (Vec<i32>, Option<Arc<[Pose]>>) {
        let mut values = self.base.to_vec();
        for delta in &self.deltas {
            for &(i, x) in delta.iter() {
                values[i as usize] ^= x;
            }
        }
        (values, self.poses)
    }
    pub(crate) fn owned_bytes(&self) -> usize {
        self.deltas.capacity() * std::mem::size_of::<Arc<[(u32, i32)]>>()
    }
}

struct Frame {
    entry: u64,
    key: Option<Arc<[i32]>>,
    back: Option<Arc<[i32]>>,
    changes: Arc<[(u32, i32)]>,
    poses: Option<Arc<[Pose]>>,
    bytes: usize,
}

type End = (&'static str, u64);
enum Update {
    Frame(Frame),
    Whole,
    End(Option<End>),
}
const UNREAD: &str = "The record could not be read.";
const SHORT: &str = "The record ends before that step.";

impl Job {
    fn build(&self, send: &Sender<Update>, stop: &mut dyn FnMut() -> bool) -> Result<(), End> {
        if !self.journal.stands(stop) {
            return Err((UNREAD, 0));
        }
        let (mut previous, mut index, mut bytes, mut last) = (Arc::<[i32]>::default(), 0, 0, self.solve);
        let emit = |entry, state, every_turn: bool| {
            last = entry;
            let n = index;
            if n == 0 && !every_turn {
                let _ = send.send(Update::Whole);
            }
            index += 1;
            if n < self.from {
                return Ok(false);
            }
            let (values, poses): (Arc<[i32]>, Option<Arc<[Pose]>>) = match state {
                PositionState::Labels(s) => (s.labels().into(), None),
                PositionState::Poses(s) => {
                    let s = s.state();
                    (s.pose_ids().iter().map(|&v| v as i32).collect(), Some(s.poses().into()))
                }
            };
            // At a crossing the two arrays have different meanings and sizes. Keep both endpoints.
            let crossing = previous.len() != values.len();
            let key = (crossing || (n - self.from) % 30 == 0).then(|| values.clone());
            let back = (crossing && !previous.is_empty()).then(|| previous.clone());
            let pairs = previous.iter().zip(values.iter()).enumerate().take(if crossing { 0 } else { values.len() });
            let changes: Arc<[_]> = pairs.filter_map(|(i, (a, b))| (a != b).then_some((i as u32, a ^ b))).collect();
            // Charge shared matrices again at each use. Leave 40 MB for the reader, cursor and scratch.
            bytes += 256 + 8 * changes.len() + 4 * (key.iter().chain(&back).map(|a| a.len()).sum::<usize>());
            for pose in poses.iter().flat_map(|a| a.iter()) {
                bytes += std::mem::size_of::<Pose>();
                if let Pose::M(m) = pose {
                    let words = m.iter().flatten().flat_map(|q| [q.a(), q.b(), q.d()]);
                    bytes += 4096 + words.map(|v| v.bits() as usize / 4).sum::<usize>();
                }
            }
            if bytes > 160_000_000 {
                return Err(("The record reached its memory limit.", entry));
            }
            previous = values;
            let frame = Frame { entry, key, back, changes, poses, bytes };
            Ok(send.send(Update::Frame(frame)).is_err() || self.to == Some(n))
        };
        self.inputs.play(self.solve, self.finishes.clone(), stop, emit, |entry| (UNREAD, entry))?;
        if index > self.to.unwrap_or(self.from) {
            Ok(())
        } else {
            Err((SHORT, last))
        }
    }
}

/// The image that the newest confirmed frame showed in a record pane for this film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drawn { pub position: u64, pub entry: u64, pub digest: String }
static NEXT_FILM: AtomicU64 = AtomicU64::new(1);

type Watch = Arc<dyn Fn(&AtomicBool) + Send + Sync>;
#[derive(Default)]
pub(crate) struct Film {
    pub(crate) id: u64,
    pub view: String,
    job: Option<Job>,
    solve: u64,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    updates: Option<Receiver<Update>>,
    frames: Vec<Frame>,
    selected: usize,
    values: Arc<[i32]>,
    whole: bool,
    end: Option<End>,
    watch: Option<Watch>,
    pub(crate) drawn: Option<Drawn>,
}

impl Drop for Film {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

impl Film {
    pub fn new(view: &str, job: Job) -> Self {
        let mut film = Self::default();
        (film.id, film.view, film.solve, film.job) = (NEXT_FILM.fetch_add(1, Ordering::Relaxed), view.into(), job.solve, Some(job));
        film
    }
    pub(crate) fn set_drawn(&mut self, drawn: Option<Drawn>) -> bool {
        let is_new = drawn.is_some() && self.drawn != drawn;
        self.drawn = drawn;
        is_new
    }
    pub(crate) fn current_recipe(&mut self) -> Option<(u64, u64, Recipe)> {
        self.poll();
        let frame = self.frames.get(self.selected)?;
        let k = (0..=self.selected).rev().find(|&i| self.frames[i].key.is_some())?;
        let base = self.frames[k].key.clone()?;
        let deltas = self.frames[k + 1..=self.selected].iter().map(|f| f.changes.clone()).collect();
        Some((self.selected as u64, frame.entry, Recipe { base, deltas, poses: frame.poses.clone() }))
    }
    pub fn status(&self) -> (&'static str, &'static str) {
        match (self.end, self.updates.is_some() || self.thread.is_none()) {
            (Some(_), _) => ("error", "stopped"),
            (_, true) => ("loading", "pending"),
            _ => ("current", "ready"),
        }
    }
    fn start(&mut self) -> Result<(), Failure> {
        let Some(job) = self.job.clone() else { return Ok(()) };
        let (send, receive) = channel();
        let (stop, watch) = (self.stop.clone(), self.watch.take());
        let worker = std::thread::Builder::new()
            .name("c600-film".into())
            .spawn(move || {
                if let Some(watch) = watch {
                    watch(&stop);
                }
                let end = job.build(&send, &mut || stop.load(Ordering::Acquire));
                let _ = send.send(Update::End(end.err()));
            })
            .map_err(|_| (M6H_E_HOST, "The record could not start.".into()))?;
        self.job = None;
        self.thread = Some(worker);
        self.updates = Some(receive);
        Ok(())
    }
    fn poll(&mut self) {
        while let Some(rx) = &self.updates {
            match rx.try_recv() {
                Ok(Update::Whole) => self.whole = true,
                Ok(Update::Frame(f)) => self.frames.push(f),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Ok(Update::End(e)) => {
                    self.end = e;
                    self.updates = None;
                }
                Err(_) => {
                    self.end = Some((UNREAD, 0));
                    self.updates = None;
                }
            }
        }
        if self.values.is_empty() && !self.frames.is_empty() {
            self.seek(0);
        }
    }
    fn seek(&mut self, to: usize) {
        // One XOR list in either direction, including over a checkpoint.
        if self.selected.abs_diff(to) != 1 {
            self.selected = (0..=to).rev().find(|&i| self.frames[i].key.is_some()).unwrap();
            self.values = self.frames[self.selected].key.clone().unwrap();
        }
        while self.selected != to {
            let next = if to < self.selected { to } else { self.selected + 1 };
            let f = &self.frames[next.max(self.selected)];
            if let Some(back) = &f.back {
                self.values = if to < self.selected { back.clone() } else { f.key.clone().unwrap() };
            } else {
                let values = Arc::make_mut(&mut self.values);
                for &(i, x) in f.changes.iter() {
                    values[i as usize] ^= x;
                }
            }
            self.selected = next;
        }
    }
    fn state(&self) -> Value {
        let num = |n: u64| Value::Int(n as i64);
        let frame = self.frames.get(self.selected);
        let drawn = self.drawn.as_ref().map_or(Value::Null, |d| {
            json::object([("position", num(d.position)), ("entry", num(d.entry)), ("digest", text(&d.digest))])
        });
        json::object([
            ("version", num(1)),
            ("view", text(&self.view)),
            ("solve", num(self.solve)),
            ("status", text(self.status().1)),
            ("position", frame.map_or(Value::Null, |_| num(self.selected as u64))),
            ("entry", frame.map_or(Value::Null, |f| num(f.entry))),
            ("calculated", num(self.frames.len() as u64)),
            ("whole_steps", Value::Bool(self.whole)),
            ("bytes", num(self.frames.last().map_or(0, |f| f.bytes as u64))),
            ("why", self.end.map_or(Value::Null, |(why, _)| text(why))),
            ("stopped_at", self.end.map_or(Value::Null, |(_, at)| num(at))),
            ("drawn", drawn),
        ])
    }
}

impl ShellHost {
    pub(crate) fn end_film(&self) {
        let dropped = self.further.upgrade().and_then(|open| open.lock().unwrap().take_film());
        drop(dropped);
    }
    /// Only the future record pane consumes this. Never a command or a pick.
    pub fn at(&self, view: &str) -> Option<Picture> {
        let open = self.further.upgrade()?;
        let open = open.lock().unwrap();
        let film = open.film.as_ref().filter(|f| f.view == view)?;
        let values = film.values.clone();
        Some(match &film.frames.get(film.selected)?.poses {
            None => Picture::Labels(values),
            Some(table) => Picture::Poses(values, table.clone()),
        })
    }
    #[doc(hidden)]
    pub fn watch_film(&self, watch: Option<Watch>) -> Weak<AtomicBool> {
        let open = self.further.upgrade().unwrap();
        let mut open = open.lock().unwrap();
        let film = open.film.as_mut().unwrap();
        film.watch = watch;
        Arc::downgrade(&film.stop)
    }
}

enum Ask {
    Open,
    At(u32),
    State,
    Close,
}
unsafe fn ask(host: *mut ShellHost, id: *const u8, len: usize, what: Ask) -> i32 {
    // SAFETY: all four exports require exclusive use and readable bytes.
    unsafe {
        with_host(host, |shell| {
            let view = utf8(id, len, "record view")?;
            let bad = || (M6H_E_INVALID_ARGUMENT, "Open this record first.".to_owned());
            let open = shell.further.upgrade().ok_or_else(bad)?;
            let mut open = open.lock().unwrap();
            shell.past.flush_drawn(&mut open, &mut shell._recorded);
            let film = open.film.as_mut().filter(|f| f.view == view).ok_or_else(bad)?;
            if matches!(what, Ask::Close) {
                let dropped = open.take_film();
                drop(open);
                drop(dropped);
                shell.sync_past();
                shell.answer = json::object([("view", text(view)), ("status", text("closed"))]).canonical();
                return Ok(());
            }
            match what {
                Ask::Open => film.start()?,
                _ if film.thread.is_none() => return Err(bad()),
                _ => {}
            }
            film.poll();
            if let Ask::At(n) = what {
                if (n as usize) < film.frames.len() {
                    film.seek(n as usize);
                } else if film.updates.is_none() || n as usize >= replay::MAX_POSITIONS {
                    return Err((M6H_E_INVALID_ARGUMENT, "That step is outside the record.".into()));
                }
            }
            shell.answer = film.state().canonical();
            drop(open);
            shell.sync_past_request();
            Ok(())
        })
    }
}

/// # Safety
/// The host is live and exclusive. The view names len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_film_open(host: *mut ShellHost, view: *const u8, len: usize) -> i32 {
    unsafe { ask(host, view, len, Ask::Open) }
}
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_at(host: *mut ShellHost, view: *const u8, len: usize, position: u32) -> i32 {
    unsafe { ask(host, view, len, Ask::At(position)) }
}
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_state(host: *mut ShellHost, view: *const u8, len: usize) -> i32 {
    unsafe { ask(host, view, len, Ask::State) }
}
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_close(host: *mut ShellHost, view: *const u8, len: usize) -> i32 {
    unsafe { ask(host, view, len, Ask::Close) }
}
