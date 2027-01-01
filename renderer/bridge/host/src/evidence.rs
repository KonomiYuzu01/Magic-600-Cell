//! K2 J3: the host's half of the private record of a solver run. The journal says what a solve became, and this what no
//! journal holds: which work began, how it ended, and which solves were opened. The rows and their meaning are in
//! `rust/c600-k2-judge/README.md`, "The stream".
//!
//! A driver that keeps such a record starts the program with `M600_EVIDENCE="<launch> <handle>"`: the number of the
//! launch and the writing end of a pipe that this process inherited. Without the variable there is no [`Record`], and
//! with it no queue, no thread and no look at the clock; every call here returns at once. A practice copy's variable has
//! a third number, the process of the window that started it: the copy fetches the pipe there by itself ([`begin`]).
//!
//! - **With its record or not at all.** Where the variable asks for a record that cannot begin, or whose last row is
//!   written, no host is made ([`Host::new`]).
//! - **By construction.** [`Solve::begin`] is the one place where work begins. Its [`Work`] ends once: by its receipt,
//!   by its drop, or with its solve. A [`Solve`] closes when it is dropped. The record itself knows what goes on, so
//!   that nothing ends twice and its last row leaves nothing open.
//! - **No text.** A [`Row`] holds whole numbers, digests and the words of the format, and no other type.
//! - **Nobody waits.** A row goes into a queue of [`WAITING`] places without a wait, and a thread writes it to the
//!   pipe. Once a row found no place, or nobody reads, the record is lost: its last row says so, if it still can. Only
//!   the end of the last host waits, for at most the sum of [`PATIENCE`].
//! - **A picture once.** The window draws the same picture hundreds of times a second. [`Shown`] tells its frames until
//!   one of them is confirmed, and again after any other row or once the picture is another one.
//! - **Whole or lost.** What has no row loses the record ([`lose`]): a call that panicked, and a research session whose
//!   opening has an end that nobody knows. Work of a research worker that died ended by `unknown_outcome`.
//! - **A copy's end.** The window tells how each practice copy that it announced ended (`outcome`), before its own last row.
//!
//! Headless tests show the rows and their order, and nothing of a window.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c600_command::journal::event_order;
use c600_command::{
    CancelReason, CommandLayer, CompletionKind, CountedSet, Error as LayerError, FilterPreview, Position, Receipt, Shell, Status,
    DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, FILTER_PREVIEW_ROW, LOG_CHECK_ROW,
};
use c600_digest::{hex, sha256};
use c600_kernel::json::{self, Value};
use c600_session::command_store::JournalStore;

const VARIABLE: &str = "M600_EVIDENCE";
/// The rows that wait for the writer at most.
const WAITING: usize = 1 << 14;
/// How long the writer rests when no row waits. It never sleeps on a lock that a host's thread takes.
const REST: Duration = Duration::from_millis(4);
/// The bytes that the writer gathers before it writes. At most one pipe buffer so two processes never tear a row.
const PART: usize = 4096;
/// What the end of the last host gives the reader, and then the writer that is told to stop.
const PATIENCE: [Duration; 2] = [Duration::from_millis(1500), Duration::from_millis(300)];

type Digest = [u8; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Dispatch,
    Job,
}

const KINDS: [&str; 2] = ["dispatch", "job"];

/// How work ended, in the words of the format ([`FATES`]). A command whose job goes on is `Running`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    Running,
    Committed,
    Completed,
    Refused,
    Failed,
    Cancelled,
    Superseded,
    Unknown,
}

const FATES: [&str; 8] =
    ["running", "committed", "completed", "refused", "failed", "cancelled", "superseded", "unknown_outcome"];

/// How a practice copy ends: closed by the solver, never started, died or did not open its solve, closed with the program that
/// asked it to, or still there when that program went.
const ENDS: [Fate; 5] = [Fate::Completed, Fate::Refused, Fate::Failed, Fate::Cancelled, Fate::Unknown];

impl Fate {
    /// The fate that `receipt` tells of work that `landed` something in the journal or not.
    fn of(receipt: &Receipt, landed: bool) -> Fate {
        match &receipt.status {
            _ if goes_on(receipt) => Fate::Running,
            Status::Committed(_) if landed => Fate::Committed,
            Status::Committed(_) | Status::Accepted | Status::Completed(_) => Fate::Completed,
            Status::Refused(_) if !landed => Fate::Refused,
            Status::Refused(_) | Status::Failed(_) => Fate::Failed,
            Status::Cancelled(CancelReason::Superseded(_)) => Fate::Superseded,
            Status::Cancelled(_) => Fate::Cancelled,
            Status::UnknownOutcome | Status::Running(_) => Fate::Unknown,
        }
    }
}

/// What a row says beside its place in the launch.
#[derive(Clone, Copy, Debug)]
enum Row {
    Press(u64),
    Posted(u64, u64),
    Seen(u64),
    Named(u64, u64),
    List { id: u64, command: Digest, cap: u64, state: Digest, revision: u64, protection: u64, len: u64, hash: Digest, end: u64 },
    Displayed(u64, u64),
    Staged(u64, u64, u64),
    /// `laid` is what the window told of the arrangement that this row stores: the input that changed it, 0 where the window knows of
    /// none, and the sum of what that changed.
    Route { id: u64, press: u64, ticket: u64, row: Digest, preview: u64, cap: u64, item: u64, laid: Option<(u64, u64)> },
    Refusal { work: Kind, id: u64, press: u64, reason: Digest, changed: bool },
    Preview { opening: u64, id: u64, order: u64, base: Digest, draft: Digest, literal: Digest, size: u64 },
    Assigned(u64, u64, u64),
    Adopted(u64, Digest),
    Drawn { key: [u64; 4], revision: u64, preview: u64, camera: Digest, panes: u64 },
    Confirmed([u64; 4]),
    Past { key: [u64; 4], entry: u64, state: Digest },
    Drafts(u64, bool, Digest),
    Opening { opening: u64, genesis: Digest, epoch: u64 },
    Closing { opening: u64 },
    Begin { work: Kind, id: u64, opening: u64, command: Option<Digest> },
    Action { work: Kind, id: u64, order: u64, state: Digest },
    End { work: Kind, id: u64, fate: Fate },
    Copy(u64),
    /// How the practice copy of the first number ended, and the code that its process left with.
    Outcome(u64, Fate, u64),
    ROpen { opening: u64, epoch: u64 },
    RClose { opening: u64 },
    RBegin { opening: u64, id: u64, row: Digest, command: Option<Digest> },
    RFile { opening: u64, id: u64, order: u64, state: Digest, actions: u64 },
    REnd { opening: u64, id: u64, fate: Fate, state: Digest, last: Digest, order: u64, actions: u64 },
    RRead { opening: u64, id: u64, row: Digest, state: Digest, last: Digest, look: u64, order: u64, actions: u64 },
    RRefused { opening: u64, row: Digest, command: Digest },
    Customised { laid: Digest, file: Digest, found: u64, left: u64 },
    Counted { id: u64, filter: Digest, state: Digest, pieces: u64, stickers: u64, places: Digest },
    Checked { id: u64, file: Digest, passed: bool },
    Saved { id: u64, name: Digest, file: Digest },
    Located { piece: u64, views: u64, place: u64, state: Digest, press: u64 },
    Help { press: u64, topic: Digest },
    Layout { layout: Digest, research: bool },
    Density { press: u64, was: u64, now: u64 },
    Stop { lost: u64, works: [u64; 2], research: u64 },
}

struct Line {
    seq: u64,
    at: u64,
    row: Row,
}

fn int(number: u64) -> Value {
    Value::Int(number as i64)
}

fn text(word: &str) -> Value {
    Value::String(word.to_owned())
}

