//! The stage calls of the fake core behind the shim, for a host that draws the solver's own stages.

use std::ffi::{c_char, c_void};
use std::{ptr, slice};

use c600_render::abi::{Sa2ViewStageFrame, Status};
use c600_render::api::{CoreAbi, StageKind, StagePoll};
use c600_render::FakeCore;
use c600_render_ffi::StageFunctions;

use super::Shim;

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

pub fn table() -> StageFunctions {
    StageFunctions {
        stage_compile_begin: begin,
        stage_compile_poll: poll,
        stage_release: release,
        view_stages_set: set,
        view_stage_report: report,
    }
}
