//! A record is display data only. The worker never owns the session, renderer or live command layer.
//!
//! ## What a film keeps
//!
//! With Jumble off all along, a film keeps the turns on one tape ([`Tape`]) and about [`KEPT`] states on the way. Every
//! picture, also that of a step which has no position of its own, is turned on or back from the nearest state, by the worker
//! that builds its bundle: one of these, or the picture that it built last. That worker compares it with the digest in the
//! journal. Once Jumble was on, the film keeps a state for each position, as the command layer replays them.
//!
//! ## The bar
//!
//! [`m6h_film_seek`], [`m6h_film_play`] and [`m6h_film_stop`]; what the window sends and shows is in
//! `docs/progress/1.0/wiring-2/W8-window.md`. The replay goes by the clock: it passes over positions when the pictures take
//! longer than their time, but it goes on from a position only when that one's picture was in a frame.
use crate::past::Key;
use crate::{services::text, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE};
use c600_command::film::{film_source, FilmInputs, FilmPlace, FilmPlan, FilmSource, Tape};
use c600_command::replay::{self, PositionState};
use c600_command::CommandLayer;
use c600_jumble::state::Pose;
use c600_kernel::json::{self, Value};
use c600_session::command_store::{HistoryReader, JournalStore};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

/// About how many states a film with Jumble off keeps, and the least number of turns between two of them.
const KEPT: usize = 64;
const APART: usize = 500;
/// The time of a whole replay, and its bounds.
const MINUTE: u32 = 60_000;
const TIMES: std::ops::RangeInclusive<u32> = 1_000..=3_600_000;
/// How long a replay waits for a frame with the picture where it stands. Then it goes on without it.
const PATIENCE: Duration = Duration::from_secs(5);

/// A session's journal up to now, for another thread to read: no thread that draws waits for that.
pub(crate) struct Journal {
    source: FilmSource,
    /// It holds the session's files open, so that the end of the session takes it back.
    reader: Mutex<Option<HistoryReader>>,
    folder: PathBuf,
    session: String,
    actions: u64,
}

impl Journal {
    pub(crate) fn of(layer: &CommandLayer<JournalStore>, folder: &Path) -> Journal {
        Journal {
            source: film_source(layer),
            reader: Mutex::new(Some(layer.store().history_reader())),
            folder: folder.to_owned(),
            session: layer.revision().session.clone(),
            actions: layer.position().order,
        }
    }
    /// The actions that there were when this was made. None after a stop or the end of the session, and when the files are
    /// not whole or are those of another session. It can be read once.
    pub(crate) fn read(&self, stop: &mut dyn FnMut() -> bool) -> Option<FilmInputs> {
        let prefix = replay::Prefix::capture(&self.folder, stop).ok()?;
        if stop() || prefix.session != self.session || prefix.actions < self.actions {
            return None;
        }
        let reader = self.reader.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        let history = reader.history().ok()?;
        let whole = history.damaged.is_none() && history.transactions.len() as u64 >= self.actions;
        whole.then(|| self.source.clone().with(history))
    }
    pub(crate) fn release(&self) {
        drop(self.reader.lock().unwrap_or_else(PoisonError::into_inner).take());
    }
}

pub(crate) type Read = dyn Fn(&mut dyn FnMut() -> bool) -> Option<FilmInputs> + Send + Sync;

#[derive(Clone)]
pub(crate) struct Job {
    pub read: Arc<Read>,
    pub finishes: BTreeSet<u64>,
    pub solve: u64,
    pub from: u64,
    pub to: Option<u64>,
}

/// Piece indices in the second variant refer to this position's exact pose table.
pub enum Picture {
    Labels(Arc<[i32]>),
    Poses(Arc<[i32]>, Arc<[Pose]>),
}

/// A kept state and the way from it to the picture's, so that no other thread than the bundle worker goes it.
pub(crate) struct Recipe {
    base: Arc<[i32]>,
    way: Way,
    poses: Option<Arc<[Pose]>>,
    /// The digest that the journal wrote of this state, when an action ended there.
    written: Option<String>,
}

enum Way {
    /// At most 29 lists of changes.
    Changes(Vec<Arc<[(u32, i32)]>>),
    /// From one moment of the tape to another.
    Turns(Arc<Tape>, usize, usize),
}

