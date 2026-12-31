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
//! - A stopped stage that comes back by itself: its digest stays stopped until the program ends, and a stop takes the
//!   stages out of the view, which then draws the built-in picture.
//! - Safe mode with a stage of the solver: it refuses the request.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::thread::JoinHandle;

use c600_ir::{ModuleKind, StageKind as IrKind};
use c600_render::abi::{
    Status, VIEW_STAGE_DEVICE_LOST, VIEW_STAGE_NONE, VIEW_STAGE_RAN, VIEW_STAGE_REPEATED, VIEW_STAGE_UNAVAILABLE,
};
use c600_render::api::{CoreAbi, StageKind, StagePoll};
use c600_render_ffi::StageFunctions;

use c600_kernel::json::{self, Value};

use crate::{utf8, with_host, Failure, Pane, ShellHost, M6H_E_CORE, M6H_E_INVALID_ARGUMENT, OWN};

const VERSION: i64 = 1;
/// The checker's limits: those of the renderer's acceptance (RPI.70, tier 1).
const LIMITS: &str = include_str!("../../../acceptance/stages/limits.json");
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

/// A text that somebody asked to see. `source` is the SHA-256 of the text.
#[derive(Clone, Debug)]
struct Request {
    name: String,
    text: String,
    source: String,
}

/// The newest thing to say about a request, or about the stages in the view.
#[derive(Clone, Debug)]
struct Told {
    state: State,
    name: String,
    source: String,
    text: String,
    code: String,
    /// The line and the column in the text, from 1.
    place: Option<(u32, u32)>,
    detail: String,
}

impl Told {
    fn new(state: State, request: &Request, text: String) -> Told {
        let (name, source) = (request.name.clone(), request.source.clone());
        Told { state, name, source, text, code: String::new(), place: None, detail: String::new() }
    }
}

/// A checked stage as shader text. `digest` names the checked definition, which a stop keeps.
#[derive(Clone, Debug)]
struct Ready {
    kind: StageKind,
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
    digest: String,
    handle: u64,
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
    told: Option<Told>,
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
}

/// How many times over a pane of `pixels` may be drawn before its stage is stopped. A view with a far map needs 468,
/// 296 and 227 times its area at 640 x 360, 960 x 600 and 1280 x 720 pixels (WARP, 30 December 2026): about
/// 74 million pixels and 147 a pixel. This allows 1.6 times that; the ceiling holds until the frame-rate gate ran.
fn allowance(pixels: u64) -> u32 {
    let pixels = pixels.max(1);
    (120_000_000 + 240 * pixels).div_ceil(pixels).min(1024) as u32
}