impl Line {
    fn body(&self, launch: u64) -> String {
        let digest = |digest: &Digest| Value::String(hex(digest));
        let named = |work: Kind| text(KINDS[work as usize]);
        let frame = |[device, surface, generation, sequence]: [u64; 4]| vec![
            ("epoch", int(device)), ("id", int(surface)), ("row", int(generation)), ("frame", int(sequence)),
        ];
        let (kind, own) = match &self.row {
            Row::Press(id) => ("press", vec![("id", int(*id))]),
            Row::Posted(id, press) => ("pressed", vec![("id", int(*id)), ("press", int(*press))]),
            Row::Seen(id) => ("look", vec![("previews", int(*id))]),
            Row::Named(press, cap) => ("decision", vec![("press",int(*press)),("look",int(*cap))]),
            Row::List { id, command, cap, state, revision, protection, len, hash, end } => ("rows", vec![
                ("id",int(*id)),("command",digest(command)),("look",int(*cap)),("state",digest(state)),
                ("order",int(*revision)),("epoch",int(*protection)),("rows",int(*len)),("last",digest(hash)),("actions",int(*end))]),
            Row::Displayed(id, tag) => ("events",vec![("id",int(*id)),("row",int(tag & ((1<<60)-1))),("actions",int(tag>>60))]),
            Row::Staged(press, job, row) => ("actions",vec![("press",int(*press)),("id",int(*job)),
                ("row",int((row>>28)&65535)),("look",int((row>>22)&63)),("order",int((row>>12)&1023)),
                ("decision",int((row>>6)&63)),("frame",int(row&63)),("events",int(row>>44))]),
            Row::Route { id, press, ticket, row, preview, cap, item, laid } => {
                let mut own = vec![
                    ("id", int(*id)), ("press", int(*press)), ("events", int(*ticket)), ("row", digest(row)),
                    ("previews", int(*preview)), ("look", int(*cap)), ("decision", int(*item)),
                ];
                if let Some((by, parts)) = laid {
                    if *by != 0 {
                        own.push(("layout_press", int(*by)));
                    }
                    own.push(("layout_parts", int(*parts)));
                }
                ("dispatch", own)
            }
            Row::Refusal { work, id, press, reason, changed } => ("refused", vec![
                ("work", named(*work)), ("id", int(*id)), ("press", int(*press)), ("command", digest(reason)),
                ("actions", int(*changed as u64)),
            ]),
            Row::Preview { opening, id, order, base, draft, literal, size } => ("previews", vec![
                ("opening", int(*opening)), ("id", int(*id)), ("order", int(*order)), ("state", digest(base)),
                ("command", digest(draft)), ("last", digest(literal)), ("actions", int(*size)),
            ]),
            Row::Assigned(opening, order, id) => ("handed", vec![
                ("opening", int(*opening)), ("order", int(*order)), ("id", int(*id)),
            ]),
            Row::Adopted(id, state) => ("done", vec![("id", int(*id)), ("state", digest(state))]),
            Row::Drawn { key, revision, preview, camera, panes } => {
                let mut own = frame(*key);
                own.extend([("order", int(*revision)), ("previews", int(*preview)), ("state", digest(camera)), ("actions", int(*panes))]);
                ("frame", own)
            }
            Row::Confirmed(key) => ("delivery", frame(*key)),
            Row::Drafts(opening,end,state) => ("state",vec![
                ("opening",int(*opening)),("end",int(*end as u64)),("state",digest(state))]),
            Row::Past { key, entry, state } => {
                let mut own = frame(*key);
                own.extend([("order", int(*entry)), ("state", digest(state))]);
                ("past", own)
            }
            Row::Opening { opening, genesis, epoch } => {
                ("opening", vec![("opening", int(*opening)), ("genesis", digest(genesis)), ("epoch", int(*epoch))])
            }
            Row::Closing { opening } => ("closing", vec![("opening", int(*opening))]),
            Row::Begin { work, id, opening, command } => {
                let command = command.as_ref().map_or(Value::Null, digest);
                let own = [("work", named(*work)), ("id", int(*id)), ("opening", int(*opening)), ("command", command)];
                ("begin", own.into())
            }
            Row::Action { work, id, order, state } => {
                let own = [("work", named(*work)), ("id", int(*id)), ("order", int(*order)), ("state", digest(state))];
                ("action", own.into())
            }
            Row::End { work, id, fate } => {
                ("end", vec![("work", named(*work)), ("id", int(*id)), ("fate", text(FATES[*fate as usize]))])
            }
            Row::Copy(id) => ("copy", vec![("id", int(*id))]),
            Row::Outcome(id, fate, code) => {
                ("outcome", vec![("id", int(*id)), ("fate", text(FATES[*fate as usize])), ("code", int(*code))])
            }
            Row::ROpen { opening, epoch } => ("ropen", vec![("opening", int(*opening)), ("epoch", int(*epoch))]),
            Row::RClose { opening } => ("rclose", vec![("opening", int(*opening))]),
            Row::RBegin { opening, id, row, command } => {
                let command = command.as_ref().map_or(Value::Null, digest);
                ("rbegin", vec![("opening", int(*opening)), ("id", int(*id)), ("row", digest(row)), ("command", command)])
            }
            Row::RFile { opening, id, order, state, actions } => ("rfile", vec![
                ("opening", int(*opening)), ("id", int(*id)), ("order", int(*order)), ("state", digest(state)), ("actions", int(*actions)),
            ]),
            Row::REnd { opening, id, fate, state, last, order, actions } => ("rend", vec![
                ("opening", int(*opening)), ("id", int(*id)), ("fate", text(FATES[*fate as usize])),
                ("state", digest(state)), ("last", digest(last)), ("order", int(*order)), ("actions", int(*actions)),
            ]),
            Row::RRead { opening, id, row, state, last, look, order, actions } => ("rread", vec![
                ("opening", int(*opening)), ("id", int(*id)), ("row", digest(row)), ("state", digest(state)),
                ("last", digest(last)), ("look", int(*look)), ("order", int(*order)), ("actions", int(*actions)),
            ]),
            Row::RRefused { opening, row, command } => {
                ("rrefused", vec![("opening", int(*opening)), ("row", digest(row)), ("command", digest(command))])
            }
            Row::Customised { laid, file, found, left } => ("overlay", vec![
                ("state", digest(laid)), ("last", digest(file)), ("look", int(*found)), ("rows", int(*left)),
            ]),
            Row::Counted { id, filter, state, pieces, stickers, places } => ("counted", vec![
                ("id", int(*id)), ("row", digest(filter)), ("state", digest(state)),
                ("rows", int(*pieces)), ("events", int(*stickers)), ("last", digest(places)),
            ]),
            Row::Checked { id, file, passed } => ("checked", vec![
                ("id", int(*id)), ("last", digest(file)), ("actions", int(u64::from(*passed))),
            ]),
            Row::Saved { id, name, file } => ("saved", vec![("id", int(*id)), ("row", digest(name)), ("last", digest(file))]),
            Row::Located { piece, views, place, state, press } => ("located", vec![
                ("id", int(*piece)), ("look", int(*views)), ("order", int(*place)), ("state", digest(state)), ("press", int(*press)),
            ]),
            Row::Help { press, topic } => ("help", vec![("press", int(*press)), ("row", digest(topic))]),
            Row::Layout { layout, research } => ("view", vec![("row", digest(layout)), ("look", int(u64::from(*research)))]),
            Row::Density { press, was, now } => ("density", vec![("press", int(*press)), ("was", int(*was)), ("now", int(*now))]),
            Row::Stop { lost, .. } => ("stop", vec![("lost", int(*lost))]),
        };
        let place = [("at", int(self.at)), ("from", text("host")), ("kind", text(kind)), ("launch", int(launch))];
        let fields = own.into_iter().chain(place).chain([("seq", int(self.seq))]);
        Value::Object(fields.map(|(name, value)| (name.to_owned(), value)).collect()).canonical()
    }
}

/// The record of this launch, which all its hosts share.
pub(crate) struct Record {
    launch: u64,
    hosts: AtomicUsize,
    state: Mutex<State>,
}

/// An earlier state in a pane: the film, the position in it, the entry and the digest of the state. Two entries may have the
/// same state, and each is told.
pub(crate) type Earlier = (u64, u64, u64, Digest);

/// What a frame shows, as far as the record tells of it: its device, surface and generation, the numbers and the digest of
/// its row, the earlier state in a pane, and which of the solver's own stages draw the own view, by the number of their
/// changes ([`crate::DllCore::stage_changes`]); 0 without a pane of it. No row names the last two: a picture that is
/// another one by them has a frame and a delivery of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Picture {
    surface: [u64; 3],
    /// The revision, the whole preview and the panes.
    counts: [u64; 3],
    camera: Digest,
    past: Option<Earlier>,
    stages: u64,
}

impl Picture {
    fn row(&self, key: [u64; 4]) -> Row {
        let [revision, preview, panes] = self.counts;
        Row::Drawn { key, revision, preview, camera: self.camera, panes }
    }
}

/// The frames that a confirmation or an earlier state can still belong to, at most.
const FRAMES: usize = 256;

/// The picture that stands since the last other row.
#[derive(Clone, Copy)]
struct Standing {
    picture: Picture,
    /// The number of its first frame since then, and whether that one or a later one is confirmed.
    first: u64,
    confirmed: bool,
}

/// Which frames the record tells of. A frame is left out only while the same picture is confirmed already, its earlier
/// state is told, and nothing else was told since; so each picture has a frame and a delivery, and so has each press.
///
/// The display may pass a frame over, and nobody hears of it. When it passed over the last ones that were told, the first
/// one that is confirmed after them is told with its confirmation, so a standing picture ends with a confirmed frame.
#[derive(Default)]
struct Shown {
    now: Option<Standing>,
    /// The earlier state in a pane, and whether a row told of it since it came up.
    past: (Option<Earlier>, bool),
    /// The frames that were told and those that were left out, as long as they wait for their confirmation, and the
    /// confirmed ones that were told.
    told: VecDeque<([u64; 4], Picture)>,
    left: VecDeque<([u64; 4], Picture)>,
    confirmed: VecDeque<[u64; 4]>,
}

