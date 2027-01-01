//! The solver's own stages in the solver's own view, through the host's C interface over the fake core: what must never
//! happen (`src/own_stage.rs`), one case after the other. Synthetic outcomes, no GPU run.
mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;

use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::{ptr, slice};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_render::abi::{
    Sa2ViewStageFrame, Status, PANE_PREVIEW, VIEW_STAGE_OVER, VIEW_STAGE_RAN, VIEW_STAGE_UNAVAILABLE,
};
use c600_render::api::{CoreAbi, StageKind, StagePoll};
use c600_render::FakeCore;
use c600_render_ffi::StageFunctions;
use c600_shell_host::overlay::m6h_overlay_open;
use c600_shell_host::own_stage::*;
use c600_shell_host::past::m6h_set_pane_record;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

/// A map and a colour of the program's own examples, and a second colour.
const MAP: &str = "01_hopf_rings.6cs";
const COLOUR: &str = "05_cap_shell_colours.6cs";
const OTHER: &str = "04_fourth_contours.6cs";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn example(name: &str) -> String {
    let path = checkout().join("renderer/bridge/editor/src/examples/stages").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

unsafe fn fake<'a>(ctx: *mut c_void) -> &'a mut FakeCore {
    unsafe { &mut (*ctx.cast::<Shim>()).fake }
}

fn code(result: Result<(), Status>) -> i32 {
    result.map_or_else(|status| status.0, |()| 0)
}

unsafe extern "C" fn begin(ctx: *mut c_void, kind: u32, hlsl: *const c_char, size: u32) -> i32 {
    let text = unsafe { std::str::from_utf8(slice::from_raw_parts(hlsl.cast(), size as usize)) }.expect("UTF-8");
    let kind = if kind == 1 { StageKind::Vertex } else { StageKind::Fragment };
    code(unsafe { fake(ctx) }.stage_begin(kind, text))
}

unsafe extern "C" fn poll(ctx: *mut c_void, handle: *mut u64, record: *mut c_char, bytes: u32, size: *mut u32) -> i32 {
    unsafe {
        (*handle, *size) = (0, 0);
        match fake(ctx).stage_poll() {
            Ok(StagePoll::Running) => 0,
            Ok(StagePoll::Ended { handle: made, record: text }) => {
                assert!(text.len() < bytes as usize);
                ptr::copy_nonoverlapping(text.as_ptr(), record.cast(), text.len());
                *record.add(text.len()) = 0;
                *size = text.len() as u32 + 1;
                *handle = made.unwrap_or(0);
                if made.is_some() {
                    0
                } else {
                    Status::INVALID_ARGUMENT.0
                }
            }
            Err(status) => status.0,
        }
    }
}

unsafe extern "C" fn release(ctx: *mut c_void, handle: u64) -> i32 {
    code(unsafe { fake(ctx) }.stage_release(handle))
}

unsafe extern "C" fn set(
    ctx: *mut c_void,
    view: u64,
    vertex: u64,
    fragment: u64,
    overdraw: u32,
    ints: *const u32,
    int_count: u32,
    floats: *const u32,
    float_count: u32,
) -> i32 {
    assert!(ints.is_null() && floats.is_null() && (int_count, float_count) == (0, 0));
    code(unsafe { fake(ctx) }.view_stages_set(view, vertex, fragment, overdraw))
}

unsafe extern "C" fn report(ctx: *mut c_void, frame: u64, out: *mut Sa2ViewStageFrame) -> i32 {
    match unsafe { fake(ctx) }.view_stage_report(frame) {
        Ok(row) => {
            unsafe { out.write(row) };
            0
        }
        Err(status) => status.0,
    }
}

struct Run {
    host: *mut ShellHost,
    shim: *mut Shim,
}

impl Run {
    /// A host with Global and the own view side by side, each in its half of the window.
    fn new() -> Run {
        let run = Run::bare();
        run.ok(unsafe { m6h_open_own_view(run.host) });
        run.panes();
        run
    }

    fn bare() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = checkout().join("assets").to_str().expect("UTF-8").to_owned();
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
        let run = Run { host, shim };
        let table = StageFunctions {
            stage_compile_begin: begin,
            stage_compile_poll: poll,
            stage_release: release,
            view_stages_set: set,
            view_stage_report: report,
        };
        run.ok(unsafe { m6h_bind_stages(host, &table, size_of::<StageFunctions>()) });
        run.fake().complete();
        run.pump();
        run.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        run
    }

    fn panes(&self) {
        let half = SIZE.0 / 2;
        self.ok(unsafe { m6h_set_pane(self.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0) });
        self.ok(unsafe { m6h_set_pane(self.host, 1, OWN.0, half as i32, 0, half, SIZE.1, 0) });
        self.fake().complete();
        self.pump();
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn error(&self) -> String {
        let (mut buffer, mut size) = (vec![0u8; 4096], 0);
        unsafe { m6h_last_error(self.host, buffer.as_mut_ptr(), 4096, &mut size) };
        String::from_utf8_lossy(&buffer[..(size as usize).saturating_sub(1)]).into_owned()
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    fn pump(&self) {
        self.ok(unsafe { m6h_pump(self.host) });
    }

    /// Submits a frame, lets the fake GPU end it, and polls once more.
    fn frame(&self) -> M6hFrame {
        let mut frame = M6hFrame::default();
        self.ok(unsafe { m6h_frame(self.host, &mut frame) });
        self.fake().complete();
        self.pump();
        frame
    }

    fn ask(&self, name: &str, text: &str) {
        self.ok(unsafe { m6h_own_stage_check(self.host, name.as_ptr(), name.len(), text.as_ptr(), text.len()) });
    }

    fn state(&self) -> Value {
        self.ok(unsafe { m6h_own_stage(self.host) });
        let (mut buffer, mut size) = (vec![0u8; 1 << 16], 0);
        self.ok(unsafe { m6h_answer(self.host, buffer.as_mut_ptr(), 1 << 16, &mut size) });
        json::parse(&buffer[..size as usize - 1]).expect("JSON")
    }

    /// What is said of the newest request (`asked`) or of the view (`view`).
    fn of(&self, slot: &str, field: &str) -> String {
        let state = self.state();
        let told = state.as_object().unwrap()[slot].as_object().cloned().unwrap_or_default();
        told.get(field).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
    }

    /// What is said of the newest request while there is something to say, else of the view.
    fn told(&self, field: &str) -> String {
        let slot = if self.state().as_object().unwrap()["asked"].as_object().is_some() { "asked" } else { "view" };
        self.of(slot, field)
    }

    fn held(&self, kind: &str) -> Option<String> {
        let state = self.state();
        Some(state.as_object().unwrap()[kind].as_object()?["name"].as_str().unwrap().to_owned())
    }

    /// Pumps until the check has ended: the state is no longer `checking`.
    fn checked(&self) -> String {
        clock::wait_until("the check of the stage", || {
            self.pump();
            let state = self.told("state");
            if state == "checking" {
                Err(state)
            } else {
                Ok(())
            }
        });
        self.told("state")
    }

    /// Pumps until the request has its answer: it is neither checked nor compiled any more.
    fn answered(&self) -> String {
        clock::wait_until("the answer to the request", || {
            self.pump();
            let state = self.told("state");
            if matches!(state.as_str(), "checking" | "compiling") {
                Err(state)
            } else {
                Ok(state)
            }
        })
    }

    /// Asks for an example and draws a frame with it.
    fn show(&self, name: &str) {
        self.ask(name, &example(name));
        assert_eq!(self.answered(), "waiting", "{}", self.told("text"));
        self.frame();
        assert_eq!(self.told("state"), "shown", "{}", self.told("text"));
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

#[test]
fn a_checked_map_and_colour_reach_the_own_view_and_no_other() {
    let run = Run::new();
    run.show(MAP);
    run.show(COLOUR);
    let set = run.fake().view_stages.expect("stages in a view");
    assert_eq!(set.view, OWN.0);
    assert!(set.vertex != 0 && set.fragment != 0, "a colour took the map out");
    assert_eq!((run.held("vertex").as_deref(), run.held("fragment").as_deref()), (Some(MAP), Some(COLOUR)));
    assert_eq!(run.told("text"), format!("Your view is drawn by {MAP} and {COLOUR}."));
    // The picture in the core is made from the text that is named, and from nothing else.
    assert_eq!(run.told("source"), sha256_hex(example(COLOUR).as_bytes()));
    // The colour alone goes; the map stays, and Global is drawn as before.
    run.ok(unsafe { m6h_own_stage_clear(run.host, 2) });
    let set = run.fake().view_stages.expect("the map");
    assert!(set.vertex != 0 && set.fragment == 0);
    assert_eq!(run.fake().stages.len(), 1, "a released colour is held");
    run.ok(unsafe { m6h_own_stage_clear(run.host, 1) });
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty());
    assert_eq!(unsafe { m6h_own_stage_clear(run.host, 3) }, M6H_E_INVALID_ARGUMENT);
}

#[test]
fn every_example_stage_of_the_program_is_taken() {
    let run = Run::new();
    for (folder, least) in [("stages", 6), ("glsl", 2)] {
        let entries = std::fs::read_dir(checkout().join("renderer/bridge/editor/src/examples").join(folder)).unwrap();
        let mut names: Vec<String> =
            entries.map(|e| format!("../{folder}/{}", e.unwrap().file_name().into_string().unwrap())).collect();
        names.sort();
        assert!(names.len() >= least);
        names.iter().for_each(|name| run.show(name));
    }
}

/// The picture of the fourth direction ships with the program as a text like any other (`src/readings/fourth.rs`). The view
/// says which text it draws, and without it the view has the ordinary picture again.
#[test]
fn the_picture_of_the_fourth_direction_is_taken_and_goes_again() {
    let run = Run::new();
    let text = std::fs::read_to_string(checkout().join("renderer/bridge/host/src/readings/fourth.6cs")).unwrap();
    run.ask("fourth", &text);
    assert_eq!(run.answered(), "waiting", "{}", run.told("text"));
    run.frame();
    assert_eq!((run.told("state"), run.held("vertex").as_deref()), ("shown".to_owned(), Some("fourth")));
    assert_eq!(run.told("source"), sha256_hex(text.replace("\r\n", "\n").as_bytes()));
    let set = run.fake().view_stages.expect("the map");
    assert!(set.view == OWN.0 && set.vertex != 0 && set.fragment == 0);
    run.ok(unsafe { m6h_own_stage_clear(run.host, 1) });
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty());
}

#[test]
fn the_own_view_takes_no_preview_no_record_and_one_pane() {
    let run = Run::new();
    assert_eq!(unsafe { m6h_set_pane_flags(run.host, 1, PANE_PREVIEW) }, M6H_E_INVALID_ARGUMENT);
    let film = "film";
    assert_ne!(unsafe { m6h_set_pane_record(run.host, 1, film.as_ptr(), film.len()) }, M6H_OK);
    run.ok(unsafe { m6h_clear_pane(run.host, 0) });
    assert_eq!(unsafe { m6h_set_pane(run.host, 0, OWN.0, 0, 0, 64, 64, 0) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(unsafe { m6h_open_own_view(run.host) }, M6H_E_INVALID_ARGUMENT, "it opened twice");
}

#[test]
fn a_running_compile_never_holds_the_window_and_the_view_keeps_its_picture() {
    let run = Run::new();
    run.show(COLOUR);
    let before = run.fake().view_stages;
    run.fake().stage_waits = 5;
    run.ask(OTHER, &example(OTHER));
    assert_eq!(run.checked(), "compiling");
    let mut frames = 0;
    while run.told("state") == "compiling" {
        assert_eq!(run.fake().view_stages, before, "the view changed before the compile ended");
        assert_eq!(run.frame().held, 0);
        frames += 1;
    }
    assert!(frames >= 2, "{frames} frames during the compile");
    run.frame();
    assert_eq!((run.told("state").as_str(), run.held("fragment").as_deref()), ("shown", Some(OTHER)));
    assert_eq!(run.fake().stages.len(), 1, "the replaced colour is still held");
}

#[test]
fn a_newer_request_wins_and_the_late_result_leaves_nothing() {
    let run = Run::new();
    run.fake().stage_waits = 3;
    run.ask(MAP, &example(MAP));
    assert_eq!(run.checked(), "compiling");
    run.ask(COLOUR, &example(COLOUR));
    clock::wait_until("the newer stage", || {
        run.frame();
        let state = run.told("state");
        if state == "shown" {
            Ok(())
        } else {
            Err(state)
        }
    });
    assert_eq!((run.held("vertex"), run.held("fragment").as_deref()), (None, Some(COLOUR)));
    assert_eq!(run.fake().stages.len(), 1, "the late stage is still held");
}

#[test]
fn a_check_that_nobody_waits_for_any_more_compiles_nothing() {
    let run = Run::new();
    run.ask(MAP, &example(MAP));
    run.ok(unsafe { m6h_close_own_view(run.host) });
    run.ok(unsafe { m6h_open_own_view(run.host) });
    run.panes();
    run.show(COLOUR);
    let set = run.fake().view_stages.expect("the colour");
    assert_eq!((set.vertex, set.fragment), (0, 1), "the first text was compiled too");
}

#[test]
fn a_view_that_closes_during_a_compile_gets_nothing_and_keeps_nothing() {
    let run = Run::new();
    run.show(COLOUR);
    run.fake().stage_waits = 3;
    run.ask(MAP, &example(MAP));
    assert_eq!(run.checked(), "compiling");
    run.ok(unsafe { m6h_close_own_view(run.host) });
    assert!(run.fake().view_stages.is_none());
    for _ in 0..5 {
        run.frame();
    }
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty(), "a late stage stayed");
    let name = "x";
    let ask = unsafe { m6h_own_stage_check(run.host, name.as_ptr(), 1, name.as_ptr(), 1) };
    assert_eq!(ask, M6H_E_INVALID_ARGUMENT, "a closed view took a stage");
    // Opened again it starts with the built-in picture.
    run.ok(unsafe { m6h_open_own_view(run.host) });
    run.panes();
    run.frame();
    assert_eq!((run.held("vertex"), run.held("fragment"), run.told("state").as_str()), (None, None, ""));
}

#[test]
fn a_stage_that_draws_too_much_is_stopped_for_good_and_the_view_goes_on() {
    let run = Run::new();
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    run.ask(MAP, &example(MAP));
    assert_eq!(run.answered(), "waiting");
    run.frame();
    assert_eq!(run.of("view", "state"), "over");
    assert_eq!(run.of("view", "code"), "EV3:resource_limit.stage_work_exceeded");
    let text = run.of("view", "text");
    assert!(text.contains(MAP) && text.contains("built-in picture"), "{text}");
    assert!(run.of("view", "detail").ends_with("at most"), "the counts belong in the detail");
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty());
    let (first, second) = (run.frame(), run.frame());
    assert!(second.sequence > first.sequence && second.held == 0, "the view stands still after the stop");
    // The same text again, also in a view that was opened anew, compiles nothing.
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    for again in 0..2 {
        run.ask("the same map", &example(MAP));
        assert_eq!(run.answered(), "refused", "round {again}");
        assert_eq!(run.of("asked", "code"), "EV3:input.stage_quarantined");
        assert!(run.fake().stages.is_empty());
        run.ok(unsafe { m6h_close_own_view(run.host) });
        run.ok(unsafe { m6h_open_own_view(run.host) });
        run.panes();
    }
    // Another stage is not affected.
    run.show(COLOUR);
}

#[test]
fn a_stop_is_said_while_a_newer_request_runs_and_stays_beside_its_refusal() {
    let run = Run::new();
    run.show(MAP);
    run.fake().stage_waits = 50;
    run.ask(COLOUR, &example(COLOUR));
    assert_eq!(run.checked(), "compiling");
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    run.frame();
    run.pump();
    assert_eq!((run.of("asked", "state").as_str(), run.of("view", "state").as_str()), ("compiling", "over"));
    run.ask("broken.6cs", "stage");
    assert_eq!(run.answered(), "refused");
    assert_eq!(run.of("asked", "name"), "broken.6cs");
    assert!(run.of("view", "text").contains(MAP), "the refusal hid that {MAP} went");
}

#[test]
fn a_refusal_stays_while_another_stage_is_drawn() {
    let run = Run::new();
    run.show(MAP);
    run.fake().remove_device();
    let mut frame = M6hFrame::default();
    unsafe { m6h_frame(run.host, &mut frame) };
    unsafe { m6h_pump(run.host) };
    run.ok(unsafe { m6h_recover(run.host) });
    run.fake().complete();
    run.pump();
    run.show(COLOUR);
    run.ask(MAP, &example(MAP));
    assert_eq!(run.answered(), "refused");
    for _ in 0..3 {
        run.frame();
        run.pump();
    }
    assert!(run.of("asked", "text").contains(MAP), "the drawn view hid why {MAP} did not come");
    assert_eq!(run.of("view", "text"), format!("Your view is drawn by {COLOUR}."));
}

#[test]
fn a_kind_that_is_cleared_takes_nothing_that_was_asked_for_before() {
    let run = Run::new();
    run.show(COLOUR);
    run.fake().stage_waits = 3;
    run.ask(MAP, &example(MAP));
    run.ok(unsafe { m6h_own_stage_clear(run.host, 1) });
    clock::wait_until("the end of the request", || {
        run.pump();
        let state = run.of("asked", "state");
        if state.is_empty() {
            Ok(())
        } else {
            Err(state)
        }
    });
    assert_eq!((run.held("vertex"), run.held("fragment").as_deref()), (None, Some(COLOUR)));
    assert_eq!(run.fake().stages.len(), 1, "the late stage stays in the core");
    run.show(MAP);
}

#[test]
fn a_picture_without_room_says_so_and_the_next_one_with_room_too() {
    let run = Run::new();
    run.show(COLOUR);
    run.fake().stage_outcome = VIEW_STAGE_UNAVAILABLE;
    run.frame();
    assert_eq!((run.told("state").as_str(), run.held("fragment").as_deref()), ("no_room", Some(COLOUR)));
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    run.frame();
    assert_eq!(run.told("state"), "shown");
}

#[test]
fn a_lost_device_takes_the_stage_and_it_does_not_come_back() {
    let run = Run::new();
    run.show(MAP);
    run.fake().remove_device();
    let mut frame = M6hFrame::default();
    unsafe { m6h_frame(run.host, &mut frame) };
    unsafe { m6h_pump(run.host) };
    run.ok(unsafe { m6h_recover(run.host) });
    run.fake().complete();
    run.pump();
    assert_eq!(run.told("state"), "device_lost", "{}", run.told("text"));
    assert_eq!((run.held("vertex"), run.fake().stages.len()), (None, 0));
    run.frame();
    assert_eq!(run.frame().held, 0, "the views stand still after the recovery");
    run.ask(MAP, &example(MAP));
    assert_eq!(run.answered(), "refused", "the stage that was drawn when the device failed is asked for again");
    assert_eq!(run.of("asked", "code"), "EV3:input.stage_quarantined");
    run.show(COLOUR);
}

#[test]
fn a_device_that_is_lost_during_a_compile_ends_it_with_a_sentence() {
    let run = Run::new();
    run.fake().stage_waits = 50;
    run.ask(MAP, &example(MAP));
    assert_eq!(run.checked(), "compiling");
    run.fake().remove_device();
    unsafe { m6h_pump(run.host) };
    run.ok(unsafe { m6h_recover(run.host) });
    run.fake().stage_waits = 0;
    run.fake().complete();
    run.pump();
    assert_eq!(run.told("state"), "device_lost");
    // It was never drawn, so it may be tried again.
    run.show(MAP);
}

#[test]
fn a_refusal_names_the_place_and_the_view_keeps_its_stage() {
    let run = Run::new();
    run.show(COLOUR);
    let broken = example(MAP).replacen('{', "{ ?", 1);
    run.ask("broken.6cs", &broken);
    assert_eq!(run.answered(), "refused");
    let state = run.state();
    let told = state.as_object().unwrap()["asked"].as_object().unwrap().clone();
    assert!(matches!(told["line"], Value::Int(line) if line > 0), "{told:?}");
    assert!(!run.told("code").is_empty() && !run.told("text").is_empty());
    run.frame();
    assert_eq!(run.told("state"), "refused", "the picture of the older stage hid the answer");
    assert_eq!(run.held("fragment").as_deref(), Some(COLOUR));
    // A mistake in GLSL that only its meaning shows, and one that only the stage checker finds.
    let glsl = |body: &str| format!("edition \"6cs-1\";\nstage fragment s ops 40 overdraw 108 glsl;\n{body}\n");
    for (body, line) in [
        ("vec3 main(vec3 p) {\n  float a = p.x;\n  return p.xy;\n}", 5),
        ("vec3 main(vec3 p) {\n  for (int i = 0; i < 99; ++i) { p.x += p.y; }\n  return p;\n}", 4),
    ] {
        run.ask("glsl.6cs", &glsl(body));
        assert_eq!(run.answered(), "refused");
        let told = run.state().as_object().unwrap()["asked"].as_object().unwrap().clone();
        assert_eq!(told["line"], Value::Int(line), "{told:?}");
    }
    // The card's compiler refuses: its own words stay in the detail.
    run.fake().stage_error = Some("error X1234: \"no\"".to_owned());
    run.ask(MAP, &example(MAP));
    assert_eq!(run.answered(), "compile_failed");
    assert!(run.told("detail").contains("X1234") && !run.told("text").contains("X1234"));
    assert_eq!(run.held("fragment").as_deref(), Some(COLOUR));
    // A program that is no stage.
    run.ask("empty.6cs", "");
    assert_eq!(run.answered(), "refused");
    // The renderer's own test stage asks for tables, which nothing here fills.
    let tables = std::fs::read_to_string(checkout().join("renderer/acceptance/stages/vertex.6cs")).unwrap();
    run.ask("tables.6cs", &tables);
    assert_eq!(run.answered(), "refused");
    assert!(run.told("text").contains("tables"), "{}", run.told("text"));
    run.ask("long.6cs", &" ".repeat(1 << 17));
    assert_eq!(run.told("state"), "refused");
}

#[test]
fn safe_mode_draws_no_stage_of_the_solver() {
    let run = Run::new();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("own-stage-safe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.to_str().unwrap();
    run.ok(unsafe { m6h_overlay_open(run.host, path.as_ptr(), path.len(), 1) });
    run.ask(MAP, &example(MAP));
    for _ in 0..3 {
        run.frame();
    }
    assert_eq!(run.told("state"), "safe_mode");
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty());
}

#[test]
fn a_program_without_the_stage_calls_says_so() {
    let run = Run::bare();
    // A host of its own whose table was never bound.
    let assets = checkout().join("assets").to_str().unwrap().to_owned();
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let mut host = ptr::null_mut();
    assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
    let other = Run { host, shim };
    other.fake().complete();
    other.pump();
    other.ok(unsafe { m6h_open_own_view(host) });
    other.ask(MAP, &example(MAP));
    assert_eq!(other.told("state"), "unavailable");
    assert_eq!(unsafe { m6h_bind_stages(run.host, ptr::null(), size_of::<StageFunctions>()) }, M6H_E_INVALID_ARGUMENT);
}

#[test]
fn the_allowance_follows_the_size_of_the_pane() {
    let run = Run::new();
    run.show(MAP);
    let wide = run.fake().view_stages.unwrap().overdraw;
    run.ok(unsafe { m6h_set_pane(run.host, 1, OWN.0, SIZE.0 as i32 / 2, 0, SIZE.0 / 4, SIZE.1 / 2, 0) });
    run.frame();
    let small = run.fake().view_stages.unwrap().overdraw;
    assert!(small > wide, "{wide} then {small}");
    assert_eq!(run.told("state"), "shown", "a changed size lost the stage");
}

#[test]
fn the_view_follows_the_solve_and_ends_with_it() {
    let run = Run::new();
    run.show(COLOUR);
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().unwrap().to_owned();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("own-stage-solve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let folder = folder.to_str().unwrap().to_owned();
    run.ok(unsafe {
        m6h_open_session(
            run.host,
            0,
            folder.as_ptr(),
            folder.len(),
            menu.as_ptr(),
            menu.len(),
            ptr::null(),
            0,
            ptr::null_mut(),
        )
    });
    run.fake().complete();
    run.pump();
    let frame = run.frame();
    assert_eq!((frame.held, frame.panes), (0, 2), "the own view did not reach the solve's state");
    let mut pass = 0;
    run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
    assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty(), "a stage outlived its solve");
    assert_eq!(run.state().as_object().unwrap()["open"], Value::Bool(false));
}

/// The answers that the window's own tests read (tools/looklab/tests/K2OwnStageTests.cs), as this host gives them. With
/// `M600_RECORD=1` they are written anew.
#[test]
fn the_windows_tests_read_the_answers_of_this_host() {
    let run = Run::new();
    let mut rows = vec![("built_in", run.state())];
    run.show(MAP);
    run.show(COLOUR);
    rows.push(("shown", run.state()));
    run.fake().stage_waits = 9;
    run.ask(OTHER, &example(OTHER));
    assert_eq!(run.checked(), "compiling");
    rows.push(("compiling", run.state()));
    run.fake().stage_waits = 0;
    assert_eq!(run.answered(), "waiting");
    run.ask("broken.6cs", &example(MAP).replacen('{', "{ ?", 1));
    assert_eq!(run.answered(), "refused");
    rows.push(("refused", run.state()));
    run.fake().stage_error = Some("error X1234: \"no\"".to_owned());
    run.ask(MAP, &example(MAP).replacen("0.", "0.0", 1));
    assert_eq!(run.answered(), "compile_failed", "{}", run.told("text"));
    rows.push(("compile_failed", run.state()));
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    run.frame();
    assert_eq!((run.of("asked", "state").as_str(), run.of("view", "state").as_str()), ("compile_failed", "over"));
    rows.push(("over", run.state()));
    let rows = rows.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
    let made = Value::Object(rows).canonical() + "\n";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/own-stage-answers.json");
    if std::env::var_os("M600_RECORD").is_some() {
        std::fs::write(&path, &made).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert_eq!(made, kept, "record {} anew with M600_RECORD=1", path.display());
}

/// A file with Windows line ends is the same stage as with plain ones, as the editor reads it: it is drawn, it has the
/// digest that the editor shows (LG1.3), and a mistake in it has its place.
#[test]
fn a_stage_with_windows_line_ends_is_the_stage_that_the_editor_checked() {
    let run = Run::new();
    let glsl = std::fs::read_to_string(checkout().join("renderer/bridge/editor/src/examples/glsl/01_angle_ball.6cs"));
    for plain in [example(MAP), glsl.unwrap()].map(|text| text.replace("\r\n", "\n")) {
        let windows = plain.replace('\n', "\r\n");
        assert_ne!(plain, windows);
        run.ask("windows.6cs", &windows);
        assert_eq!(run.answered(), "waiting", "{}", run.told("text"));
        assert_eq!(run.of("view", "source"), sha256_hex(plain.as_bytes()));
        let drawn = run.fake().stages.values().cloned().collect::<Vec<_>>();
        run.ask("plain.6cs", &plain);
        assert_eq!(run.answered(), "waiting");
        assert_eq!(run.fake().stages.values().cloned().collect::<Vec<_>>(), drawn, "two shader texts of one stage");
    }
    let places = [example(MAP).replacen('{', "{ ?", 1), example(MAP).replacen('{', "{ ?", 1).replace('\n', "\r\n")]
        .map(|text| {
            run.ask("broken.6cs", &text);
            assert_eq!(run.answered(), "refused");
            let told = run.state().as_object().unwrap()["asked"].as_object().unwrap().clone();
            (told["line"].clone(), told["column"].clone(), told["text"].clone())
        });
    assert_eq!(places[0], places[1]);
    assert!(matches!(places[0].0, Value::Int(line) if line > 1));
}

/// A core that stopped the stages by itself says so of a frame: that is a stop with its own reason, and no picture that
/// took too much (RPI.77).
#[test]
fn a_frame_of_stages_that_were_stopped_before_says_so() {
    let run = Run::new();
    run.show(MAP);
    let digests: Vec<String> = run.fake().stages.values().map(|(_, digest)| digest.clone()).collect();
    run.fake().stopped_stages.extend(digests);
    run.frame();
    assert_eq!(run.of("view", "code"), "EV3:input.stage_quarantined");
    let (text, detail) = (run.of("view", "text"), run.of("view", "detail"));
    assert!(text.contains(MAP) && text.contains("built-in picture") && !text.contains("too much"), "{text}");
    assert!(!detail.contains("pixels to draw"), "{detail}");
    assert!(run.held("vertex").is_none() && run.fake().view_stages.is_none());
}

/// The core stops a stage that the host let go of before it knew: with a frame over its allowance whose report nobody
/// read, and with a device that was lost and recovered after the view had closed. Whoever asks for it again reads that it
/// was stopped, with the code (RPI.77), and another stage is drawn.
#[test]
fn a_stage_that_was_stopped_after_its_view_closed_is_refused_as_stopped() {
    for lost in [false, true] {
        let run = Run::new();
        run.show(MAP);
        if lost {
            run.fake().remove_device();
        } else {
            run.fake().stage_outcome = VIEW_STAGE_OVER;
        }
        let mut frame = M6hFrame::default();
        unsafe { m6h_frame(run.host, &mut frame) };
        run.ok(unsafe { m6h_close_own_view(run.host) });
        if lost {
            unsafe { m6h_pump(run.host) };
            run.ok(unsafe { m6h_recover(run.host) });
        }
        run.fake().stage_outcome = VIEW_STAGE_RAN;
        run.fake().complete();
        run.pump();
        assert!(run.fake().view_stages.is_none(), "the core keeps the stages of a closed view, lost: {lost}");
        run.ok(unsafe { m6h_open_own_view(run.host) });
        run.panes();
        run.ask(MAP, &example(MAP));
        assert_eq!(run.answered(), "refused", "lost: {lost}: {}", run.told("text"));
        assert_eq!(run.of("asked", "code"), "EV3:input.stage_quarantined", "lost: {lost}");
        assert!(run.of("asked", "text").contains("stopped before"), "{}", run.of("asked", "text"));
        assert!(run.fake().stages.is_empty(), "a refused stage stays in the core");
        run.show(COLOUR);
    }
}

/// One of two stages is taken out, or another one comes, while the core has stopped both and the host has not read it yet:
/// the stop is told, and nothing of the view stands in the host that the core does not draw.
#[test]
fn a_change_of_the_stages_after_an_unread_stop_tells_the_stop() {
    for clears in [true, false] {
        let run = Run::new();
        run.show(MAP);
        run.show(COLOUR);
        run.fake().stage_waits = 1;
        if !clears {
            run.ask(OTHER, &example(OTHER));
            assert_eq!(run.checked(), "compiling");
        }
        run.fake().stage_outcome = VIEW_STAGE_OVER;
        let mut frame = M6hFrame::default();
        run.ok(unsafe { m6h_frame(run.host, &mut frame) });
        (run.fake().stage_outcome, run.fake().ends_at_set) = (VIEW_STAGE_RAN, true);
        if clears {
            run.ok(unsafe { m6h_own_stage_clear(run.host, 2) });
        } else {
            run.pump();
        }
        run.fake().complete();
        run.pump();
        assert_eq!(
            run.of("view", "code"),
            "EV3:resource_limit.stage_work_exceeded",
            "clears: {clears}: {}",
            run.of("view", "text")
        );
        assert_eq!((run.held("vertex"), run.held("fragment")), (None, None), "clears: {clears}");
        assert!(run.fake().view_stages.is_none() && run.fake().stages.is_empty(), "clears: {clears}");
        if !clears {
            assert_eq!(run.of("asked", "name"), OTHER, "nothing says what became of the newer stage");
            assert!(!run.of("asked", "text").contains("stays as it was"), "{}", run.of("asked", "text"));
        }
        run.show(OTHER);
    }
}

/// A colour that is taken out leaves the map, and the view goes on to say that the map draws it.
#[test]
fn a_stage_that_stays_is_still_named_when_the_other_one_goes() {
    let run = Run::new();
    run.show(MAP);
    run.show(COLOUR);
    run.ok(unsafe { m6h_own_stage_clear(run.host, 2) });
    assert_eq!(run.held("vertex").as_deref(), Some(MAP));
    let text = run.of("view", "text");
    assert!(text.contains(MAP) && !text.contains(COLOUR), "`{text}`");
    run.frame();
    assert_eq!(run.of("view", "text"), format!("Your view is drawn by {MAP}."));
}

/// What must never happen (point 1): a quarantine on a held partner stage that drew an over-limit frame must never ban
/// a new stage that never drew.
#[test]
fn a_stop_on_a_held_partner_never_bans_the_stage_coming_in() {
    let run = Run::new();
    run.show(MAP);
    run.fake().stage_waits = 1;
    run.ask(COLOUR, &example(COLOUR));
    assert_eq!(run.checked(), "compiling");
    // Frame with MAP runs over and quarantines MAP in the core while its report is still pending.
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    let mut frame = M6hFrame::default();
    run.ok(unsafe { m6h_frame(run.host, &mut frame) });
    // COLOUR finishes compiling and tries to attach beside MAP before the frame report completes.
    run.pump();
    run.pump();
    // Now the frame finishes and MAP is stopped; COLOUR never drew, so it must still be accepted.
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    run.fake().complete();
    run.pump();
    run.show(COLOUR);
    // MAP drew the over-limit frame, so MAP stays banned (RPI.77).
    run.ask(MAP, &example(MAP));
    assert_eq!(run.answered(), "refused");
    assert_eq!(run.of("asked", "code"), "EV3:input.stage_quarantined");
}

/// What must never happen (point 2): when one stage is stopped and its partner is taken out with it, the view's stop
/// sentence must never omit that partner's name, and must never ban the partner that did not draw the stopped frame.
#[test]
fn a_stop_names_the_partner_stage_taken_out_with_it() {
    let run = Run::new();
    run.show(MAP);
    // Frame 1 draws MAP alone and will report VIEW_STAGE_OVER when the GPU finishes it.
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    let mut frame = M6hFrame::default();
    run.ok(unsafe { m6h_frame(run.host, &mut frame) });
    // While frame 1 is still in flight on the GPU, COLOUR attaches beside MAP.
    run.fake().stopped_stages.clear();
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    run.ask(COLOUR, &example(COLOUR));
    assert_eq!(run.answered(), "waiting", "{}", run.told("text"));
    assert_eq!((run.held("vertex").as_deref(), run.held("fragment").as_deref()), (Some(MAP), Some(COLOUR)));
    // Frame 1 finishes: MAP is stopped and COLOUR is taken out with it.
    run.fake().complete();
    run.pump();
    assert_eq!(run.of("view", "state"), "over");
    assert_eq!((run.held("vertex"), run.held("fragment")), (None, None));
    let text = run.of("view", "text");
    assert!(text.contains(MAP) && text.contains(COLOUR), "partner missing from stop sentence: `{text}`");
    // COLOUR was not in the stopped frame, so it is not banned.
    run.show(COLOUR);
}

/// What must never happen (point 3): when stage A is stopped while stage B compiles, landing or drawing stage B must
/// never erase stage A's stop sentence before the solver can read it.
#[test]
fn a_stop_while_another_stage_compiles_stays_readable_after_it_lands() {
    let run = Run::new();
    run.show(MAP);
    run.fake().stage_waits = 3;
    run.ask(COLOUR, &example(COLOUR));
    assert_eq!(run.checked(), "compiling");
    // Stage A stops while stage B is compiling.
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    run.frame();
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    // Stage B finishes compiling and lands in the view.
    clock::wait_until("stage B lands", || {
        run.pump();
        if run.held("fragment").as_deref() == Some(COLOUR) {
            Ok(())
        } else {
            Err(run.told("state"))
        }
    });
    assert_eq!(run.of("view", "state"), "over", "stage A's stop was erased when B landed: {}", run.of("view", "text"));
    assert_eq!(run.of("view", "code"), "EV3:resource_limit.stage_work_exceeded");
    assert!(run.of("view", "text").contains(MAP), "{}", run.of("view", "text"));
    // What draws the view now is stage B and not the built-in picture.
    assert_eq!(run.of("view", "text"), format!("Stopped {MAP}: too much to draw for this view."));
    assert_eq!(run.of("asked", "state"), "waiting");
    assert!(run.of("asked", "text").contains(COLOUR), "{}", run.of("asked", "text"));
    // Drawing stage B still keeps stage A's stop readable.
    run.frame();
    assert_eq!(run.of("view", "state"), "over", "stage A's stop was erased when B drew: {}", run.of("view", "text"));
    assert_eq!(run.of("asked", "state"), "shown");
    assert!(run.of("asked", "text").contains(COLOUR), "{}", run.of("asked", "text"));
    // A new stage asked after the stop replaces the view entry normally.
    run.show(OTHER);
    assert_eq!(run.of("view", "state"), "shown");
    assert!(run.of("view", "text").contains(OTHER), "{}", run.of("view", "text"));
}

/// What must never happen (point 4): taking a stage out while a stop is unread (still in the core or unread in the
/// view) must never silently discard the stop sentence.
#[test]
fn clearing_a_stage_while_a_stop_is_unread_keeps_the_stop_sentence() {
    for ends_at_set in [false, true] {
        let run = Run::new();
        run.show(MAP);
        run.fake().stage_outcome = VIEW_STAGE_OVER;
        let mut frame = M6hFrame::default();
        run.ok(unsafe { m6h_frame(run.host, &mut frame) });
        if ends_at_set {
            run.fake().ends_at_set = true;
        } else {
            run.fake().complete();
        }
        run.ok(unsafe { m6h_own_stage_clear(run.host, 1) });
        assert_eq!(
            run.of("view", "state"),
            "over",
            "ends_at_set={ends_at_set}: unread stop lost on clear: `{}`",
            run.of("view", "text")
        );
        assert_eq!(run.of("view", "code"), "EV3:resource_limit.stage_work_exceeded");
        assert!(run.of("view", "text").contains(MAP), "{}", run.of("view", "text"));
        assert!(run.held("vertex").is_none() && run.fake().stages.is_empty());
    }
    // Also when a stop happened while B compiled, B landed, and B is cleared before the solver reads the stop.
    let run = Run::new();
    run.show(MAP);
    run.fake().stage_waits = 3;
    run.ask(COLOUR, &example(COLOUR));
    assert_eq!(run.checked(), "compiling");
    run.fake().stage_outcome = VIEW_STAGE_OVER;
    let mut frame = M6hFrame::default();
    run.ok(unsafe { m6h_frame(run.host, &mut frame) });
    run.fake().complete();
    run.pump();
    run.fake().stage_outcome = VIEW_STAGE_RAN;
    for _ in 0..4 {
        run.pump();
    }
    run.ok(unsafe { m6h_own_stage_clear(run.host, 2) });
    assert_eq!(run.of("view", "state"), "over", "unread stop lost when clearing partner: `{}`", run.of("view", "text"));
    assert!(run.of("view", "text").contains(MAP), "{}", run.of("view", "text"));
}

/// What must never happen: a map's operations take from what the view may draw. A map runs once for each vertex, and the
/// allowance is of pixels, so it follows the colour alone; counted with the map, a zoom would stop examples of the program.
#[test]
fn the_allowance_counts_the_operations_of_the_colour_alone() {
    let run = Run::new();
    let allowed = || run.fake().view_stages.unwrap().overdraw;
    run.show(MAP);
    let map = allowed();
    run.show("02_cap_shells.6cs");
    assert_eq!(allowed(), map, "another map has another allowance");
    run.show(COLOUR);
    let both = allowed();
    assert!(both < map, "the colour of {COLOUR} costs more than the built-in one: {map} then {both}");
    run.ok(unsafe { m6h_own_stage_clear(run.host, 1) });
    assert_eq!(allowed(), both, "the map counted");
    // Without the colour the built-in one draws again, and the view has the allowance of that at once.
    run.show(MAP);
    run.ok(unsafe { m6h_own_stage_clear(run.host, 2) });
    assert_eq!(allowed(), map, "the colour that went still counts");
}
