//! The solver's own stages in the solver's own view ([`OWN`]; RPI.68 to RPI.83, K2 step 5): a `.6cs` stage, one map of
//! four dimensions into three or one colour, is checked, written as shader text, compiled and put into that view.
//!
//! What must never happen, and what keeps it from happening:
//! - A stage in Global, Local, a preview or a past state: no call here takes a view, and [`OWN`] takes neither a
//!   preview nor a record.
//! - Shader text that is not the checked text's: the text that is compiled is made here from the text that was handed
//!   over, and no call takes shader text.
//! - A check or a compile that holds the window: the check has a thread, the compile one in the core
//!   (`sa2_stage_compile_begin`), and [`ShellHost::poll_own`] only looks whether they ended.
//! - A late result in a view that changed: a newer request, a closed view and a lost device drop what still runs.
//! - A stopped stage that comes back by itself: its digest stays stopped until the program ends (RPI.77), and a stop
//!   takes the stages out of the view, which then draws the built-in picture.
//! - A stop or a refusal without its sentence: what is said of the view and what is said of the newest request stand
//!   side by side ([`OwnStage::view`], [`OwnStage::asked`]), and a stop keeps its place when a stage lands that was asked
//!   for before it.
//! - Safe mode with a stage of the solver: it refuses the request.
//! - A stage of another author without the solver's consent for its text (P7-H2): the request looks at the consents, the check's
//!   thread at their files and at that of the script, and each poll at them again, so that a stage whose consent ended neither
//!   comes into the view nor stays there. Whose a text is says the host's own record, as of every other one: a text that
//!   nobody told it of ([`crate::programs::m6h_program_text`]) is another author's.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::thread::JoinHandle;

use c600_check::StageLimits;
use c600_ir::{ModuleKind, StageKind as IrKind};
use c600_render::abi::{
    Status, VIEW_STAGE_DEVICE_LOST, VIEW_STAGE_NONE, VIEW_STAGE_OVER, VIEW_STAGE_QUARANTINED, VIEW_STAGE_RAN,
    VIEW_STAGE_REPEATED, VIEW_STAGE_UNAVAILABLE,
};
use c600_render::api::{CoreAbi, StageKind, StagePoll};
use c600_render_ffi::StageFunctions;

use c600_display::codes::{STAGE_QUARANTINED, STAGE_WORK_EXCEEDED};
use c600_kernel::json::{self, Value};
use c600_overlay::Came;

use crate::overlay::{self, Lean};
use crate::{utf8, with_host, Failure, Pane, ShellHost, M6H_E_CORE, M6H_E_INVALID_ARGUMENT, OWN};

const VERSION: i64 = 1;
/// The checker's limits for a stage of an own view (RPI.70, RPI.71).
const LIMITS: &str = include_str!("own_stage_limits.json");
/// The longest text of a stage, in bytes.
const TEXT_MAX: usize = 1 << 16;
/// The frames whose reports are waited for; older ones are given up.
const FRAMES: usize = 16;

/// What became of a request or of the stages in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Checking,
    Compiling,
    /// In the view, and no picture with it has ended yet.
    Waiting,
    Shown,
    Refused,
    CompileFailed,
    /// It drew more than the view allows and was stopped.
    Over,
    DeviceLost,
    /// The card had no room for it in the newest picture; it stays in the view.
    NoRoom,
    Unavailable,
    SafeMode,
}

impl State {
    fn is_stop(self) -> bool {
        matches!(self, State::Over | State::DeviceLost | State::Refused | State::Unavailable)
    }

    fn name(self) -> &'static str {
        match self {
            State::Checking => "checking",
            State::Compiling => "compiling",
            State::Waiting => "waiting",
            State::Shown => "shown",
            State::Refused => "refused",
            State::CompileFailed => "compile_failed",
            State::Over => "over",
            State::DeviceLost => "device_lost",
            State::NoRoom => "no_room",
            State::Unavailable => "unavailable",
            State::SafeMode => "safe_mode",
        }
    }
}

/// A text that somebody asked to see, with plain line ends (LG1.3). `source` is the SHA-256 of that text.
#[derive(Clone, Debug)]
struct Request {
    name: String,
    text: String,
    source: String,
    /// The kinds that were cleared since it was asked for.
    barred: Vec<StageKind>,
    /// The text itself where another author wrote it, so that it needs a consent.
    leans: Vec<Lean>,
    /// The stop count when this request was asked, so a stop while it compiles is not hidden when it lands.
    seen_stop: u64,
}

/// The newest thing to say about a request, or about the stages in the view.
#[derive(Clone, Debug)]
struct Told {
    state: State,
    name: String,
    source: String,
    text: String,
    /// What the view draws in the place of what was stopped. It ends the text until another stage draws the view.
    instead: &'static str,
    code: String,
    /// The line and the column in the text, from 1.
    place: Option<(u32, u32)>,
    detail: String,
}

impl Told {
    fn new(state: State, request: &Request, text: String) -> Told {
        let (name, source) = (request.name.clone(), request.source.clone());
        Told { state, name, source, text, instead: "", code: String::new(), place: None, detail: String::new() }
    }
}

