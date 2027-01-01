//! What the record of a unit tells of the solver's own stages: a stage that comes into the own view, or goes out of it,
//! makes another picture of the same solve, and a capture belongs to the last frame that was told. Synthetic, over the
//! fake core, no GPU run.
#![cfg(windows)]

mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;

use std::ffi::{c_char, c_void};
use std::io::Read;
use std::mem::size_of;
use std::os::windows::io::{AsHandle, IntoRawHandle};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{ptr, slice};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_render::abi::{Sa2ViewStageFrame, Status};
use c600_render::api::{CoreAbi, StageKind, StagePoll};
use c600_render::FakeCore;
use c600_render_ffi::StageFunctions;
use c600_shell_host::own_stage::*;
use c600_shell_host::programs::m6h_program_text;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CHILD: &str = "M600_OWN_STAGE_RECORD_CHILD";
const COLOUR: &str = include_str!("../../editor/src/examples/stages/05_cap_shell_colours.6cs");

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

unsafe extern "C" fn poll(ctx: *mut c_void, handle: *mut u64, record: *mut c_char, _: u32, size: *mut u32) -> i32 {
    unsafe { (*handle, *size) = (0, 0) };
    if let Ok(StagePoll::Ended { handle: made, record: text }) = unsafe { fake(ctx) }.stage_poll() {
        unsafe {
            ptr::copy_nonoverlapping(text.as_ptr(), record.cast(), text.len());
            *record.add(text.len()) = 0;
            (*handle, *size) = (made.expect("the colour compiles"), text.len() as u32 + 1);
        }
    }
    0
}

unsafe extern "C" fn release(ctx: *mut c_void, handle: u64) -> i32 {
    code(unsafe { fake(ctx) }.stage_release(handle))
}

unsafe extern "C" fn set(
    ctx: *mut c_void, view: u64, vertex: u64, fragment: u64, overdraw: u32,
    _: *const u32, _: u32, _: *const u32, _: u32,
) -> i32 {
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

/// The unit's program: Global and the own view side by side. A help card with the topic `name` stands in the record before
/// the frames of each part.
fn play() {
    let pipe = std::io::stdin().as_handle().try_clone_to_owned().unwrap().into_raw_handle() as usize;
    std::env::set_var("M600_EVIDENCE", format!("7 {pipe}"));
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
    let assets = assets.to_str().unwrap();
    let mut host = ptr::null_mut();
    // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
    assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
    let ok = |code: i32| assert_eq!(code, M6H_OK);
    // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
    let core = || unsafe { &mut (*shim).fake };
    let table = StageFunctions {
        stage_compile_begin: begin,
        stage_compile_poll: poll,
        stage_release: release,
        view_stages_set: set,
        view_stage_report: report,
    };
    let half = SIZE.0 / 2;
    // SAFETY: a live handle and readable or writable arguments, here and below.
    unsafe {
        ok(m6h_bind_stages(host, &table, size_of::<StageFunctions>()));
        core().complete();
        ok(m6h_pump(host));
        ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
        ok(m6h_open_own_view(host));
        ok(m6h_set_pane(host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        ok(m6h_set_pane(host, 1, OWN.0, half as i32, 0, half, SIZE.1, 0));
        core().complete();
        ok(m6h_pump(host));
    }
    // Three frames on the screen, which show the same.
    let frames = || {
        for _ in 0..3 {
            let mut frame = M6hFrame::default();
            // SAFETY: as above.
            ok(unsafe { m6h_frame(host, &mut frame) });
            assert_eq!((frame.panes, frame.held), (2, 0));
            core().complete();
            let _ = core().show(core().submitted.len() as u64);
            let (mut rows, mut count) = (vec![M6hPresented::default(); 32], 0);
            // SAFETY: as above.
            ok(unsafe { m6h_read_presented(host, rows.as_mut_ptr(), 32, &mut count) });
            // SAFETY: as above.
            ok(unsafe { m6h_pump(host) });
        }
    };
    let drawn = |what: &str| core().view_stages.is_some_and(|set| set.fragment != 0) == (what == "drawn");
    frames();
    assert!(drawn("not drawn"));
    let (name, route, digest) = ("colour", "typed", sha256_hex(COLOUR.replace("\r\n", "\n").as_bytes()));
    // The solver typed it. SAFETY: as above.
    ok(unsafe { m6h_program_text(host, digest.as_ptr(), 64, route.as_ptr(), route.len(), ptr::null(), 0) });
    // SAFETY: as above.
    ok(unsafe { m6h_own_stage_check(host, name.as_ptr(), name.len(), COLOUR.as_ptr(), COLOUR.len()) });
    clock::wait_until("the stage in the view", || {
        // SAFETY: as above.
        ok(unsafe { m6h_pump(host) });
        if drawn("drawn") { Ok(()) } else { Err("it is checked or compiled") }
    });
    frames();
    frames();
    // SAFETY: as above.
    ok(unsafe { m6h_own_stage_clear(host, 2) });
    assert!(drawn("not drawn"));
    frames();
    // SAFETY: nothing uses the host or the shim any more.
    unsafe {
        m6h_destroy(host);
        drop(Box::from_raw(shim));
    }
}

#[test]
fn a_stage_that_comes_or_goes_is_another_picture() {
    if std::env::var_os(CHILD).is_some() {
        return play();
    }
    let (mut reader, writer) = std::io::pipe().unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_stage_that_comes_or_goes_is_another_picture", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .stdin(writer)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let read = std::thread::spawn(move || {
        let mut raw = String::new();
        reader.read_to_string(&mut raw).unwrap();
        raw
    });
    let ended = child.wait_with_output().unwrap();
    let raw = read.join().unwrap();
    assert!(ended.status.success(), "{}{}", String::from_utf8_lossy(&ended.stdout), String::from_utf8_lossy(&ended.stderr));
    let rows: Vec<Value> = raw.lines().map(|line| json::parse(line.as_bytes()).unwrap()).collect();
    let kinds: Vec<&str> = rows.iter().filter_map(|row| row.get("kind").and_then(Value::as_str)).collect();
    // The built-in picture, the solver's colour, and the built-in one again: each once with its delivery, however many
    // frames show it.
    let told: Vec<&str> = kinds.into_iter().filter(|kind| matches!(*kind, "frame" | "delivery")).collect();
    assert_eq!(told, ["frame", "delivery"].repeat(3), "{raw}");
}