impl Recipe {
    /// The labels of the state, or each piece's index in the table of its poses; none when the tape has no such turns.
    pub(crate) fn materialize(self) -> Option<(Arc<[i32]>, Option<Arc<[Pose]>>)> {
        let mut values = self.base;
        match self.way {
            Way::Changes(lists) => {
                for list in &lists {
                    let values = Arc::make_mut(&mut values);
                    list.iter().for_each(|&(i, x)| values[i as usize] ^= x);
                }
            }
            Way::Turns(_, from, to) if from == to => {}
            Way::Turns(tape, from, to) => tape.turn(Arc::make_mut(&mut values), from, to, &mut || false)?,
        }
        Some((values, self.poses))
    }
    /// The moment of the tape that this is, for [`Recipe::go_from`].
    pub(crate) fn moment(&self) -> Option<(Weak<Tape>, usize)> {
        match &self.way {
            Way::Turns(tape, _, to) => Some((Arc::downgrade(tape), *to)),
            Way::Changes(_) => None,
        }
    }
    /// Begins at the state `labels` of another moment when that is nearer.
    pub(crate) fn go_from(&mut self, (of, at): &(Weak<Tape>, usize), labels: &Arc<[i32]>) {
        if let Way::Turns(tape, from, to) = &mut self.way {
            if std::ptr::eq(of.as_ptr(), Arc::as_ptr(tape)) && at.abs_diff(*to) < from.abs_diff(*to) {
                (*from, self.base) = (*at, labels.clone());
            }
        }
    }
    pub(crate) fn has_poses(&self) -> bool {
        self.poses.is_some()
    }
    pub(crate) fn written(&self) -> Option<String> {
        self.written.clone()
    }
    pub(crate) fn owned_bytes(&self) -> usize {
        match &self.way {
            Way::Changes(lists) => lists.capacity() * size_of::<Arc<[(u32, i32)]>>(),
            Way::Turns(..) => 0,
        }
    }
}

/// One position of a film in which Jumble was on.
struct Frame {
    key: Option<Arc<[i32]>>,
    changes: Arc<[(u32, i32)]>,
    poses: Option<Arc<[Pose]>>,
    bytes: usize,
}

/// What a film goes through, known before any of its states.
struct Reel {
    places: Vec<FilmPlace>,
    /// The actions of the whole solve that moved something, also when the film is only a stretch of it.
    steps: Vec<u64>,
    every_turn: bool,
    /// With Jumble off all along, and its bytes.
    tape: Option<Arc<Tape>>,
    tape_bytes: usize,
}