/// A checked stage as shader text. `digest` names the checked definition, which a stop keeps.
#[derive(Clone, Debug)]
struct Ready {
    kind: StageKind,
    ops: u64,
    digest: String,
    hlsl: String,
}

enum Step {
    Check(Check),
    Compile(Ready),
}

/// The check of a text on a thread of its own. Whoever lets go of it waits for the thread: none may run on when the
/// program frees this library.
struct Check(Option<JoinHandle<Checked>>);

type Checked = Result<Ready, Box<Told>>;

impl Check {
    fn start(check: impl FnOnce() -> Checked + Send + 'static) -> std::io::Result<Check> {
        std::thread::Builder::new().name("c600-own-stage-check".to_owned()).spawn(check).map(|thread| Check(Some(thread)))
    }

    /// What the check found once its thread has ended; `Err` when it broke off.
    fn take(&mut self) -> Option<std::thread::Result<Checked>> {
        self.0.take_if(|thread| thread.is_finished()).map(JoinHandle::join)
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            let _ = thread.join();
        }
    }
}

/// The one request that is being worked on. `dropped`: its result is thrown away when it ends.
struct Job {
    request: Request,
    step: Step,
    dropped: bool,
}

/// A stage in the view.
#[derive(Clone, Debug)]
struct Held {
    request: Request,
    ops: u64,
    digest: String,
    handle: u64,
}

impl Held {
    /// Whether it is one of a frame's two stages.
    fn of(&self, drew: (u64, u64)) -> bool {
        self.handle == drew.0 || self.handle == drew.1
    }
}

#[derive(Default)]
pub(crate) struct OwnStage {
    bound: bool,
    job: Option<Job>,
    wanted: Option<Request>,
    vertex: Option<Held>,
    fragment: Option<Held>,
    /// The allowance that the core has for the view's stages.
    allowance: u32,
    /// About the newest request, until its stage is in the view or a newer request comes. While `view` tells of a stop, it
    /// is about the stages in the view, too.
    asked: Option<Told>,
    /// About the stages in the view, or about the newest stop: that one stays until a stage lands that was asked for after
    /// it, or until the view has no stage any more and the stop was read.
    view: Option<Told>,
    /// How many stops have happened, and whether the newest stop in `view` has been read by `m6h_own_stage`.
    stops: u64,
    stop_read: bool,
    /// The digests that a stop banned; they outlast the view and the solve.
    stopped: BTreeSet<String>,
    /// The core's frames that drew the view with stages and have not reported yet.
    drawn: VecDeque<u64>,
}

impl OwnStage {
    fn held(&self) -> impl Iterator<Item = &Held> {
        self.vertex.iter().chain(&self.fragment)
    }

    fn handles(&self) -> (u64, u64) {
        let handle = |held: &Option<Held>| held.as_ref().map_or(0, |h| h.handle);
        (handle(&self.vertex), handle(&self.fragment))
    }

    /// The operations of the colour in the view.
    fn colour_ops(&self) -> Option<u64> {
        self.fragment.as_ref().map(|held| held.ops)
    }
}

/// How many times over a pane of `pixels` may be drawn before its stage is stopped, for a colour of `ops` operations.
///
/// What a view draws by RPI.72's count hardly follows the size of its pane, and it grows with the zoom: the built-in map
/// takes 175 million pixels in a pane of 276 x 650 and the examples up to 3.3 billion at 1280 x 720 and eight times the
/// opening zoom (`measure_pane_overdraw` in the editor crate's stage examples, 31 December 2026). So the bound is the
/// work of a frame and not a multiple of the pane: 10^12 operations, which is a fiftieth of a second on the RTX 4080
/// SUPER's paper and far below the two seconds after which Windows takes the card away, and never above 16 billion
/// pixels, which is the same for its pixel units. The count is of whole rectangles before the depth test, so a frame
/// draws a small part of it.
fn allowance(pixels: u64, ops: u64) -> u32 {
    let most = (1_000_000_000_000 / ops.max(1)).min(16_000_000_000);
    (most / pixels.max(1)).clamp(1, u32::MAX.into()) as u32
}

/// The operations that the built-in colour is counted with.
const BUILT_IN_OPS: u64 = 16;

/// The limits of a stage in the solver's own view. The session's compile of an open script has them, too.
pub(crate) fn limits() -> Result<StageLimits, String> {
    c600_render::stage::parse_limits(LIMITS.as_bytes())
}