/// The way from a text to shader text: parse, lower, the stage checker under [`LIMITS`], and the generator.
fn prepare(request: &Request) -> Result<Ready, Box<Told>> {
    let refused = |code: &str, place: Option<(u32, u32)>, text: String| {
        Box::new(Told { code: code.to_owned(), place, ..Told::new(State::Refused, request, text) })
    };
    let limits = c600_render::stage::parse_limits(LIMITS.as_bytes()).map_err(|e| refused("", None, e))?;
    let file = c600_syntax::parse(request.text.as_bytes());
    if let Some(d) = file.diagnostics.first() {
        return Err(refused(d.code, d.span.map(|s| (s.line as u32, s.column as u32)), d.message.clone()));
    }
    let lowered = c600_syntax::lower(std::slice::from_ref(&file)).map_err(|e| refused("", None, e.to_string()))?;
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
    c600_display::stage::take_up(&admission).map_err(first)?;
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
    Ok(Ready { kind, digest: generated.digest, hlsl: generated.hlsl })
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
        self.own.told = None;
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
            // A core that lost its device forgot them already, and its answer changes nothing here.
            let _ = core.view_stages_set(OWN.0, 0, 0, 1);
            for held in held.into_iter().flatten() {
                let _ = core.stage_release(held.handle);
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
        let source = c600_digest::sha256_hex(text.as_bytes());
        let mut request = Request { name: name.to_owned(), text: String::new(), source };
        let refusal = if self.overlay.as_ref().is_some_and(|o| o.is_safe_mode()) {
            Some((State::SafeMode, "Safe mode draws nothing of your own.".to_owned()))
        } else if !self.own.bound {
            Some((State::Unavailable, "This program cannot draw your own stages.".to_owned()))
        } else if text.len() > TEXT_MAX {
            Some((State::Refused, format!("{name} is longer than {} KB.", TEXT_MAX >> 10)))
        } else {
            None
        };
        if let Some(job) = &mut self.own.job {
            job.dropped = true;
        }
        self.own.wanted = None;
        if let Some((state, text)) = refusal {
            self.own.told = Some(Told::new(state, &request, text));
            return Ok(());
        }
        request.text = text.to_owned();
        self.own.told = Some(Told::new(State::Checking, &request, format!("{name} is being checked.")));
        self.own.wanted = Some(request);
        self.poll_own();
        Ok(())
    }

    /// Takes the own view's stage of one kind out; the other one stays.
    fn clear_own(&mut self, kind: StageKind) -> Result<(), Failure> {
        let held = match kind {
            StageKind::Vertex => self.own.vertex.take(),
            StageKind::Fragment => self.own.fragment.take(),
        };
        let Some(held) = held else { return Ok(()) };
        if self.own.told.as_ref().is_some_and(|told| told.source == held.request.source) {
            self.own.told = None;
        }
        if self.own.held().next().is_none() {
            self.own.vertex = Some(held);
            self.take_out();
            return Ok(());
        }
        let (vertex, fragment) = self.own.handles();
        let core = &mut self.host.backend.core;
        let set = core.view_stages_set(OWN.0, vertex, fragment, self.own.allowance.max(1));
        let _ = core.stage_release(held.handle);
        set.map_err(|status| (M6H_E_CORE, format!("the renderer core answered {}", status.name())))
    }

    /// Looks at the reports of the frames, then whether the request that runs has ended, and starts the next one.
    pub(crate) fn poll_own(&mut self) {
        self.read_own_reports();
        loop {
            let Some(Job { request, step, dropped }) = self.own.job.take() else {
                let Some(request) = self.own.wanted.take() else { return };
                let asked = request.clone();
                let Ok(check) = Check::start(move || prepare(&asked)) else {
                    let text = format!("{} could not be checked: Windows started no thread for it.", request.name);
                    self.own.told = Some(Told::new(State::Unavailable, &request, text));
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
                        self.own.told = Some(Told::new(State::Refused, &request, text));
                    }
                    Some(Ok(Err(told))) => self.own.told = Some(*told),
                    Some(Ok(Ok(ready))) if self.own.stopped.contains(&ready.digest) => {
                        let text = format!("{} was stopped before. Change it, then check it again.", request.name);
                        let told = Told::new(State::Over, &request, text);
                        self.own.told = Some(Told { code: c600_display::codes::STAGE_QUARANTINED.to_owned(), ..told });
                    }
                    Some(Ok(Ok(ready))) => match self.host.backend.core.stage_begin(ready.kind, &ready.hlsl) {
                        Ok(()) => {
                            let text = format!("{} is being compiled for the graphics card.", request.name);
                            self.own.told = Some(Told::new(State::Compiling, &request, text));
                            self.own.job = Some(Job { request, step: Step::Compile(ready), dropped });
                            return;
                        }
                        Err(status) => self.own.told = Some(self.no_compile(&request, status)),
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
                    Ok(StagePoll::Ended { handle: Some(handle), .. }) => self.put_in(request, ready, handle),
                    Ok(StagePoll::Ended { handle: None, record }) => {
                        self.own.told = Some(not_compiled(&request, &record));
                    }
                    Err(status) => self.own.told = Some(self.no_compile(&request, status)),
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
        let (vertex, fragment) = match (self.own.handles(), ready.kind) {
            ((_, fragment), StageKind::Vertex) => (handle, fragment),
            ((vertex, _), StageKind::Fragment) => (vertex, handle),
        };
        let allowed = self.own_allowance().unwrap_or(1);
        let core = &mut self.host.backend.core;
        if let Err(status) = core.view_stages_set(OWN.0, vertex, fragment, allowed) {
            let _ = core.stage_release(handle);
            let text = format!("{} could not be put into your view, which stays as it was.", request.name);
            self.own.told = Some(Told { detail: status.name().to_owned(), ..Told::new(State::Unavailable, &request, text) });
            return;
        }
        self.own.allowance = allowed;
        self.own.drawn.clear();
        let text = format!("{} is in your view.", request.name);
        self.own.told = Some(Told::new(State::Waiting, &request, text));
        let held = Some(Held { request, digest: ready.digest, handle });
        let old = match ready.kind {
            StageKind::Vertex => std::mem::replace(&mut self.own.vertex, held),
            StageKind::Fragment => std::mem::replace(&mut self.own.fragment, held),
        };
        if let Some(old) = old {
            let _ = self.host.backend.core.stage_release(old.handle);
        }
    }

    /// The allowance for the own view's pane, if it has one.
    fn own_allowance(&self) -> Option<u32> {
        let pane = self.panes.iter().flatten().find(|pane| pane.view == OWN)?;
        Some(allowance(u64::from(pane.width) * u64::from(pane.height)))
    }

    /// Before a frame with these panes: the allowance follows the size of the own view's pane.
    pub(crate) fn before_own_frame(&mut self, live: &[Pane]) {
        if self.own.held().next().is_none() || !live.iter().any(|pane| pane.view == OWN) {
            return;
        }
        let Some(allowed) = self.own_allowance().filter(|&allowed| allowed != self.own.allowance) else { return };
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
            // A frame of an older pair of stages says nothing about these.
            if (row.draw.vertex_stage, row.draw.fragment_stage) != self.own.handles() {
                continue;
            }
            match row.status {
                VIEW_STAGE_NONE | VIEW_STAGE_REPEATED => {}
                VIEW_STAGE_RAN => self.tell_own(State::Shown, "", |names| format!("Your view is drawn by {names}.")),
                VIEW_STAGE_UNAVAILABLE => self.tell_own(State::NoRoom, "", |names| {
                    format!("The graphics card had no room for {names}. This picture is the built-in one.")
                }),
                VIEW_STAGE_DEVICE_LOST => self.stop_own(State::DeviceLost),
                _ => self.stop_own(State::Over),
            }
        }
    }

    /// Says something about the stages in the view, unless a newer request has the word.
    fn tell_own(&mut self, state: State, code: &str, text: impl FnOnce(&str) -> String) {
        if self.own.job.is_some() || self.own.wanted.is_some() {
            return;
        }
        let refused = matches!(self.own.told.as_ref().map(|t| t.state), Some(State::Refused | State::CompileFailed));
        if refused && matches!(state, State::Shown | State::NoRoom) {
            return; // the answer to the newest request stays until the next one
        }
        let names = self.own.held().map(|h| h.request.name.as_str()).collect::<Vec<_>>().join(" and ");
        let Some(held) = self.own.held().last() else { return };
        self.own.told = Some(Told { code: code.to_owned(), ..Told::new(state, &held.request, text(&names)) });
    }

    /// The stages in the view are stopped until the program ends, and the built-in picture is back.
    fn stop_own(&mut self, state: State) {
        self.own.stopped.extend(self.own.held().map(|h| h.digest.clone()).collect::<Vec<_>>());
        let code = if state == State::Over { c600_display::codes::STAGE_WORK_EXCEEDED } else { "" };
        self.tell_own(state, code, |names| match state {
            State::Over => format!("Stopped {names}: too much was drawn for this view. The built-in picture is back."),
            _ => format!("Stopped {names}: the graphics card failed while it drew. The built-in picture is back."),
        });
        self.take_out();
    }

    /// After a recovery of the device: nothing that was compiled for the old one is left.
    pub(crate) fn own_recovered(&mut self) {
        if self.own.held().next().is_some() {
            self.stop_own(State::DeviceLost);
        }
        if let Some(Job { request, dropped, .. }) = self.own.job.take_if(|job| matches!(job.step, Step::Compile(_))) {
            if !dropped {
                let text = format!("The graphics card failed while {} was compiled. Check it again.", request.name);
                self.own.told = Some(Told::new(State::DeviceLost, &request, text));
            }
        }
    }

    fn own_answer(&self) -> String {
        let string = |text: &str| Value::String(text.to_owned());
        let held = |held: &Option<Held>| match held {
            None => Value::Null,
            Some(h) => json::object([("name", string(&h.request.name)), ("source", string(&h.request.source))]),
        };
        let told = self.own.told.as_ref().map_or(Value::Null, |t| {
            let (line, column) = t.place.unwrap_or_default();
            json::object([
                ("state", string(t.state.name())),
                ("name", string(&t.name)),
                ("source", string(&t.source)),
                ("text", string(&t.text)),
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
            ("told", told),
        ])
        .canonical()
    }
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
/// carries the work on, and [`m6h_own_stage`] says how it stands.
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
/// "fragment": likewise, "told": null | {"state", "name", "source", "text", "code", "line", "column", "detail"}}`.
/// `source` is the SHA-256 of the text as it was handed over; `text` is one sentence for a person.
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
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{allowance, Check, Request, State, Told};

    /// The needs measured on WARP on 30 December 2026 fit with room, and no pane gets more than the ceiling.
    #[test]
    fn whoever_lets_go_of_a_check_waits_for_its_thread() {
        for _ in 0..200 {
            let held = std::sync::Arc::new(());
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let mine = held.clone();
            let request = Request { name: String::new(), text: String::new(), source: String::new() };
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
        for (width, height, need) in [(640, 360, 468), (960, 600, 296), (1280, 720, 227)] {
            let allowed = allowance(width * height);
            assert!(allowed * 10 >= need * 13 && allowed <= need * 2, "{width} x {height}: {allowed} for {need}");
        }
        assert_eq!((allowance(0), allowance(100)), (1024, 1024));
    }
}