type Kept = (usize, Arc<[i32]>);
type End = (&'static str, u64);
enum Update {
    Reel(Reel),
    Kept(Vec<Kept>),
    Frame(Frame),
    End(Option<End>),
}
const UNREAD: &str = "The record could not be read.";
const SHORT: &str = "The record ends before that step.";

/// The labels of a state, or each piece's index in the table of its poses.
fn values(state: PositionState) -> (Arc<[i32]>, Option<Arc<[Pose]>>) {
    match state {
        PositionState::Labels(s) => (s.labels().into(), None),
        PositionState::Poses(s) => {
            let s = s.state();
            (s.pose_ids().iter().map(|&v| v as i32).collect(), Some(s.poses().into()))
        }
    }
}

impl From<PositionState> for Recipe {
    fn from(state: PositionState) -> Recipe {
        let (base, poses) = values(state);
        Recipe { base, way: Way::Changes(Vec::new()), poses, written: None }
    }
}

impl Job {
    fn build(&self, send: &Sender<Update>, stop: &mut dyn FnMut() -> bool) -> Result<(), End> {
        let inputs = (self.read)(stop).ok_or((UNREAD, 0))?;
        let mut plan = inputs.plan(self.solve, self.finishes.clone(), stop, |entry| (UNREAD, entry))?;
        let (count, end) = (plan.places.len() as u64, plan.places.last().map_or(self.solve, |last| last.entry));
        plan.places.truncate(self.to.map_or(usize::MAX, |to| to as usize + 1));
        plan.places.drain(..plan.places.len().min(self.from as usize));
        let places = plan.places.clone();
        if let Some(last) = places.last() {
            let tape = inputs.tape(last.entry, stop).map(Arc::new);
            let tape_bytes = tape.as_ref().map_or(0, |tape| tape.bytes());
            let FilmPlan { places: all, steps, every_turn } = plan;
            let _ = send.send(Update::Reel(Reel { places: all, steps, every_turn, tape: tape.clone(), tape_bytes }));
            match tape {
                Some(tape) => self.turned(&places, &tape, send, stop)?,
                None => self.replayed(&inputs, &places, send, stop)?,
            }
        }
        if count > self.to.unwrap_or(self.from) { Ok(()) } else { Err((SHORT, end)) }
    }

    /// Keeps states along the tape. Each goes out once the digest of the action in which it stands was compared.
    fn turned(
        &self,
        places: &[FilmPlace],
        tape: &Tape,
        send: &Sender<Update>,
        stop: &mut dyn FnMut() -> bool,
    ) -> Result<(), End> {
        let (first, last) = (tape.turn_at(places[0]), places[places.len() - 1]);
        let end = tape.turn_at(FilmPlace::after(last.entry));
        let apart = (end - first).div_ceil(KEPT).max(APART);
        let (mut labels, mut at, mut next, mut held) = (tape.start().to_vec(), 0, first, Vec::new());
        loop {
            let unread = || (UNREAD, tape.entry_at(next));
            tape.turn(&mut labels, at, next, stop).ok_or_else(unread)?;
            at = next;
            held.push((at, labels.as_slice().into()));
            if tape.written(at).is_some() {
                if !tape.holds(at, &labels) {
                    return Err(unread());
                }
                if send.send(Update::Kept(std::mem::take(&mut held))).is_err() {
                    return Ok(());
                }
            }
            if at == end {
                return Ok(());
            }
            // The end of an action, unless that is far.
            let whole = tape.whole_from(at + apart);
            next = if whole > at + 2 * apart { at + apart } else { whole }.min(end);
        }
    }

    fn replayed(
        &self,
        inputs: &FilmInputs,
        places: &[FilmPlace],
        send: &Sender<Update>,
        stop: &mut dyn FnMut() -> bool,
    ) -> Result<(), End> {
        let (mut previous, mut n, mut bytes) = (Arc::<[i32]>::default(), 0, 0);
        let emit = |place: FilmPlace, state| {
            let (values, poses) = values(state);
            // At a crossing the two arrays have different meanings and sizes.
            let crossing = previous.len() != values.len();
            let key = (crossing || n % 30 == 0).then(|| values.clone());
            let pairs = previous.iter().zip(values.iter()).enumerate().take(if crossing { 0 } else { values.len() });
            let changes: Arc<[_]> = pairs.filter_map(|(i, (a, b))| (a != b).then_some((i as u32, a ^ b))).collect();
            // Charge shared matrices again at each use. Leave 40 MB for the reader, cursor and scratch.
            bytes += 256 + 8 * changes.len() + 4 * key.iter().map(|a| a.len()).sum::<usize>();
            for pose in poses.iter().flat_map(|a| a.iter()) {
                bytes += size_of::<Pose>();
                if let Pose::M(m) = pose {
                    let words = m.iter().flatten().flat_map(|q| [q.a(), q.b(), q.d()]);
                    bytes += 4096 + words.map(|v| v.bits() as usize / 4).sum::<usize>();
                }
            }
            if bytes > 160_000_000 {
                return Err(("The record reached its memory limit.", place.entry));
            }
            (previous, n) = (values, n + 1);
            Ok(send.send(Update::Frame(Frame { key, changes, poses, bytes })).is_err())
        };
        inputs.states(places, stop, emit, |entry| (UNREAD, entry))
    }
}

/// The image that the newest confirmed frame showed in a record pane for this film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drawn { pub position: u64, pub entry: u64, pub digest: String }
static NEXT_FILM: AtomicU64 = AtomicU64::new(1);

type Watch = Arc<dyn Fn(&AtomicBool) + Send + Sync>;
/// A picture of the film: its position, or the last one before it, and its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    position: usize,
    place: FilmPlace,
}

/// A replay that goes on: where and when its clock began, and since when the picture stands where it is now.
struct Play {
    from: usize,
    since: Instant,
    stood: Instant,
}