/// The way from a text to shader text: parse, lower, the stage checker under [`LIMITS`], and the generator.
fn prepare(request: &Request) -> Result<Ready, Box<Told>> {
    let refused = |code: &str, place: Option<(u32, u32)>, text: String| {
        Box::new(Told { code: code.to_owned(), place, ..Told::new(State::Refused, request, text) })
    };
    let limits = limits().map_err(|e| refused("", None, e))?;
    let file = c600_syntax::parse(request.text.as_bytes());
    let place = |s: c600_syntax::Span| (s.line as u32, s.column as u32);
    if let Some(d) = file.diagnostics.first() {
        return Err(refused(d.code, d.span.map(place), d.message.clone()));
    }
    let lowered =
        c600_syntax::lower(std::slice::from_ref(&file)).map_err(|e| refused("", e.span.map(place), e.message))?;
    let modules = &lowered.program.modules;
    let stages: Vec<_> = modules.iter().filter(|m| matches!(m.kind, ModuleKind::Stage(_))).collect();
    let [module] = stages.as_slice() else {
        return Err(refused("", None, "Your own view takes a text with one stage.".to_owned()));
    };
    let name = module.name.clone();
    let admission = c600_check::admit_stage(&lowered.program, &name, "main", &limits)
        .map_err(|e| refused("", None, e.to_string()))?;
    let first = |errors: Vec<c600_display::Error>| {
        let error = errors.into_iter().next();
        let (code, text) = error.map_or((String::new(), String::new()), |e| (e.code.to_string(), e.to_string()));
        refused(&code, None, text)
    };
    let source = lowered.source(&name);
    let found = |d: &c600_check::Diagnostic| {
        let source = source?;
        source.span(&d.function, &d.path).or_else(|| source.declarations.get(&d.function).copied())
    };
    let at = admission.diagnostics.first().and_then(found).map(place);
    c600_display::stage::take_up(&admission).map_err(|errors| {
        let mut told = first(errors);
        told.place = at;
        told
    })?;
    let Some(stage) = &admission.stage else {
        return Err(refused("", None, "The stage was not admitted.".to_owned()));
    };
    if !stage.declaration().arrays.is_empty() {
        return Err(refused("", None, "Your own view cannot fill the tables that this stage asks for.".to_owned()));
    }
    let generated = c600_render::stage::generate(stage).map_err(first)?;
    let kind = match stage.kind() {
        IrKind::Vertex => StageKind::Vertex,
        IrKind::Fragment => StageKind::Fragment,
    };
    Ok(Ready { kind, ops: stage.declaration().ops, digest: generated.digest, hlsl: generated.hlsl })
}

/// The name of the stage that `text` is, or why the own view does not take it; `None` for a text without a stage. It asks
/// for nothing of the program: a stage is a function of a point alone (RPI.68 to RPI.71).
pub(crate) fn stage_in(text: &str) -> Option<Result<String, String>> {
    let lowered = c600_syntax::lower(&[c600_syntax::parse(text.as_bytes())]).ok()?;
    let stage = lowered.program.modules.iter().find(|module| matches!(module.kind, ModuleKind::Stage(_)))?;
    let (source, barred, leans) = (String::new(), Vec::new(), Vec::new());
    let request = Request { name: stage.name.clone(), text: text.to_owned(), source, barred, leans, seen_stop: 0 };
    Some(prepare(&request).map(|_| stage.name.clone()).map_err(|told| told.text))
}

impl ShellHost {
    /// Opens the solver's own view of the live state, with the built-in picture.
    fn open_own(&mut self) -> Result<(), Failure> {
        if self.names_open_view(OWN) {
            return Err((M6H_E_INVALID_ARGUMENT, "your own view is open".to_owned()));
        }
        self.show_beside(OWN)
    }

    /// Closes the own view: its panes, its stages and what still runs for them go.
    pub(crate) fn close_own(&mut self) {
        if !self.names_open_view(OWN) {
            return;
        }
        self.take_out();
        self.own.wanted = None;
        (self.own.asked, self.own.view) = (None, None);
        if let Some(job) = &mut self.own.job {
            job.dropped = true;
        }
        for pane in &mut self.panes {
            if pane.is_some_and(|p| p.view == OWN) {
                *pane = None;
            }
        }
        self.beside.remove(&OWN);
        self.host.close_view(OWN);
    }

    /// Takes the stages out of the view, which draws the built-in picture from the next frame on.
    fn take_out(&mut self) {
        let core = &mut self.host.backend.core;
        let held = [self.own.vertex.take(), self.own.fragment.take()];
        if held.iter().any(Option::is_some) {
            // A core whose device is lost keeps them until it is recovered ([`Self::own_recovered`]), and stops them then.
            let lost = core.view_stages_set(OWN.0, 0, 0, 1) == Err(Status::DEVICE_REMOVED);
            for held in held.into_iter().flatten() {
                let _ = core.stage_release(held.handle);
                if lost {
                    self.own.stopped.insert(held.digest);
                }
            }
        }
        self.own.allowance = 0;
        self.own.drawn.clear();
    }