/// What the record says when a frame is confirmed.
#[derive(Debug, PartialEq, Eq)]
enum Confirmed {
    Nothing,
    Delivery,
    /// The frame was left out: its own row comes first.
    FrameToo,
}

fn keep<T>(all: &mut VecDeque<T>, one: T) {
    all.push_back(one);
    if all.len() > FRAMES {
        all.pop_front();
    }
}

impl Shown {
    /// Whether the record tells of the frame `key`, which shows `picture`.
    fn frame(&mut self, key: [u64; 4], picture: Picture) -> bool {
        if self.past.0 != picture.past {
            self.past = (picture.past, false);
        }
        let same = self.now.filter(|now| now.picture == picture);
        if same.is_some_and(|now| now.confirmed) && (picture.past.is_none() || self.past.1) {
            keep(&mut self.left, (key, picture));
            return false;
        }
        if same.is_none() {
            self.now = Some(Standing { picture, first: key[3], confirmed: false });
        }
        keep(&mut self.told, (key, picture));
        true
    }

    /// What the record tells of the confirmation of the frame `key`.
    fn delivery(&mut self, key: [u64; 4]) -> Confirmed {
        let of = |all: &VecDeque<([u64; 4], Picture)>| all.iter().find(|(one, _)| *one == key).map(|(_, picture)| *picture);
        let (told, left) = (of(&self.told), of(&self.left));
        // The display goes forward: what is older on this surface is confirmed no more.
        let older = |one: &[u64; 4]| one[..3] == key[..3] && one[3] <= key[3];
        let passed = self.told.iter().any(|(one, _)| older(one) && *one != key);
        let stands = |picture: Picture| self.now.is_some_and(|now| now.picture == picture && key[3] >= now.first);
        let answer = match (told, left) {
            (Some(_), _) => Confirmed::Delivery,
            (None, Some(picture)) if passed && stands(picture) => Confirmed::FrameToo,
            _ => Confirmed::Nothing,
        };
        if let (Some(now), Some(picture)) = (&mut self.now, told) {
            now.confirmed |= now.picture == picture && key[3] >= now.first;
        }
        if told.is_some() || answer == Confirmed::FrameToo {
            self.told.retain(|(one, _)| !older(one));
            keep(&mut self.confirmed, key);
        }
        self.left.retain(|(one, _)| !older(one));
        answer
    }

    /// Whether the record tells of the earlier state `state` in the frame `key`: when it told of the frame's delivery.
    fn earlier(&mut self, key: [u64; 4], state: Earlier) -> bool {
        let Some(at) = self.confirmed.iter().position(|told| *told == key) else { return false };
        self.confirmed.remove(at);
        self.past.1 |= self.past.0 == Some(state);
        true
    }
}

struct State {
    /// `None` after the last row.
    out: Option<(SyncSender<Line>, JoinHandle<()>)>,
    seq: u64,
    at: u64,
    lost: u64,
    openings: u64,
    /// The works that began, by kind, whether or not their rows arrived.
    begun: [u64; 2],
    /// The work that goes on, and the opening it belongs to.
    works: BTreeMap<(Kind, u64), u64>,
    open: Vec<u64>,
    research_openings: u64,
    research_open: Vec<u64>,
    research_begun: u64,
    research_jobs: BTreeMap<u64, u64>,
    press: u64,
    /// The press that asked last for an object by its name.
    sought: u64,
    /// What the window told of the arrangement that it is about to store ([`Row::Route`]).
    laid: Option<(u64, u64)>,
    /// The input of each posted ticket, and of each command that ran a script of the solver's: that input, or the ticket
    /// that the window has not named yet ([`behind`]).
    posted: VecDeque<(u64, u64)>,
    asked: VecDeque<(Digest, Result<u64, u64>)>,
    /// The states that pictures came to show, by their revision.
    states: VecDeque<(u64, Digest)>,
    shown: Shown,
}

impl State {
    /// The one way of a row to the writer. After the first that is lost none is handed over.
    fn tell(&mut self, row: Row) {
        let Some((rows, _)) = &self.out else { return };
        if !matches!(row, Row::Drawn { .. } | Row::Confirmed(_) | Row::Past { .. }) {
            self.shown.now = None;
        }
        self.seq += 1;
        self.at = self.at.max(os::now());
        if self.lost > 0 || rows.try_send(Line { seq: self.seq, at: self.at, row }).is_err() {
            self.lost += 1;
        }
    }

    fn end(&mut self, work: (Kind, u64), fate: Fate) {
        if self.works.remove(&work).is_some() {
            self.tell(Row::End { work: work.0, id: work.1, fate });
        }
    }

    /// Closes the opening, with what still goes on in it. The opening 0 has no row of its own.
    fn close(&mut self, opening: u64) {
        let left: Vec<_> = self.works.iter().filter(|(_, of)| **of == opening).map(|(work, _)| *work).collect();
        left.into_iter().for_each(|work| self.end(work, Fate::Unknown));
        if let Some(at) = self.open.iter().position(|open| *open == opening) {
            self.open.remove(at);
            self.tell(Row::Closing { opening });
        }
    }
}

/// The record of this program, `None` where nobody asked for one, or an error where one was asked for that cannot be kept.
static RECORD: OnceLock<Result<Option<Record>, ()>> = OnceLock::new();

/// Reads the variable and takes it away from every child.
fn start() -> Result<Option<Record>, ()> {
    let Some(given) = std::env::var_os(VARIABLE) else { return Ok(None) };
    std::env::remove_var(VARIABLE);
    given.to_str().and_then(begin).map(Some).ok_or(())
}

/// The record that `given` asks for: the launch and the handle of the pipe, which a practice copy fetches from the process of the
/// third number. The program that starts a copy holds its pipe by a handle that no child of it can inherit.
fn begin(given: &str) -> Option<Record> {
    // All of it is read before a handle is taken over, since that closes the one that came.
    let numbers = given.split(' ').map(|part| part.parse().ok()).collect::<Option<Vec<u64>>>()?;
    let (launch, pipe) = match numbers[..] {
        [launch, pipe] => (launch, usize::try_from(pipe).ok().filter(|pipe| os::is_pipe(*pipe))?),
        [launch, pipe, parent] => (launch, os::fetched(u32::try_from(parent).ok()?, usize::try_from(pipe).ok()?)?),
        _ => return None,
    };
    Record::over(c600_platform::inherited_pipe(pipe).ok()?, launch)
}

fn record() -> Option<&'static Record> {
    RECORD.get()?.as_ref().ok()?.as_ref()
}

/// Whether a private record is active in this process. Without `M600_EVIDENCE` this is false.
pub(crate) fn active() -> bool {
    record().is_some()
}

/// The record can not be whole any more: something happened that no row tells.
pub(crate) fn lose() {
    record().inspect(|record| record.lose());
}

/// What is in force of the solver's customisations from here on: `laid`, the digest of the effective settings, "" when the
/// program's own stand and nothing was laid over them; `file`, the digest of the file that they were laid from, or "";
/// `found`, how that file was found (the README's "The stream"); and `left`, how many of its entries are not in force.
pub(crate) fn customised(laid: &str, file: &str, found: u64, left: usize) {
    let Some(r) = record() else { return };
    let (Some(laid), Some(file)) = (maybe_digest(r, laid), maybe_digest(r, file)) else { return };
    r.state().tell(Row::Customised { laid, file, found, left: left as u64 });
}

fn maybe_digest(record: &Record, text: &str) -> Option<Digest> {
    if text.is_empty() { Some([0; 32]) } else { digest(text).or_else(|| { record.lose(); None }) }
}

pub(crate) fn research_open(reopen: bool) -> u64 {
    let Some(r) = record() else { return 0 };
    let mut state = r.state();
    if state.out.is_none() { return 0 }
    state.research_openings += 1;
    let opening = state.research_openings;
    state.research_open.push(opening);
    state.tell(Row::ROpen { opening, epoch: u64::from(reopen) });
    opening
}

pub(crate) fn research_close(opening: u64) {
    let Some(r) = record().filter(|_| opening != 0) else { return };
    let mut state = r.state();
    let left: Vec<u64> = state.research_jobs.iter().filter(|(_, &of)| of == opening).map(|(&id, _)| id).collect();
    if !left.is_empty() {
        state.seq += 1;
        state.lost += 1;
        for id in left { state.research_jobs.remove(&id); }
    }
    if let Some(at) = state.research_open.iter().position(|&o| o == opening) {
        state.research_open.remove(at);
        state.tell(Row::RClose { opening });
    }
}