#[derive(Default)]
pub(crate) struct Film {
    pub(crate) id: u64,
    pub view: String,
    job: Option<Job>,
    solve: u64,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    updates: Option<Receiver<Update>>,
    reel: Option<Reel>,
    kept: Vec<Kept>,
    frames: Vec<Frame>,
    selected: Option<Spot>,
    /// What was asked for and is not calculated yet.
    awaited: Option<Spot>,
    /// The step that was asked for, when the film has only an earlier picture for it.
    missed: Option<u64>,
    play: Option<Play>,
    millis: u32,
    /// The picture that could not be built.
    broken: Option<Spot>,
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
        (film.id, film.view, film.solve) = (NEXT_FILM.fetch_add(1, Ordering::Relaxed), view.into(), job.solve);
        (film.job, film.millis) = (Some(job), MINUTE);
        film
    }
    pub(crate) fn set_drawn(&mut self, drawn: Option<Drawn>) -> bool {
        let is_new = drawn.is_some() && self.drawn != drawn;
        self.drawn = drawn;
        is_new
    }
    /// The picture that the film stands at, for the record pane.
    pub(crate) fn key(&self) -> Option<Key> {
        let spot = self.selected.filter(|spot| self.broken != Some(*spot))?;
        let (position, place) = (spot.position as u64, spot.place);
        Some(Key { film_id: self.id, position, entry: place.entry, whole: place.is_after() })
    }
    pub(crate) fn recipe(&self) -> Option<Recipe> {
        let (spot, reel) = (self.selected?, self.reel.as_ref()?);
        if let Some(tape) = &reel.tape {
            let to = tape.turn_at(spot.place);
            let next = self.kept.partition_point(|(turn, _)| *turn <= to);
            let near = &self.kept[next.saturating_sub(1)..self.kept.len().min(next + 1)];
            let (from, base) = near.iter().min_by_key(|(turn, _)| turn.abs_diff(to))?;
            let written = spot.place.is_after().then(|| tape.written(to)).flatten().map(str::to_owned);
            return Some(Recipe { base: base.clone(), way: Way::Turns(tape.clone(), *from, to), poses: None, written });
        }
        let frames = self.frames.get(..=spot.position)?;
        let at = frames.iter().rposition(|frame| frame.key.is_some())?;
        let lists = frames[at + 1..].iter().map(|frame| frame.changes.clone()).collect();
        let poses = frames[spot.position].poses.clone();
        Some(Recipe { base: frames[at].key.clone()?, way: Way::Changes(lists), poses, written: None })
    }
    /// The picture `key` could not be built, or is not the state that the journal wrote.
    pub(crate) fn break_at(&mut self, key: &Key) {
        if self.key().as_ref() == Some(key) {
            self.broken = self.selected;
        }
        if key.film_id == self.id {
            (self.end, self.play) = (Some((UNREAD, key.entry)), None);
        }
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
    pub(crate) fn poll(&mut self) {
        while let Some(rx) = &self.updates {
            match rx.try_recv() {
                Ok(Update::Reel(reel)) => self.reel = Some(reel),
                Ok(Update::Kept(states)) => self.kept.extend(states),
                Ok(Update::Frame(f)) => self.frames.push(f),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Ok(Update::End(e)) => {
                    self.end = self.end.or(e);
                    self.updates = None;
                }
                Err(_) => {
                    self.end = self.end.or(Some((UNREAD, 0)));
                    self.updates = None;
                }
            }
        }
        if self.selected.is_none() {
            self.selected = self.position(0).filter(|first| self.reaches(*first));
        }
        if let Some(spot) = self.awaited.filter(|spot| self.reaches(*spot)) {
            (self.selected, self.awaited) = (Some(spot), None);
        }
    }
    fn places(&self) -> &[FilmPlace] {
        self.reel.as_ref().map_or(&[], |reel| &reel.places)
    }
    fn position(&self, position: usize) -> Option<Spot> {
        self.places().get(position).map(|&place| Spot { position, place })
    }
    /// Whether the picture can be made from what the worker has sent.
    fn reaches(&self, spot: Spot) -> bool {
        match self.reel.as_ref().and_then(|reel| reel.tape.as_ref()) {
            Some(tape) => self.kept.last().is_some_and(|(turn, _)| tape.turn_at(spot.place) <= *turn),
            None => spot.position < self.frames.len(),
        }
    }
    /// How many positions, from the first on, can be shown.
    fn calculated(&self) -> usize {
        let Some(reel) = &self.reel else { return 0 };
        let Some(tape) = &reel.tape else { return self.frames.len() };
        let reached = self.kept.last().map(|(turn, _)| *turn);
        reel.places.partition_point(|place| Some(tape.turn_at(*place)) <= reached)
    }
    /// The number of the step that `place` is in, counted from 1 in the whole solve; 0 is the state that it began from.
    fn step_of(&self, place: FilmPlace) -> u64 {
        self.reel.as_ref().map_or(0, |reel| reel.steps.partition_point(|entry| *entry <= place.entry) as u64)
    }
    /// Goes to a picture, now or when it is calculated. A replay goes on from there.
    fn go(&mut self, spot: Spot, missed: Option<u64>, now: Instant) {
        (self.awaited, self.missed) = (Some(spot), missed);
        if let Some(play) = &mut self.play {
            *play = Play { from: spot.position, since: now, stood: now };
        }
        self.poll();
    }
    /// Goes to the state after a step, by its number or by its action.
    fn seek(&mut self, what: u32, number: u64, now: Instant) -> Result<(), Failure> {
        let Some(reel) = &self.reel else { return Err(self.unknown()) };
        let entry = match (what, number.checked_sub(1)) {
            (0, None) => Some(self.solve),
            (0, Some(before)) => reel.steps.get(before as usize).copied(),
            (1, _) => Some(number).filter(|n| *n == self.solve || reel.steps.binary_search(n).is_ok()),
            _ => return Err((M6H_E_INVALID_ARGUMENT, "Name a step by its number or by its action.".into())),
        };
        let inside = |place: &FilmPlace| reel.places.first() <= Some(place) && Some(place) <= reel.places.last();
        let place = entry.map(FilmPlace::after).filter(inside).ok_or_else(outside)?;
        let position = reel.places.partition_point(|one| *one <= place) - 1;
        let exact = reel.tape.is_some() || reel.places[position] == place;
        let missed = (!exact).then(|| self.step_of(place));
        let place = if exact { place } else { reel.places[position] };
        self.go(Spot { position, place }, missed, now);
        Ok(())
    }
    fn unknown(&self) -> Failure {
        (M6H_E_UNAVAILABLE, self.end.map_or("The record is still being read.", |(why, _)| why).into())
    }
    /// Begins a replay that takes `millis` from the first position to the last; 0 is one minute. At the end it begins anew.
    fn begin(&mut self, millis: u32, now: Instant) -> Result<(), Failure> {
        let millis = if millis == 0 { MINUTE } else { millis };
        if !TIMES.contains(&millis) {
            return Err((M6H_E_INVALID_ARGUMENT, "A replay takes from one second to one hour.".into()));
        }
        let first = self.position(0).filter(|_| self.end.is_none()).ok_or_else(|| self.unknown())?;
        let spot = self.awaited.or(self.selected).unwrap_or(first);
        let spot = if spot.position + 1 >= self.places().len() { first } else { spot };
        (self.play, self.millis) = (Some(Play { from: 0, since: now, stood: now }), millis);
        self.go(spot, None, now);
        Ok(())
    }
    /// Moves a replay on to where its clock is. `shown` tells whether the picture where it stands was in a frame, and is
    /// none while no pane shows the film.
    pub(crate) fn tick(&mut self, shown: Option<bool>, now: Instant) {
        let (Some(at), Some(last)) = (self.selected, self.places().len().checked_sub(1)) else { return };
        let reached = self.calculated();
        let Some(play) = &mut self.play else { return };
        if self.end.is_some() {
            self.play = None;
            return;
        }
        // The clock waits for what is not calculated yet.
        if self.awaited.is_some() {
            (play.since, play.stood) = (now, now);
            return;
        }
        if shown == Some(false) && now.saturating_duration_since(play.stood) < PATIENCE {
            return;
        }
        if at.position < last {
            let time = now.saturating_duration_since(play.since).as_millis() * last as u128 / u128::from(self.millis);
            let due = last.min(play.from + time.min(last as u128) as usize);
            let here = due.min(reached.saturating_sub(1));
            if here < due {
                (play.from, play.since) = (here, now);
            }
            if here <= at.position {
                return;
            }
            play.stood = now;
            (self.selected, self.missed) = (self.position(here), None);
            if here < last || shown.is_some() {
                return;
            }
        }
        self.play = None;
    }
    fn state(&self) -> Value {
        let num = |n: u64| Value::Int(n as i64);
        let or_null = |n: Option<u64>| n.map_or(Value::Null, num);
        let drawn = self.drawn.as_ref().map_or(Value::Null, |d| {
            json::object([("position", num(d.position)), ("entry", num(d.entry)), ("digest", text(&d.digest))])
        });
        let (at, reel) = (self.selected, self.reel.as_ref());
        let step = at.map(|at| self.step_of(at.place));
        let states = self.kept.iter().map(|(_, labels)| size_of_val(&**labels)).sum::<usize>();
        let bytes = states + reel.map_or(0, |reel| reel.tape_bytes) + self.frames.last().map_or(0, |f| f.bytes);
        json::object([
            ("version", num(1)),
            ("view", text(&self.view)),
            ("solve", num(self.solve)),
            ("status", text(self.status().1)),
            ("position", or_null(at.map(|at| at.position as u64))),
            ("entry", or_null(at.map(|at| at.place.entry))),
            ("step", or_null(step)),
            ("asked", or_null(self.awaited.map(|spot| self.step_of(spot.place)).or(self.missed))),
            ("positions", or_null(reel.map(|reel| reel.places.len() as u64))),
            ("steps", or_null(reel.map(|reel| reel.steps.len() as u64))),
            ("calculated", num(self.calculated() as u64)),
            ("whole_steps", Value::Bool(reel.is_some_and(|reel| !reel.every_turn))),
            ("playing", Value::Bool(self.play.is_some())),
            ("millis", num(self.millis.into())),
            ("bytes", num(bytes as u64)),
            ("why", self.end.map_or(Value::Null, |(why, _)| text(why))),
            ("stopped_at", or_null(self.end.map(|(_, at)| at))),
            ("drawn", drawn),
        ])
    }
}