    /// Asks for `text` in the own view. It replaces the view's stage of the same kind once it is compiled; until then,
    /// and when it is refused, the view keeps what it shows. A newer request drops an older one that still runs.
    fn ask_own(&mut self, name: &str, text: &str) -> Result<(), Failure> {
        if !self.names_open_view(OWN) {
            return Err((M6H_E_INVALID_ARGUMENT, "open your own view first".to_owned()));
        }
        // The editor checks a text with plain line ends, whatever its file has: that text is the one that is drawn.
        let text = text.replace("\r\n", "\n");
        let source = c600_digest::sha256_hex(text.as_bytes());
        let came = self.bench.whose(&source).0;
        let leans = if came == Came::Own { Vec::new() } else { vec![Lean::of(name, &source, &came)] };
        let unagreed = self.bench.permits().refusal(&leans);
        let mut request = Request {
            name: name.to_owned(),
            text: String::new(),
            source,
            barred: Vec::new(),
            leans,
            seen_stop: self.own.stops,
        };
        let refusal = if self.overlay.as_ref().is_some_and(|o| o.is_safe_mode()) {
            Some((State::SafeMode, "Safe mode draws nothing of your own.".to_owned()))
        } else if !self.own.bound {
            Some((State::Unavailable, "This program cannot draw your own stages.".to_owned()))
        } else if text.len() > TEXT_MAX {
            Some((State::Refused, format!("{name} is longer than {} KB.", TEXT_MAX >> 10)))
        } else {
            unagreed.map(|why| (State::Refused, format!("{why}.")))
        };
        if let Some(job) = &mut self.own.job {
            job.dropped = true;
        }
        self.own.wanted = None;
        if let Some((state, text)) = refusal {
            self.own.asked = Some(Told::new(state, &request, text));
            return Ok(());
        }
        request.text = text;
        self.own.asked = Some(Told::new(State::Checking, &request, format!("{name} is being checked.")));
        self.own.wanted = Some(request);
        self.poll_own();
        Ok(())
    }

    /// Ends the request and takes the stages out of the view where the consent for one of them holds no longer. Nothing was
    /// wrong with the stage, so it is drawn again once the solver agrees again.
    fn end_unagreed(&mut self) {
        let permits = self.bench.permits();
        let ended = |request: &Request| Some((request.clone(), permits.refusal(&request.leans)?));
        let asked = self.own.job.as_ref().filter(|job| !job.dropped).map(|job| &job.request);
        if let Some((request, why)) = asked.or(self.own.wanted.as_ref()).and_then(ended) {
            if let Some(job) = &mut self.own.job {
                job.dropped = true;
            }
            self.own.wanted = None;
            self.own.asked = Some(Told::new(State::Refused, &request, format!("{why}.")));
        }
        let ended = self.own.held().find_map(|held| ended(&held.request));
        if let Some((request, why)) = ended {
            self.own.view = Some(Told::new(State::Refused, &request, format!("{why}. The built-in picture is back.")));
            self.take_out();
        }
    }

    /// Takes the own view's stage of one kind out; the other one stays.
    fn clear_own(&mut self, kind: StageKind) -> Result<(), Failure> {
        // What was asked for before does not land in this place any more. Its kind is known only once it is checked.
        for request in self.own.job.iter_mut().map(|job| &mut job.request).chain(&mut self.own.wanted) {
            request.barred.push(kind);
        }
        self.read_own_reports();
        let (old, vertex, fragment) = match (self.own.handles(), kind) {
            ((vertex, fragment), StageKind::Vertex) => (vertex, 0, fragment),
            ((vertex, fragment), StageKind::Fragment) => (fragment, vertex, 0),
        };
        if old == 0 {
            return Ok(());
        }
        if (vertex, fragment) == (0, 0) {
            let lost = self.host.backend.core.view_stages_set(OWN.0, 0, 0, 1) == Err(Status::DEVICE_REMOVED);
            if !lost {
                self.read_own_reports();
                if self.own.held().next().is_none() {
                    return Ok(());
                }
            }
            for held in [self.own.vertex.take(), self.own.fragment.take()].into_iter().flatten() {
                let _ = self.host.backend.core.stage_release(held.handle);
                if lost {
                    self.own.stopped.insert(held.digest);
                }
            }
            self.own.allowance = 0;
            self.own.drawn.clear();
            if self.own.asked.as_ref().is_some_and(|t| matches!(t.state, State::Waiting | State::Shown | State::NoRoom)) {
                self.own.asked = None;
            }
            if !self.own.view.as_ref().is_some_and(|t| t.state.is_stop() && !self.own.stop_read) {
                self.own.view = None;
            }
            return Ok(());
        }
        // Without its colour the view has the allowance of the built-in one.
        let colour = self.own.colour_ops().filter(|_| kind == StageKind::Vertex);
        let allowed = self.own_allowance(colour).unwrap_or(1);
        // The host lets go of the stage only when the core has: until then the view stands as it was.
        match self.host.backend.core.view_stages_set(OWN.0, vertex, fragment, allowed) {
            Ok(()) => {}
            Err(status) if self.says_stopped(status) => {
                self.read_own_reports();
                if self.own.held().next().is_some() {
                    self.stop_own(State::Refused, (0, 0), "");
                }
                return Ok(());
            }
            Err(status) => return Err((M6H_E_CORE, format!("the renderer core answered {}", status.name()))),
        }
        self.own.allowance = allowed;
        let _ = self.host.backend.core.stage_release(old);
        match kind {
            StageKind::Vertex => self.own.vertex = None,
            StageKind::Fragment => self.own.fragment = None,
        }
        self.tell_own(State::Waiting, |name| format!("{name} is in your view."));
        Ok(())
    }

    /// Whether the core refused stages because it stopped one of them before. It looks at its frames when it is asked, so
    /// it can know of a stop that nothing has told here yet.
    fn says_stopped(&self, status: Status) -> bool {
        status == Status::WRONG_STATE && self.host.backend.core.last_error().contains(STAGE_QUARANTINED)
    }