pub(crate) fn research_begin(opening: u64, row: &str, command: Option<&str>) -> u64 {
    let Some(r) = record().filter(|_| opening != 0) else { return 0 };
    let (row, command) = (sha256(row.as_bytes()), command.map(|c| sha256(c.as_bytes())));
    let mut state = r.state();
    if state.out.is_none() { return 0 }
    state.research_begun += 1;
    let id = state.research_begun;
    state.research_jobs.insert(id, opening);
    state.tell(Row::RBegin { opening, id, row, command });
    id
}

pub(crate) fn research_file(opening: u64, id: u64, order: u64, sha: &str, len: u64) {
    let Some(r) = record().filter(|_| opening != 0 && id != 0) else { return };
    let Some(state) = digest(sha) else { return r.lose() };
    r.state().tell(Row::RFile { opening, id, order, state, actions: len });
}

pub(crate) fn research_end(
    opening: u64, id: u64, fate: Fate, research_digest: &str, primary_digest: &str, order: u64, actions: u64,
) {
    let Some(r) = record().filter(|_| opening != 0 && id != 0) else { return };
    let (Some(sd), Some(pd)) = (maybe_digest(r, research_digest), maybe_digest(r, primary_digest)) else { return };
    let mut state = r.state();
    if state.research_jobs.remove(&id).is_some() {
        state.tell(Row::REnd { opening, id, fate, state: sd, last: pd, order, actions });
    }
}

pub(crate) fn research_read(
    opening: u64, id: u64, row: &str, research_digest: &str, primary_digest: &str, look: u64, order: u64, actions: u64,
) {
    let Some(r) = record().filter(|_| opening != 0) else { return };
    let (Some(sd), Some(pd)) = (maybe_digest(r, research_digest), maybe_digest(r, primary_digest)) else { return };
    r.state().tell(Row::RRead { opening, id, row: sha256(row.as_bytes()), state: sd, last: pd, look, order, actions });
}

pub(crate) fn research_refused(opening: u64, row: &str, code: &str) {
    let Some(r) = record() else { return };
    r.state().tell(Row::RRefused { opening, row: sha256(row.as_bytes()), command: sha256(code.as_bytes()) });
}

impl Record {
    fn over(pipe: File, launch: u64) -> Option<Record> {
        let (rows, waiting) = sync_channel(WAITING);
        let writer = std::thread::Builder::new().name("c600-shell-evidence".to_owned());
        let writer = writer.spawn(move || drop(write(&waiting, pipe, launch))).ok()?;
        let (out, works, open) = (Some((rows, writer)), BTreeMap::new(), Vec::new());
        let state = State {
            out, seq: 0, at: 0, lost: 0, openings: 0, begun: [0; 2], works, open,
            research_openings: 0, research_open: Vec::new(), research_begun: 0, research_jobs: BTreeMap::new(),
            press: 0, sought: 0, laid: None, posted: VecDeque::new(), asked: VecDeque::new(), states: VecDeque::new(), shown: Shown::default(),
        };
        Some(Record { launch, hosts: AtomicUsize::new(0), state: Mutex::new(state) })
    }

    /// The producers' own lock: held for a few assignments, and never taken by the writer.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lose(&self) {
        let mut state = self.state();
        state.seq += 1;
        state.lost += 1;
    }

    /// The last row, and the end of the writer. A reader that does not read is given up.
    fn stop(&self) {
        self.stop_by(Instant::now, std::thread::sleep);
    }

    /// [`Record::stop`] by the clock `now` and with the pause `rest`, which a test turns itself.
    fn stop_by(&self, now: impl Fn() -> Instant, rest: impl Fn(Duration)) {
        let mut state = self.state();
        for opening in state.open.clone().into_iter().chain([0]) {
            state.close(opening);
        }
        if !state.research_open.is_empty() || !state.research_jobs.is_empty() {
            state.seq += 1;
            state.lost += 1;
        }
        let Some((rows, writer)) = state.out.take() else { return };
        let row = Row::Stop { lost: state.lost, works: state.begun, research: state.research_begun };
        let mut last = Line { seq: state.seq + 1, at: state.at.max(os::now()), row };
        drop(state);
        let asked = now();
        while let Err(TrySendError::Full(line)) = rows.try_send(last) {
            if now() - asked > PATIENCE[0] {
                break;
            }
            last = line;
            rest(REST);
        }
        drop(rows);
        // The second patience begins with the first cancel, so that a machine that lets this thread rest skips none.
        let mut cancelled: Option<Instant> = None;
        while !writer.is_finished() && cancelled.is_none_or(|since| now() - since < PATIENCE[1]) {
            if now() - asked > PATIENCE[0] {
                os::cancel(&writer);
                cancelled.get_or_insert_with(&now);
            }
            rest(Duration::from_millis(1));
        }
        if writer.is_finished() {
            let _ = writer.join();
        }
    }
}

/// Writes a whole batch in one pipe call so concurrent processes never interleave inside a row.
fn write_whole(pipe: &mut File, bytes: &[u8]) -> io::Result<()> {
    if pipe.write(bytes)? != bytes.len() {
        return Err(io::Error::new(io::ErrorKind::WriteZero, "short pipe write"));
    }
    Ok(())
}

fn push_line(pipe: &mut File, part: &mut String, line: &str) -> io::Result<()> {
    if line.len() + 1 > PART {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "evidence row exceeds pipe buffer"));
    }
    if !part.is_empty() && part.len() + line.len() + 1 > PART {
        write_whole(pipe, part.as_bytes())?;
        part.clear();
    }
    *part += line;
    part.push('\n');
    Ok(())
}

/// The writer's thread: one body a line, and after the last row what the host counted. An error ends it, and with it
/// every later row is lost.
fn write(rows: &Receiver<Line>, mut pipe: File, launch: u64) -> io::Result<()> {
    let mut part = String::new();
    loop {
        let line = match rows.try_recv() {
            Ok(line) => Some(line),
            Err(TryRecvError::Empty) if part.is_empty() => {
                std::thread::sleep(REST);
                continue;
            }
            Err(TryRecvError::Disconnected) if part.is_empty() => return Ok(()),
            Err(_) => None,
        };
        if let Some(line) = &line {
            let body = line.body(launch);
            push_line(&mut pipe, &mut part, &body)?;
            if let Row::Stop { works, research, .. } = line.row {
                let works = if research == 0 {
                    json::object([0, 1].map(|kind| (KINDS[kind], int(works[kind]))))
                } else {
                    json::object([(KINDS[0], int(works[0])), (KINDS[1], int(works[1])), ("research", int(research))])
                };
                let last = text(&hex(&sha256(body.as_bytes())));
                let ends = if (launch >> 32) == 0 {
                    json::object([("last", last), ("rows", int(line.seq)), ("works", works)])
                } else {
                    json::object([("last", last), ("launch", int(launch)), ("rows", int(line.seq)), ("works", works)])
                };
                push_line(&mut pipe, &mut part, &ends.canonical())?;
            }
        }
        if line.is_none() && !part.is_empty() {
            write_whole(&mut pipe, part.as_bytes())?;
            part.clear();
        }
    }
}