fn outside() -> Failure {
    (M6H_E_INVALID_ARGUMENT, "That step is outside the record.".into())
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
        let (values, poses) = open.film.as_ref().filter(|f| f.view == view)?.recipe()?.materialize()?;
        Some(match poses {
            None => Picture::Labels(values),
            Some(table) => Picture::Poses(values, table),
        })
    }
    /// The time by which a replay goes, or the clock's own.
    #[doc(hidden)]
    pub fn film_time(&mut self, now: Option<Instant>) {
        self.past.now = now;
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
    Seek(u32, u64),
    Play(u32),
    Stop,
    State,
    Close,
}
unsafe fn ask(host: *mut ShellHost, id: *const u8, len: usize, what: Ask) -> i32 {
    // SAFETY: all these exports require exclusive use and readable bytes.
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
            let now = shell.past.time();
            match what {
                Ask::At(n) => match film.position(n as usize) {
                    Some(spot) => film.go(spot, None, now),
                    None if film.reel.is_some() || film.updates.is_none() => return Err(outside()),
                    None if n as usize >= replay::MAX_POSITIONS => return Err(outside()),
                    None => {}
                },
                Ask::Seek(what, number) => film.seek(what, number, now)?,
                Ask::Play(millis) => film.begin(millis, now)?,
                Ask::Stop => film.play = None,
                _ => {}
            }
            film.tick(shell.past.stands(film), now);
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
/// Goes to the state after a step: with `what` 0 after the step with that number in the solve, where 0 is the state that the
/// solve began from, and with `what` 1 after the step with that action's number in the journal.
///
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_seek(
    host: *mut ShellHost,
    view: *const u8,
    len: usize,
    what: u32,
    number: u64,
) -> i32 {
    unsafe { ask(host, view, len, Ask::Seek(what, number)) }
}
/// Replays the record from where it stands, or anew from its end. `millis` is the time of the whole record; 0 is a minute.
///
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_play(host: *mut ShellHost, view: *const u8, len: usize, millis: u32) -> i32 {
    unsafe { ask(host, view, len, Ask::Play(millis)) }
}
/// # Safety
/// As for [m6h_film_open].
#[no_mangle]
pub unsafe extern "C" fn m6h_film_stop(host: *mut ShellHost, view: *const u8, len: usize) -> i32 {
    unsafe { ask(host, view, len, Ask::Stop) }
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

#[cfg(test)]
mod tests;