    /// Looks at the reports of the frames, then whether the request that runs has ended, and starts the next one.
    pub(crate) fn poll_own(&mut self) {
        self.read_own_reports();
        self.end_unagreed();
        loop {
            let Some(Job { request, step, dropped }) = self.own.job.take() else {
                let Some(request) = self.own.wanted.take() else { return };
                let asked = request.clone();
                let permits = self.bench.permits();
                let mut file = overlay::file_of(self, &permits, &request.leans);
                let check = move || match permits.on_disk(&asked.leans, file.as_mut()) {
                    Some(why) => Err(Box::new(Told::new(State::Refused, &asked, format!("{why}.")))),
                    None => prepare(&asked),
                };
                let Ok(check) = Check::start(check) else {
                    let text = format!("{} could not be checked: Windows started no thread for it.", request.name);
                    self.own.asked = Some(Told::new(State::Unavailable, &request, text));
                    return;
                };
                self.own.job = Some(Job { request, step: Step::Check(check), dropped: false });
                return;
            };
            match step {
                Step::Check(mut check) => match check.take() {
                    None => {
                        self.own.job = Some(Job { request, step: Step::Check(check), dropped });
                        return;
                    }
                    Some(_) if dropped => {}
                    Some(Err(_)) => {
                        let text = format!("The check of {} broke off.", request.name);
                        self.own.asked = Some(Told::new(State::Refused, &request, text));
                    }
                    Some(Ok(Err(told))) => self.own.asked = Some(*told),
                    Some(Ok(Ok(ready))) if request.barred.contains(&ready.kind) => self.own.asked = None,
                    Some(Ok(Ok(ready))) if self.own.stopped.contains(&ready.digest) => {
                        self.own.asked = Some(stopped_before(&request));
                    }
                    Some(Ok(Ok(ready))) => match self.host.backend.core.stage_begin(ready.kind, &ready.hlsl) {
                        Ok(()) => {
                            let text = format!("{} is being compiled for the graphics card.", request.name);
                            self.own.asked = Some(Told::new(State::Compiling, &request, text));
                            self.own.job = Some(Job { request, step: Step::Compile(ready), dropped });
                            return;
                        }
                        Err(status) => self.own.asked = Some(self.no_compile(&request, status)),
                    },
                },
                Step::Compile(ready) => match self.host.backend.core.stage_poll() {
                    // A lost device answers nothing until it is recovered, which drops the job.
                    Ok(StagePoll::Running) | Err(Status::DEVICE_REMOVED) => {
                        self.own.job = Some(Job { request, step: Step::Compile(ready), dropped });
                        return;
                    }
                    Ok(StagePoll::Ended { handle: Some(handle), .. }) if dropped => {
                        let _ = self.host.backend.core.stage_release(handle);
                    }
                    _ if dropped => {}
                    Ok(StagePoll::Ended { handle: Some(handle), .. }) if request.barred.contains(&ready.kind) => {
                        let _ = self.host.backend.core.stage_release(handle);
                        self.own.asked = None;
                    }
                    Ok(StagePoll::Ended { handle: Some(handle), .. }) => self.put_in(request, ready, handle),
                    Ok(StagePoll::Ended { handle: None, record }) => {
                        self.own.asked = Some(not_compiled(&request, &record));
                    }
                    Err(status) => self.own.asked = Some(self.no_compile(&request, status)),
                },
            }
        }
    }

    fn no_compile(&self, request: &Request, status: Status) -> Told {
        let text = format!("The graphics card took no stage now, so {} was not compiled.", request.name);
        Told { detail: status.name().to_owned(), ..Told::new(State::Unavailable, request, text) }
    }

    /// Puts a compiled stage into the view, in the place of the one of its kind.
    fn put_in(&mut self, request: Request, ready: Ready, handle: u64) {
        let ((vertex, fragment), partner, colour) = match (self.own.handles(), ready.kind) {
            ((_, fragment), StageKind::Vertex) => ((handle, fragment), fragment, self.own.colour_ops()),
            ((vertex, _), StageKind::Fragment) => ((vertex, handle), vertex, Some(ready.ops)),
        };
        let allowed = self.own_allowance(colour).unwrap_or(1);
        if let Err(status) = self.host.backend.core.view_stages_set(OWN.0, vertex, fragment, allowed) {
            let stopped = self.says_stopped(status);
            let _ = self.host.backend.core.stage_release(handle);
            let had = self.own.held().next().is_some();
            self.read_own_reports();
            let told = |text: String| Told {
                detail: status.name().to_owned(),
                ..Told::new(State::Unavailable, &request, text)
            };
            let just_stopped =
                format!("{} did not come into your view, whose stages were just stopped. Check it again.", request.name);
            let stays = format!("{} could not be put into your view, which stays as it was.", request.name);
            self.own.asked = Some(if had && self.own.held().next().is_none() {
                told(just_stopped)
            } else if stopped && partner != 0 {
                // Probe the currently held stages before blaming `ready`: the quarantine may belong to the partner.
                let (cur_v, cur_f) = self.own.handles();
                match self.host.backend.core.view_stages_set(OWN.0, cur_v, cur_f, self.own.allowance.max(1)) {
                    Ok(()) => {
                        self.own.stopped.insert(ready.digest);
                        stopped_before(&request)
                    }
                    Err(s) if self.says_stopped(s) => {
                        self.read_own_reports();
                        if self.own.held().next().is_some() {
                            self.stop_own(State::Refused, (0, 0), "");
                        }
                        told(just_stopped)
                    }
                    Err(_) => told(stays),
                }
            } else if stopped {
                self.own.stopped.insert(ready.digest);
                stopped_before(&request)
            } else {
                told(stays)
            });
            return;
        }
        self.own.allowance = allowed;
        let text = format!("{} is in your view.", request.name);
        let waiting = Some(Told::new(State::Waiting, &request, text));
        let keep_stop = request.seen_stop < self.own.stops && self.own.view.as_ref().is_some_and(|t| t.state.is_stop());
        if let Some(stop) = self.own.view.as_mut().filter(|_| keep_stop) {
            (stop.instead, self.own.asked) = ("", waiting);
        } else {
            (self.own.asked, self.own.view) = (None, waiting);
        }
        let held = Some(Held { request, ops: ready.ops, digest: ready.digest, handle });
        let old = match ready.kind {
            StageKind::Vertex => std::mem::replace(&mut self.own.vertex, held),
            StageKind::Fragment => std::mem::replace(&mut self.own.fragment, held),
        };
        if let Some(old) = old {
            let _ = self.host.backend.core.stage_release(old.handle);
        }
    }