/// One host of the launch, the first of which starts the record. Its drop comes after everything else of it: the last
/// one's ends the record.
pub(crate) struct Host(Option<&'static Record>, pub(crate) Option<Box<[u32; 16]>>, u64);

impl Host {
    /// Refuses where a record was asked for and none can be kept: nothing would tell its reader that this host was there.
    pub(crate) fn new() -> Result<Host, crate::Failure> {
        let record = RECORD.get_or_init(start).as_ref();
        Host::over(record.map_err(|()| (crate::M6H_E_HOST, "the record of this program cannot be kept".to_owned()))?.as_ref())
    }

    fn over(record: Option<&'static Record>) -> Result<Host, crate::Failure> {
        if let Some(record) = record {
            if record.state().out.is_none() {
                return Err((crate::M6H_E_HOST, "the record of this program is closed".to_owned()));
            }
            record.hosts.fetch_add(1, Ordering::SeqCst);
        }
        Ok(Host(record, record.map(|_| Box::new(crate::IDENTITY.map(f32::to_bits))), 0))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(record) = self.0.filter(|record| record.hosts.fetch_sub(1, Ordering::SeqCst) == 1) {
            record.stop();
        }
    }
}

/// A piece of work that began, and that ends once.
#[derive(Default)]
#[must_use]
pub(crate) struct Work(Option<(&'static Record, (Kind, u64))>);

impl Work {
    pub(crate) fn is_told(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn id(&self) -> Option<u64> {
        self.0.map(|(_, (_, id))| id)
    }

    pub(crate) fn end(mut self, fate: Fate) {
        self.ended(fate);
    }

    fn ended(&mut self, fate: Fate) {
        if let Some((record, work)) = self.0.take() {
            record.state().end(work, fate);
        }
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.ended(Fate::Unknown);
    }
}

type Layer = CommandLayer<JournalStore>;

/// One entry for the window. A posted ticket can be reported after its worker has already answered.
#[no_mangle]
pub extern "C" fn m6h_evidence(kind: u32, value: u64, other: u64) {
    let Some(record) = record() else { return };
    let mut state = record.state();
    let press = if value == 0 { state.press } else { value };
    let copy = (record.launch >> 32) == 0 && (value >> 32) == record.launch && (value & 0xFFFF_FFFF) > 0;
    let row = match kind {
        1 => {
            state.press = value;
            if value == 0 { return }
            Row::Press(value)
        }
        8 => { state.press = value; return }
        13 => { state.sought = state.press; return }
        17 => { state.laid = Some((value, other)); return }
        // The window showed the piece of the low 20 bits at the place of the next 20, in the views of the bits above. Of a revision
        // whose state nobody knows here there is no row.
        14 => match state.states.iter().rev().find(|(revision, _)| *revision == value) {
            Some(&(_, shown)) => Row::Located {
                piece: other & 0xF_FFFF, views: other >> 40, place: (other >> 20) & 0xF_FFFF, state: shown, press: state.sought,
            },
            None => return,
        },
        15 => Row::Density { press: state.press, was: value, now: other },
        2 => {
            keep(&mut state.posted, (other, value));
            state.asked.iter_mut().filter(|(_, by)| *by == Err(other)).for_each(|(_, by)| *by = Ok(value));
            Row::Posted(other, value)
        }
        3 => Row::Seen(value),
        9 => Row::Named(state.press, value),
        10 => Row::Displayed(value, other),
        11 => Row::Staged(state.press, value, other),
        12 if copy => Row::Copy(value),
        // Its fate is in the low eight bits.
        16 if copy => match ENDS.into_iter().find(|fate| *fate as u64 == other & 0xFF) {
            Some(fate) => Row::Outcome(value, fate, other >> 8),
            None => { state.lost += 1; return }
        },
        4..=7 => Row::Refusal { work: Kind::Dispatch, id: 0, press, reason: sha256(&kind.to_le_bytes()), changed: false },
        _ => { state.lost += 1; return }
    };
    state.tell(row);
}

/// The input of the solver's that the window is at now, or 0 ([`Work::route`]).
pub(crate) fn pressed() -> u64 {
    record().map_or(0, |record| record.state().press)
}

/// The solver's input behind `command`, the run of a script of theirs, or 0 where none is known. What such a run asks the
/// window for is still the act of that input, however many frames later the window does it.
pub(crate) fn behind(command: &str) -> u64 {
    let Some(record) = record() else { return 0 };
    let (state, command) = (record.state(), sha256(command.as_bytes()));
    let by = state.asked.iter().rev().find(|(of, _)| *of == command).and_then(|(_, by)| by.ok());
    by.unwrap_or(0)
}

/// As [`m6h_evidence`], of something that has a name, which goes in as its digest: 1 a help card that opened, by its topic, and 2 the
/// layout that is shown, with `value` 1 if it has the research pane.
///
/// # Safety
/// `name` points to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_evidence_named(kind: u32, value: u64, name: *const u8, len: usize) {
    let Some(record) = record().filter(|_| !name.is_null()) else { return };
    // SAFETY: the caller's.
    let name = sha256(unsafe { std::slice::from_raw_parts(name, len) });
    let mut state = record.state();
    let row = match kind {
        1 => Row::Help { press: state.press, topic: name },
        2 => Row::Layout { layout: name, research: value != 0 },
        _ => { state.lost += 1; return }
    };
    state.tell(row);
}

fn key(s: &c600_display::pick::FrameStamp) -> [u64; 4] {
    [s.device_epoch, s.surface, s.surface_generation, s.sequence]
}

impl Host {
    pub(crate) fn list(&self, row: &crate::results::ResultRow, answer: &Value) {
        let Some(r) = self.0.filter(|_| row.kind == "repair_list") else { return };
        // A job can end without handing over a list. Its terminal fate is already recorded.
        let (Some(base), Some(value)) = (&row.made,&row.value) else { return };
        let stale = answer.get("stale") == Some(&Value::Bool(true));
        let cap = value.get("parameters").and_then(|p| p.get("cap")).and_then(Value::as_i64)
            .and_then(|n| u64::try_from(n).ok());
        let (Some(cap),Some(state)) = (cap,digest(&base.digest)) else { return r.lose() };
        let rows = value.get("rows").unwrap_or(&Value::Null);
        let end = if stale { 1 } else if value.get("status").and_then(Value::as_str) != Some("completed") { 2 } else { 0 };
        let hash = sha256(rows.canonical().as_bytes());
        r.state().tell(Row::List { id: row.job, command: sha256(row.command.as_bytes()), cap, state,
            revision: base.state, protection: base.protection, len: rows.as_array().map_or(0, |a| a.len() as u64), hash, end });
    }

    pub(crate) fn adopted(&self, revision: u64, state: &str) {
        let Some(r) = self.0 else { return };
        let Some(hash) = digest(state) else { return r.lose() };
        let mut state = r.state();
        keep(&mut state.states, (revision, hash));
        state.tell(Row::Adopted(revision, hash));
    }

    /// `past` is the earlier state that a pane of the frame shows, and `stages` is how often the stages of the own view
    /// changed.
    pub(crate) fn drawn(
        &self,
        s: &c600_display::pick::FrameStamp,
        preview: &crate::preview::PreviewDrawing,
        panes: &[crate::Pane],
        past: Option<Earlier>,
        stages: u64,
    ) {
        let Some((r, view)) = self.0.zip(self.1.as_ref()) else { return };
        let live = |p: &crate::Pane| p.flags & c600_render::abi::PANE_PREVIEW == 0;
        let camera = sha256(view.map(u32::to_le_bytes).as_flattened());
        let global = panes.is_empty() || panes.iter().any(|p| live(p) && p.view == crate::VIEW);
        let own = panes.iter().any(|p| live(p) && p.view == crate::OWN);
        let panes = if s.publication_generation == 0 { 0 } else { (global || panes.iter().any(live)) as u64 + 2 * global as u64 };
        let preview = preview.whole(s.sequence).unwrap_or(0);
        let (key, revision) = (key(s), s.engine_revision);
        let stages = if own { stages } else { 0 };
        let picture = Picture { surface: [key[0], key[1], key[2]], counts: [revision, preview, panes], camera, past, stages };
        let mut state = r.state();
        if state.shown.frame(key, picture) {
            state.tell(picture.row(key));
        }
    }

    pub(crate) fn confirmed(&self, s: &c600_display::pick::FrameStamp) {
        let Some(r) = self.0 else { return };
        let (mut state, key) = (r.state(), key(s));
        let standing = state.shown.now.map(|now| now.picture);
        let said = state.shown.delivery(key);
        if let (Confirmed::FrameToo, Some(picture)) = (&said, standing) {
            state.tell(picture.row(key));
        }
        if said != Confirmed::Nothing {
            state.tell(Row::Confirmed(key));
        }
    }

    pub(crate) fn past(&self, s: &c600_display::pick::FrameStamp, state: Earlier) {
        let Some(r) = self.0 else { return };
        let mut record = r.state();
        if record.shown.earlier(key(s), state) {
            record.tell(Row::Past { key: key(s), entry: state.2, state: state.3 });
        }
    }
}

impl Work {
    /// `pressed`: the input that began a row that the window handed over, where that was not just now. `command` is what the
    /// session took the row as.
    pub(crate) fn route(
        &self,
        input: Option<&crate::results::KeyInput>,
        pressed: Option<u64>,
        row: &str,
        args: &Value,
        command: Option<&str>,
    ) {
        let Some((r, (_, id))) = self.0 else { return };
        let number = |k| args.get(k).and_then(Value::as_i64).unwrap_or(0).max(0) as u64;
        let (cap, item) = if row == "jumble.repair.list" {
            (number("cap"), u64::from(args.get("cap").is_some()))
        } else if row == "operation.preview" {
            (0, u64::from(args.get("draft").and_then(|d| d.get("repair")).is_some()))
        } else if row == "target.current.set" {
            (number("piece"), number("destination"))
        } else if args.get("letters").is_none() && (args.get("rotation").is_some() || args.get("letter").is_some()) {
            let item = crate::turns::letters(args).and_then(|v| v.first().copied()).unwrap_or_default().1;
            (number("cap"), item.max(0) as u64)
        } else { (0, 0) };
        let stores = row == "work.layout.set";
        // A prepared change of the customisations goes by the same row, and the window tells nothing of it.
        let arranged = args.get("layout").is_some_and(|layout| layout.get("hand1").is_some());
        let script = command.filter(|_| row.starts_with("tool."));
        let (preview, row) = (number("preview"), sha256(row.as_bytes()));
        let ticket = input.and_then(|key| key.ticket).unwrap_or(0);
        let mut state = r.state();
        let repeat = input.is_some_and(|key| key.repeat);
        let press = if ticket != 0 || repeat { 0 } else { pressed.unwrap_or(state.press) };
        if let Some(command) = script {
            let named = state.posted.iter().rev().find(|(id, _)| *id == ticket).map(|(_, press)| *press);
            let by = if ticket == 0 || repeat { Ok(press) } else { named.ok_or(ticket) };
            keep(&mut state.asked, (sha256(command.as_bytes()), by));
        }
        let laid = if stores { state.laid.take().filter(|_| arranged) } else { None };
        state.tell(Row::Route { id, press, ticket, row, preview, cap, item, laid });
    }

    /// Where the solve stood once this command had paused the running time, or `None` when it did not. The command layer
    /// pauses before anything else that such a command does, in an exit also when the exit is refused then, as an action
    /// of its own ID (`pause_timer`), which changes neither the state nor a history.
    pub(crate) fn paused(&self, layer: &Layer, before: &Position, after: &Position) -> Option<Position> {
        if self.0.is_none() || after.order <= before.order {
            return None;
        }
        pause(layer, before.revision.epoch, before.order)?;
        let mut at = before.clone();
        at.order += 1;
        at.revision.workspace += 1;
        Some(at)
    }

    pub(crate) fn refusal(&self, answer: Result<&Receipt, &LayerError>, before: &Position, after: &Position) {
        let Some((r, (work, id))) = self.0 else { return };
        let error = match answer {
            Err(error) | Ok(Receipt { status: Status::Refused(error) | Status::Failed(error), .. }) => error,
            _ => return,
        };
        let reason = sha256(error.code.as_bytes());
        r.state().tell(Row::Refusal { work, id, press: 0, reason, changed: before != after });
    }
}

/// Whether the command of `receipt` has not ended: it runs, or its job still waits. An `accepted` without a job is the
/// layer's last word on a view row.
pub(crate) fn goes_on(receipt: &Receipt) -> bool {
    match receipt.status {
        Status::Running(_) => true,
        Status::Accepted => receipt.job.is_some(),
        _ => false,
    }
}

/// The ID of the pause that the command layer took by itself at the order `before` in this epoch, if it did (`pause_timer`).
fn pause(layer: &Layer, epoch: u64, before: u64) -> Option<String> {
    let id = format!("pause/{epoch}/{before}/timer");
    layer.outcome(&id, "").map(|_| id)
}

/// The durable actions after `told` that `receipt`, or the `steps` of its rollback, tell of, when the solve stands at
/// the order `after`; `None` when they do not follow on `told`. A receipt that is given again tells nothing new. The
/// pause that the command took first ([`Work::paused`]) has no receipt that the host sees.
fn landed(
    paused: Option<&Position>,
    steps: &[Receipt],
    receipt: &Receipt,
    after: u64,
    told: &mut u64,
) -> Option<Vec<(u64, Digest)>> {
    let mut actions = Vec::new();
    if let Some(at) = paused {
        *told = Some(at.order).filter(|order| *order == *told + 1)?;
        actions.push((at.order, digest(&at.revision.digest)?));
    }
    for step in if steps.is_empty() { std::slice::from_ref(receipt) } else { steps } {
        let (order, state) = match &step.status {
            Status::Committed(commit) => (event_order(&commit.event)?, &commit.post),
            // The receipt of a durable record does not name its action, which is the one that came.
            Status::Completed(done) if done.kind == CompletionKind::Workspace => (after, &done.revision.digest),
            _ => continue,
        };
        if order > *told {
            *told = Some(order).filter(|order| *order == *told + 1)?;
            actions.push((order, digest(state)?));
        }
    }
    Some(actions)
}

fn digest(text: &str) -> Option<Digest> {
    let mut digest = [0; 32];
    (text.len() == 64 && text.is_ascii()).then_some(())?;
    for (byte, at) in digest.iter_mut().zip((0..64).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    Some(digest)
}

/// What a count counted: the definition as `filter.apply` stores it, on which state, and the places that it matches by itself.
fn counted(id: u64, count: &FilterPreview) -> Option<Row> {
    let (matched, selection) = (count.counts().matched, count.selection());
    let places: Vec<_> = selection.members(CountedSet::Matched)?.map(|member| member.position.to_string()).collect();
    Some(Row::Counted {
        id,
        filter: sha256(count.definition().to_payload().canonical().as_bytes()),
        state: digest(selection.state().digest())?,
        pieces: matched.pieces as u64,
        stickers: matched.slots as u64,
        places: sha256(format!("[{}]", places.join(",")).as_bytes()),
    })
}

/// The digest of the first frame of the journal in `folder`, which stands behind the frame's payload.
fn genesis(folder: &Path) -> io::Result<Digest> {
    let (mut journal, mut length, mut digest) = (File::open(folder.join("journal"))?, [0; 4], [0; 32]);
    journal.read_exact(&mut length)?;
    journal.seek(SeekFrom::Start(8 + u64::from(u32::from_le_bytes(length))))?;
    journal.read_exact(&mut digest)?;
    Ok(digest)
}

/// [`genesis`] of the session in `folder` for a row, or "" where no record is kept or the journal does not read.
pub(crate) fn start_of(folder: &Path) -> String {
    active().then(|| genesis(folder).ok()).flatten().map_or(String::new(), |digest| hex(&digest))
}

/// A solve as the record sees it. Work of no solve belongs to the default one, whose opening is 0.
pub(crate) struct Solve {
    record: Option<&'static Record>,
    genesis: Option<Digest>,
    opening: u64,
    /// The order of its last action that has a row.
    told: u64,
}

impl Default for Solve {
    fn default() -> Solve {
        Solve { record: record(), genesis: None, opening: 0, told: 0 }
    }
}

impl Solve {
    pub(crate) fn drafts(&self, services: &crate::services::Services, end: bool) {
        let Some(record) = self.record.filter(|_| self.opening != 0) else { return };
        let mut texts: Vec<_> = services.scripts().into_iter().filter(|s| s.unsaved).map(|s| s.digest).collect();
        texts.sort_unstable();
        let state = sha256(texts.concat().as_bytes());
        record.state().tell(Row::Drafts(self.opening,end,state));
    }

    pub(crate) fn handed(&self, host: &mut Host, order: Option<u64>, revision: u64) {
        let Some(r) = self.record else { return };
        // A retry depicts the last assignment even if the draft or layout advanced.
        if let Some(order) = order { host.2 = order }
        r.state().tell(Row::Assigned(self.opening, host.2, revision));
    }

    pub(crate) fn preview(&self, layer: &Layer, job: Option<u64>) {
        let Some(r) = self.record else { return };
        if let Some(p) = layer.word_preview().filter(|p| Some(p.id) == job && !p.hidden) {
            let (Some(base), Some(draft), Some(literal)) =
                (digest(&p.base), digest(&p.deps.draft), digest(&p.literal)) else { return r.lose() };
            return r.state().tell(Row::Preview { opening:self.opening, id:p.id, order:self.told,
                base, draft, literal, size:p.word.len() as u64 });
        }
        // A run's own preview has a number of its own, and its caller names the run's job.
        let of = |p: &&c600_command::Preview| job.is_some_and(|job| p.id == job
            || matches!(&p.caller, c600_command::Caller::Runtime { run } if *run == format!("job-{job}")));
        let Some(p) = layer.preview().filter(of) else { return };
        let (Some(base), Some(draft), Some(literal)) =
            (digest(&layer.revision().digest), digest(&p.deps.draft), digest(&p.literal)) else { return r.lose() };
        r.state().tell(Row::Preview { opening: self.opening, id: p.id, order: self.told, base, draft, literal,
            size: p.effect.source().len() as u64 });
    }

    /// What the job of the layer found that was `work` of the record, which its end does not say: the count of a filter, and the file
    /// that a check of a log read, with its answer.
    pub(crate) fn found(&self, layer: &Layer, work: &Work, job: Option<u64>, row: &str, receipt: &Receipt) {
        let (Some(record), Some(id), Status::Completed(done)) = (self.record, work.id(), &receipt.status) else { return };
        let row = match row {
            FILTER_PREVIEW_ROW => job.and_then(|job| layer.filter_preview(job)).and_then(|count| counted(id, count)),
            LOG_CHECK_ROW => done.result.as_ref().and_then(|result| layer.document_result(&result.digest)).and_then(|answer| {
                Some(Row::Checked { id, file: digest(answer.get("sha256")?.as_str()?)?, passed: answer.get("passed")? == &Value::Bool(true) })
            }),
            _ => return,
        };
        if let Some(row) = row {
            record.state().tell(row);
        }
    }

    /// The document that the command `id` of the record saved, by the digests of its file's name and of the bytes.
    pub(crate) fn saved(&self, id: Option<u64>, row: &str, answer: &Result<Receipt, LayerError>, document: Option<&Value>) {
        let (Some(record), Some(id)) = (self.record, id) else { return };
        let done = matches!(answer, Ok(Receipt { status: Status::Completed(_), .. }));
        if !done || !matches!(row, DOCUMENT_SAVE_ROW | DOCUMENT_SAVE_AS_ROW) { return }
        let of = |name: &str| document?.get(name)?.as_str();
        if let (Some(name), Some(file)) = (of("file"), of("sha256").and_then(digest)) {
            record.state().tell(Row::Saved { id, name: sha256(name.as_bytes()), file });
        }
    }

    /// The solve in `folder` at the order `told`. The host may still give it back: what is sent to it before it is open
    /// belongs to no opening.
    pub(crate) fn of(folder: &Path, told: u64) -> Solve {
        let record = record();
        Solve { record, genesis: record.and_then(|_| genesis(folder).ok()), opening: 0, told }
    }

    /// The host has the solve, and its journal has the frame of the opening with this epoch.
    pub(crate) fn open(&mut self, epoch: u64) {
        let Some(record) = self.record.filter(|_| self.opening == 0) else { return };
        let Some(genesis) = self.genesis else { return record.lose() };
        let mut state = record.state();
        state.openings += 1;
        self.opening = state.openings;
        state.open.push(self.opening);
        state.tell(Row::Opening { opening: self.opening, genesis, epoch });
    }

    /// [`Solve::open`] as the command layer has just opened the solve. If it was left with its time running, the layer paused
    /// that at once (`interrupt_timer`). No command came with it, so it is told as one of its own, before every other.
    pub(crate) fn opened(&mut self, layer: &Layer) {
        let at = layer.position();
        self.open(at.revision.epoch);
        let Some(id) = at.order.checked_sub(1).and_then(|before| pause(layer, at.revision.epoch, before)) else { return };
        let work = self.dispatch(Some(&id));
        match (work.0, digest(&at.revision.digest)) {
            (Some((record, (work, id))), Some(state)) => {
                record.state().tell(Row::Action { work, id, order: at.order, state });
            }
            _ => self.lose(),
        }
        work.end(Fate::Completed);
    }

    /// Begins the command that is sent with this ID, or that was refused before it got one.
    pub(crate) fn dispatch(&self, command: Option<&str>) -> Work {
        self.begin(Kind::Dispatch, command)
    }

    /// Begins a job that no command of a solve started, with its ID if it has one.
    pub(crate) fn job(command: Option<&str>) -> Work {
        Solve::default().begin(Kind::Job, command)
    }

    fn begin(&self, work: Kind, command: Option<&str>) -> Work {
        let Some(record) = self.record else { return Work::default() };
        let command = command.map(|command| sha256(command.as_bytes()));
        let mut state = record.state();
        if state.out.is_none() {
            return Work::default();
        }
        state.begun[work as usize] += 1;
        let id = state.begun[work as usize];
        state.works.insert((work, id), self.opening);
        state.tell(Row::Begin { work, id, opening: self.opening, command });
        Work(Some((record, (work, id))))
    }

    /// Ends `work` as its receipt says, after its actions; without a receipt it was refused. The solve stands at the
    /// order `after`, and stood at `paused` between them if the command paused the time first. The answer is the job of
    /// a command that goes on.
    pub(crate) fn answer(
        &mut self,
        layer: &Layer,
        work: Work,
        receipt: Option<&Receipt>,
        paused: Option<&Position>,
        after: u64,
    ) -> Work {
        if self.record.is_none() {
            return Work::default();
        }
        // What a command did in actions of their own, which its receipt does not name: a rollback's steps, or the place in the
        // box of a file that was opened or saved under a name.
        let steps = receipt.map(|receipt| layer.rollback_steps(&receipt.command)).unwrap_or_default();
        let boxed = receipt.filter(|_| steps.is_empty()).and_then(|receipt| layer.box_step(&receipt.command));
        let steps: Vec<_> = steps.into_iter().chain(boxed).collect();
        self.ends(paused, &steps, work, receipt, after)
    }

    fn lose(&self) {
        if let Some(record) = self.record {
            record.lose();
        }
    }

    fn ends(
        &mut self,
        paused: Option<&Position>,
        steps: &[Receipt],
        work: Work,
        receipt: Option<&Receipt>,
        after: u64,
    ) -> Work {
        let Some(receipt) = receipt else {
            work.end(Fate::Refused);
            return Work::default();
        };
        let Some(actions) = landed(paused, steps, receipt, after, &mut self.told) else {
            self.lose();
            return Work::default();
        };
        let fate = Fate::of(receipt, !actions.is_empty());
        for (order, state) in actions {
            match work.0 {
                Some((record, (work, id))) if self.opening != 0 => {
                    record.state().tell(Row::Action { work, id, order, state });
                }
                _ => self.lose(),
            }
        }
        work.end(fate);
        if goes_on(receipt) {
            self.begin(Kind::Job, Some(&receipt.command))
        } else {
            Work::default()
        }
    }

    /// Everything that ended is told, and the solve stands at the order `after`. An action that no work owned up to
    /// has no row.
    pub(crate) fn stands(&mut self, after: u64) {
        if let Some(record) = self.record.filter(|_| self.told != after) {
            self.told = after;
            record.lose();
        }
    }
}

impl Drop for Solve {
    fn drop(&mut self) {
        if let Some(record) = self.record.filter(|_| self.opening != 0) {
            record.state().close(self.opening);
        }
    }
}

/// What is sent to a solve while it is made beside its place, each with its answer and the order after it. Its rows
/// wait until the solve stands: before, nobody can say whether a journal will hold them. If it is taken back, they are
/// told as cancelled work of no solve.
#[derive(Default)]
pub(crate) struct Held(RefCell<Vec<(Option<Receipt>, u64)>>);

impl Held {
    /// [`Shell::invoke`].
    pub(crate) fn invoke(
        &self,
        shell: &mut Shell,
        layer: &mut Layer,
        row: &str,
        args: Value,
    ) -> Result<Receipt, LayerError> {
        let answer = shell.invoke(layer, row, args);
        if record().is_some() {
            self.0.borrow_mut().push((answer.as_ref().ok().cloned(), layer.position().order));
        }
        answer
    }

    /// The writes of the solver's things into a practice copy ([`c600_command::things`]), which stands at the order `after`
    /// behind the last of them.
    pub(crate) fn brought(&self, receipts: &[Receipt], after: u64) {
        if record().is_some() {
            let first = after - receipts.len() as u64;
            let told = (first + 1..).zip(receipts).map(|(order, receipt)| (Some(receipt.clone()), order));
            self.0.borrow_mut().extend(told);
        }
    }

    /// The solve stands in `folder` with everything that was sent to it in its first epoch, which is over. It would not
    /// stand if a job there had not completed.
    pub(crate) fn stand(self, folder: &Path) {
        let mut solve = Solve::of(folder, 0);
        solve.open(1);
        for (receipt, after) in self.0.take() {
            let work = solve.dispatch(receipt.as_ref().map(|receipt| &*receipt.command));
            solve.ends(None, &[], work, receipt.as_ref(), after).end(Fate::Completed);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        for (receipt, _) in self.0.take() {
            let refused = receipt.as_ref().is_none_or(|receipt| matches!(receipt.status, Status::Refused(_)));
            let work = Solve::default().dispatch(receipt.as_ref().map(|receipt| &*receipt.command));
            work.end(if refused { Fate::Refused } else { Fate::Cancelled });
        }
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::thread::JoinHandle;

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceCounter(ticks: *mut i64) -> i32;
        fn QueryPerformanceFrequency(ticks: *mut i64) -> i32;
        fn CancelSynchronousIo(thread: *mut c_void) -> i32;
        fn OpenProcess(access: u32, inherit: i32, process: u32) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn DuplicateHandle(
            from: *mut c_void, handle: *mut c_void, to: *mut c_void, made: *mut *mut c_void, access: u32, inherit: i32, how: u32,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetFileType(handle: *mut c_void) -> u32;
    }

    /// Whether `number` is a pipe that this process holds. Nothing else is taken over: rows never go into a file.
    pub(super) fn is_pipe(number: usize) -> bool {
        const FILE_TYPE_PIPE: u32 = 3;
        // SAFETY: the call takes a number, and one that is no handle has no type.
        unsafe { GetFileType(number as *mut c_void) == FILE_TYPE_PIPE }
    }

    /// This process's own handle, which no child of it inherits, to the pipe that the process `parent` holds as `number`.
    pub(super) fn fetched(parent: u32, number: usize) -> Option<usize> {
        const PROCESS_DUP_HANDLE: u32 = 0x40;
        const DUPLICATE_SAME_ACCESS: u32 = 2;
        let mut made = std::ptr::null_mut();
        // SAFETY: the calls take numbers and one place to write; the opened process is closed once.
        let done = unsafe {
            let from = OpenProcess(PROCESS_DUP_HANDLE, 0, parent);
            if from.is_null() {
                return None;
            }
            let done = DuplicateHandle(from, number as *mut c_void, GetCurrentProcess(), &mut made, 0, 0, DUPLICATE_SAME_ACCESS);
            CloseHandle(from);
            if done != 0 && !is_pipe(made as usize) {
                CloseHandle(made);
                return None;
            }
            done
        };
        (done != 0).then_some(made as usize)
    }

    /// The clock that the driver reads as `perf_counter_ns`, whose zero every process shares.
    pub(super) fn now() -> u64 {
        let (mut ticks, mut second) = (0, 1);
        // SAFETY: both write one integer and cannot fail on the systems that this program runs on.
        unsafe {
            QueryPerformanceCounter(&mut ticks);
            QueryPerformanceFrequency(&mut second);
        }
        (i128::from(ticks) * 1_000_000_000 / i128::from(second)) as u64
    }

    /// Ends the write that `writer` waits in, so that no thread of this library outlives it.
    pub(super) fn cancel(writer: &JoinHandle<()>) {
        // SAFETY: the handle is the live thread's own; without a write that waits the call does nothing.
        unsafe { CancelSynchronousIo(writer.as_raw_handle()) };
    }
}

/// No program is started with a record here ([`c600_platform::inherited_pipe`]); the tests of the queue run.
#[cfg(not(windows))]
mod os {
    pub(super) fn now() -> u64 {
        std::time::SystemTime::UNIX_EPOCH.elapsed().map_or(0, |time| time.as_nanos() as u64)
    }

    pub(super) fn cancel(_: &std::thread::JoinHandle<()>) {}

    pub(super) fn fetched(_: u32, _: usize) -> Option<usize> {
        None
    }

    pub(super) fn is_pipe(_: usize) -> bool {
        false
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[test]
fn j5_list_without_a_value_keeps_recording() {
    refusal_bits(|solve| {
        let record = solve.record.unwrap();
        // The fixture owns the pipe and stops it after this call.
        let host = std::mem::ManuallyDrop::new(Host(Some(record), None, 0));
        let mut row = crate::results::ResultRow {
            opening: String::new(), owner: crate::results::M6H_JOB_SESSION, job: 1, command: "c".into(),
            request: String::new(), row: None, kind: "repair_list", digest: String::new(),
            revision: None, state: String::new(), made: None, reads: None, effect: None, value: None,
        };
        let before = record.state().seq;
        host.list(&row, &Value::Null);
        row.made = Some(c600_command::Revision {
            session: "s".into(), epoch: 1, identity: "i".into(), mode: "", head: "e1".into(),
            state: 1, workspace: 0, protection: 0, digest: hex(&[1; 32]),
        });
        host.list(&row, &Value::Null);
        let answer = |cap| json::object([("parameters", json::object([("cap", Value::Int(cap))])),
            ("status", text("completed")), ("rows", Value::Array(vec![]))]);
        row.value = Some(answer(57));
        host.list(&row, &Value::Null);
        assert_eq!(record.state().lost, 0);
        assert_eq!(record.state().seq, before + 1);
        row.value = Some(answer(-1));
        host.list(&row, &Value::Null);
        assert_eq!(record.state().lost, 1, "a malformed completed cap must not wrap");
    });
}

#[cfg(test)]
pub(crate) fn refusal_bits(play: impl FnOnce(Solve)) -> Vec<i64> {
    #[cfg(windows)]
    use std::os::windows::io::OwnedHandle as Owned;
    #[cfg(unix)]
    use std::os::fd::OwnedFd as Owned;
    let (mut reader, writer) = std::io::pipe().unwrap();
    let record = Box::leak(Box::new(Record::over(File::from(Owned::from(writer)), 1).unwrap()));
    let mut solve = Solve { record: Some(record), genesis: Some([0; 32]), opening: 0, told: 0 };
    solve.open(1);
    let drain = std::thread::spawn(move || {
        let mut rows = String::new();
        reader.read_to_string(&mut rows).unwrap();
        rows
    });
    play(solve);
    record.stop();
    let rows = drain.join().unwrap();
    rows.lines().map(|line| json::parse(line.as_bytes()).unwrap())
        .filter(|r| r.get("kind") == Some(&text("refused")) && r.get("work") == Some(&text("job")))
        .map(|r| r.get("actions").unwrap().as_i64().unwrap()).collect()
}

#[cfg(test)]
mod shown {
    use super::{Confirmed::*, Picture, Shown};

    fn picture(revision: u64, past: Option<u64>) -> Picture {
        let past = past.map(|entry| (1, entry, entry, [4; 32]));
        Picture { surface: [1, 1, 1], counts: [revision, 0, 3], camera: [0; 32], past, stages: 0 }
    }

    fn key(frame: u64) -> [u64; 4] {
        [1, 1, 1, frame]
    }

    #[test]
    fn frames_are_told_until_one_is_confirmed() {
        let mut shown = Shown::default();
        assert!((1..=3).all(|n| shown.frame(key(n), picture(7, None))));
        assert!(shown.delivery(key(1)) == Delivery && !shown.frame(key(4), picture(7, None)));
        // The other two are confirmed too, and the one that was left out has no delivery.
        assert_eq!([2, 3, 4, 3].map(|n| shown.delivery(key(n))), [Delivery, Delivery, Nothing, Nothing]);
        // Another picture, and the first one again.
        assert!(shown.frame(key(5), picture(8, None)) && shown.frame(key(6), picture(7, None)));
        // The delivery of another picture does not end the frames of this one.
        assert!(shown.delivery(key(5)) == Delivery && shown.frame(key(7), picture(7, None)));
        assert!(shown.delivery(key(6)) == Delivery && !shown.frame(key(8), picture(7, None)));
        // Another row was told: the picture is told again, and the delivery of a frame of before does not end that.
        shown.now = None;
        assert!(shown.frame(key(9), picture(7, None)));
        assert!(shown.delivery(key(7)) == Delivery && shown.frame(key(10), picture(7, None)));
        assert!(shown.delivery(key(9)) == Delivery && !shown.frame(key(11), picture(7, None)));
    }

    #[test]
    fn a_standing_picture_ends_with_a_confirmed_frame() {
        let mut shown = Shown::default();
        assert!((1..=3).all(|n| shown.frame(key(n), picture(7, None))) && shown.delivery(key(1)) == Delivery);
        assert!((4..=9).all(|n| !shown.frame(key(n), picture(7, None))));
        // The display passed over 2 to 5. The first one after them is told with its confirmation, and no other one.
        assert_eq!([6, 7, 8, 3].map(|n| shown.delivery(key(n))), [FrameToo, Nothing, Nothing, Nothing]);
        // A frame that was left out before another row does not come after it.
        assert!(!shown.frame(key(10), picture(7, None)));
        shown.now = None;
        assert!(shown.frame(key(11), picture(7, None)) && shown.delivery(key(10)) == Nothing);
        assert!(shown.delivery(key(11)) == Delivery);
    }

    #[test]
    fn an_earlier_state_is_told_before_the_frames_end() {
        let mut shown = Shown::default();
        let state = |entry| picture(7, Some(entry)).past.unwrap();
        assert!(shown.frame(key(1), picture(7, Some(4))) && shown.delivery(key(1)) == Delivery);
        assert!(shown.frame(key(2), picture(7, Some(4))) && shown.delivery(key(2)) == Delivery);
        // Its frame has to be confirmed, and one row of it is enough, whatever the camera does then.
        assert!(!shown.earlier(key(3), state(4)) && shown.earlier(key(2), state(4)) && !shown.earlier(key(2), state(4)));
        assert!(!shown.frame(key(3), picture(7, Some(4))));
        assert!(shown.frame(key(4), picture(8, Some(4))) && shown.delivery(key(4)) == Delivery);
        assert!(!shown.frame(key(5), picture(8, Some(4))));
        // Another entry with the same state, and the same one after the pane was away.
        assert!(shown.frame(key(6), picture(8, Some(5))) && shown.delivery(key(6)) == Delivery);
        assert!(shown.frame(key(7), picture(8, Some(5))) && shown.earlier(key(6), state(5)));
        assert!(!shown.frame(key(8), picture(8, Some(5))));
        assert!(shown.frame(key(9), picture(8, None)) && shown.frame(key(10), picture(8, Some(5))));
        assert!(shown.delivery(key(10)) == Delivery && shown.frame(key(11), picture(8, Some(5))));
    }
}