    /// The allowance for the own view's pane, if it has one, with a colour of `ops` operations or, without one, with the
    /// built-in one. The map's operations do not count: it runs once for each vertex, and the allowance is of pixels.
    fn own_allowance(&self, ops: Option<u64>) -> Option<u32> {
        let pane = self.panes.iter().flatten().find(|pane| pane.view == OWN)?;
        Some(allowance(u64::from(pane.width) * u64::from(pane.height), ops.unwrap_or(BUILT_IN_OPS)))
    }

    /// Before a frame with these panes: the allowance follows the size of the own view's pane.
    pub(crate) fn before_own_frame(&mut self, live: &[Pane]) {
        if self.own.held().next().is_none() || !live.iter().any(|pane| pane.view == OWN) {
            return;
        }
        let allowed = self.own_allowance(self.own.colour_ops());
        let Some(allowed) = allowed.filter(|&allowed| allowed != self.own.allowance) else { return };
        let (vertex, fragment) = self.own.handles();
        if self.host.backend.core.view_stages_set(OWN.0, vertex, fragment, allowed).is_ok() {
            self.own.allowance = allowed;
        }
    }

    /// After it: its report is asked for once it has ended.
    pub(crate) fn after_own_frame(&mut self, live: &[Pane]) {
        if self.own.held().next().is_none() || !live.iter().any(|pane| pane.view == OWN) {
            return;
        }
        let Some(frame) = self.host.backend.newest_frame() else { return };
        self.own.drawn.push_back(frame);
        if self.own.drawn.len() > FRAMES {
            self.own.drawn.pop_front();
        }
    }

    fn read_own_reports(&mut self) {
        while let Some(&frame) = self.own.drawn.front() {
            let row = match self.host.backend.core.view_stage_report(frame) {
                Err(Status::UNAVAILABLE) => return,
                row => row,
            };
            self.own.drawn.pop_front();
            let Ok(row) = row else { continue };
            // A frame of an older pair says nothing about the stages of now, but for a stop: that holds for each of its two.
            let drew = (row.draw.vertex_stage, row.draw.fragment_stage);
            let over = row.status == VIEW_STAGE_OVER && self.own.held().any(|h| h.of(drew));
            if drew != self.own.handles() && !over {
                continue;
            }
            match row.status {
                // The own view has one pane at most, so no frame repeats it ([`crate::m6h_set_pane`]).
                VIEW_STAGE_NONE | VIEW_STAGE_REPEATED => {}
                VIEW_STAGE_RAN => self.tell_own(State::Shown, |names| format!("Your view is drawn by {names}.")),
                VIEW_STAGE_UNAVAILABLE => self.tell_own(State::NoRoom, |names| {
                    format!("The graphics card had no room for {names}. This picture is the built-in one.")
                }),
                VIEW_STAGE_DEVICE_LOST => self.stop_own(State::DeviceLost, drew, ""),
                VIEW_STAGE_OVER => {
                    let (drawn, most) = (row.draw.bound, row.draw.allowance);
                    self.stop_own(State::Over, drew, &format!("{drawn} pixels to draw, {most} at most"));
                }
                VIEW_STAGE_QUARANTINED => self.stop_own(State::Refused, (0, 0), ""),
                other => self.stop_own(State::Unavailable, (0, 0), &format!("the renderer core answered {other}")),
            }
        }
    }

    /// Says something about the stages in the view.
    fn tell_own(&mut self, state: State, text: impl FnOnce(&str) -> String) {
        let names = self.own.held().map(|h| h.request.name.as_str()).collect::<Vec<_>>().join(" and ");
        let Some(held) = self.own.held().last() else { return };
        let told = Some(Told::new(state, &held.request, text(&names)));
        if self.own.view.as_ref().is_some_and(|t| t.state.is_stop()) {
            if self.own.asked.as_ref().is_none_or(|t| matches!(t.state, State::Waiting | State::Shown | State::NoRoom)) {
                self.own.asked = told;
            }
        } else {
            self.own.view = told;
        }
    }

    /// The stages of the frame `drew` are stopped until the program ends, and the built-in picture is back. Where no frame
    /// names them, (0, 0), the core knows which one it stopped, and says so when it is asked for again.
    fn stop_own(&mut self, state: State, drew: (u64, u64), detail: &str) {
        let (why, code) = match state {
            State::Over => ("too much to draw for this view", STAGE_WORK_EXCEEDED),
            State::DeviceLost => ("the graphics card failed while it drew", ""),
            State::Refused => ("a stage that was stopped before is not drawn again", STAGE_QUARANTINED),
            _ => ("the graphics card did not draw it", ""),
        };
        let stopped: Vec<Held> = self.own.held().filter(|h| drew == (0, 0) || h.of(drew)).cloned().collect();
        let also: Vec<&str> =
            self.own.held().filter(|h| drew != (0, 0) && !h.of(drew)).map(|h| h.request.name.as_str()).collect();
        let names = stopped.iter().map(|h| h.request.name.as_str()).collect::<Vec<_>>().join(" and ");
        if let Some(last) = stopped.last() {
            let mut text = format!("Stopped {names}: {why}.");
            if !also.is_empty() {
                text += &format!(" {} was taken out too.", also.join(" and "));
            }
            let (instead, code, detail) = ("The built-in picture is back.", code.to_owned(), detail.to_owned());
            self.own.view = Some(Told { instead, code, detail, ..Told::new(state, &last.request, text) });
            self.own.stops += 1;
            self.own.stop_read = false;
            if self.own.asked.as_ref().is_some_and(|t| matches!(t.state, State::Waiting | State::Shown | State::NoRoom)) {
                self.own.asked = None;
            }
        }
        if drew != (0, 0) {
            self.own.stopped.extend(stopped.into_iter().map(|h| h.digest));
        }
        self.take_out();
    }

    /// After a recovery of the device: nothing that was compiled for the old one is left.
    pub(crate) fn own_recovered(&mut self) {
        if self.own.held().next().is_some() {
            self.stop_own(State::DeviceLost, self.own.handles(), "");
        } else if self.own.bound {
            // Those of a view that closed while the device was lost are still the core's.
            let _ = self.host.backend.core.view_stages_set(OWN.0, 0, 0, 1);
        }
        if let Some(Job { request, dropped, .. }) = self.own.job.take_if(|job| matches!(job.step, Step::Compile(_))) {
            if !dropped {
                let text = format!("The graphics card failed while {} was compiled. Check it again.", request.name);
                self.own.asked = Some(Told::new(State::DeviceLost, &request, text));
            }
        }
    }

    fn own_answer(&self) -> String {
        let string = |text: &str| Value::String(text.to_owned());
        let held = |held: &Option<Held>| match held {
            None => Value::Null,
            Some(h) => json::object([("name", string(&h.request.name)), ("source", string(&h.request.source))]),
        };
        let told = |told: &Option<Told>| told.as_ref().map_or(Value::Null, |t| {
            let (line, column) = t.place.unwrap_or_default();
            json::object([
                ("state", string(t.state.name())),
                ("name", string(&t.name)),
                ("source", string(&t.source)),
                ("text", string([&*t.text, t.instead].join(" ").trim_end())),
                ("code", string(&t.code)),
                ("line", Value::Int(line.into())),
                ("column", Value::Int(column.into())),
                ("detail", string(&t.detail)),
            ])
        });
        json::object([
            ("version", Value::Int(VERSION)),
            ("open", Value::Bool(self.names_open_view(OWN))),
            ("vertex", held(&self.own.vertex)),
            ("fragment", held(&self.own.fragment)),
            ("asked", told(&self.own.asked)),
            ("view", told(&self.own.view)),
        ])
        .canonical()
    }
}

/// The answer to a stage that was stopped before (RPI.77).
fn stopped_before(request: &Request) -> Told {
    let text = format!("{} was stopped before. Change it, then check it again.", request.name);
    Told { code: STAGE_QUARANTINED.to_owned(), ..Told::new(State::Refused, request, text) }
}

/// What a compile record without a stage says. The text of the compiler stands in `detail`.
fn not_compiled(request: &Request, record: &str) -> Told {
    let fields = json::parse(record.as_bytes()).ok();
    let field = |name: &str| {
        fields.as_ref().and_then(|v| v.as_object()?.get(name)?.as_str().map(str::to_owned)).unwrap_or_default()
    };
    let (state, text) = match field("status").as_str() {
        "compiler_unavailable" => {
            (State::Unavailable, format!("The shader compiler is not beside this program, so {} cannot run.", request.name))
        }
        _ => (State::CompileFailed, format!("The graphics card's compiler refused {}.", request.name)),
    };
    let told = Told::new(state, request, text);
    Told { code: field("code"), detail: field("error"), ..told }
}

/// Binds the core's stage calls (ABI 12). Without them the own view opens and answers that stages are not available.
///
/// # Safety
///
/// `handle` is live and exclusive; `functions` points to `size` readable bytes of `StageFunctions` of the same core.
#[no_mangle]
pub unsafe extern "C" fn m6h_bind_stages(handle: *mut ShellHost, functions: *const StageFunctions, size: usize) -> i32 {
    // SAFETY: the contract; the table is five pointers, and none of them is null.
    unsafe {
        with_host(handle, |shell| {
            if functions.is_null() || size != size_of::<StageFunctions>() {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid stage function table".to_owned()));
            }
            if ptr::read_unaligned(functions.cast::<[*const c_void; 5]>()).iter().any(|p| p.is_null()) {
                return Err((M6H_E_INVALID_ARGUMENT, "null pointer in stage function table".to_owned()));
            }
            shell.host.backend.core.bind_stages(ptr::read_unaligned(functions));
            shell.own.bound = true;
            Ok(())
        })
    }
}

/// Opens the solver's own view (view 3) of the live state. [`crate::m6h_set_pane`] gives it one pane, and
/// [`crate::m6h_set_view_camera`] turns it. An open one answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_open_own_view(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, ShellHost::open_own) }
}

/// Closes it with its pane and its stages; one that is not open stays closed.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_close_own_view(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.close_own();
            Ok(())
        })
    }
}

/// Asks for the `.6cs` stage `text`, called `name`, in the own view. The call returns at once; [`crate::m6h_pump`]
/// carries the work on, and [`m6h_own_stage`] says how it stands: `refused` too for a text of another author that the solver
/// has not agreed to, or agrees to no longer. How the text came is what [`crate::programs::m6h_program_text`] was told of it
/// before; the sheet and the consent are those of an opened script ([`crate::overlay::m6h_overlay_copies`]).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `name` and `text` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_stage_check(
    handle: *mut ShellHost,
    name: *const u8,
    name_len: usize,
    text: *const u8,
    text_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| shell.ask_own(utf8(name, name_len, "name")?, utf8(text, text_len, "text")?)) }
}

/// Takes the own view's map (`kind` 1) or colour (2) out.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_stage_clear(handle: *mut ShellHost, kind: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| match kind {
            1 => shell.clear_own(StageKind::Vertex),
            2 => shell.clear_own(StageKind::Fragment),
            _ => Err((M6H_E_INVALID_ARGUMENT, "a stage's kind is 1 (map) or 2 (colour)".to_owned())),
        })
    }
}

/// How the own view stands ([`crate::m6h_answer`]): `{"version", "open", "vertex": null | {"name", "source"},
/// "fragment": likewise, "asked": null | {"state", "name", "source", "text", "code", "line", "column", "detail"}, "view":
/// likewise}`: `asked` is about the newest request until its stage is in the view, `view` about the stages in the view or
/// their stop. A stage that was asked for before a stop and lands after it does not take the stop's place: then `asked` is
/// about the stages in the view and `view` still about the stop, until a stage lands that was asked for later.
/// `source` is the SHA-256 of the text that was handed over, with plain line ends; `text` is one sentence for a person.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_stage(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.answer = shell.own_answer();
            if shell.own.view.as_ref().is_some_and(|t| t.state.is_stop()) {
                shell.own.stop_read = true;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{allowance, Check, Request, State, Told, BUILT_IN_OPS};

    /// The needs measured on WARP on 30 December 2026 fit with room, and no pane gets more than the ceiling.
    #[test]
    fn whoever_lets_go_of_a_check_waits_for_its_thread() {
        for _ in 0..200 {
            let held = std::sync::Arc::new(());
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let mine = held.clone();
            let (name, text, source) = Default::default();
            let request = Request { name, text, source, barred: Vec::new(), leans: Vec::new(), seen_stop: 0 };
            let mut check = Check::start(move || {
                let _ = wait.recv();
                let _mine = mine;
                Err(Box::new(Told::new(State::Refused, &request, String::new())))
            })
            .unwrap();
            assert!(check.take().is_none());
            go.send(()).unwrap();
            drop(check);
            assert_eq!(std::sync::Arc::strong_count(&held), 1, "the check's thread runs on");
        }
    }

    #[test]
    fn the_allowance_covers_the_measured_views_and_ends_at_its_ceiling() {
        // Millions of pixels: the most of the built-in map and the examples, at the opening zoom and at eight times it.
        for (width, height, near) in [(276, 650, 600), (320, 480, 580), (640, 360, 908), (960, 600, 2135), (1280, 720, 3287)] {
            for ops in [BUILT_IN_OPS, 256] {
                let allowed = u64::from(allowance(width * height, ops)) * width * height;
                assert!(allowed > near * 1_000_000, "{width} x {height} at {ops} operations: {allowed}");
            }
        }
        // Every triangle over the whole pane, twice: that is stopped in the smallest pane too.
        for (width, height) in [(160, 120), (276, 650), (2560, 1440)] {
            let all = 2 * 6_096_000 * width * height;
            assert!(u64::from(allowance(width * height, BUILT_IN_OPS)) * width * height < all);
        }
        assert_eq!((allowance(0, 0), allowance(u64::MAX, 256)), (u32::MAX, 1));
    }
}
