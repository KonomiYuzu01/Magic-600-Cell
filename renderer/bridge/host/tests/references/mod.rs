// ABI 12 extension of the shared fake table. The fixture uploads a lattice snapshot.
use crate::common::{support, Shim};
use c600_display::produce;
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore};
use c600_render_ffi::ReferenceFunctions;
use c600_shell_host::ShellHost;
use std::ffi::c_void;
use std::slice;

// SAFETY: these callbacks are used only with the shared shim and the bridge's sized arguments.
unsafe fn fake<'a>(ctx: *mut c_void) -> &'a mut FakeCore {
    unsafe { &mut (*ctx.cast::<Shim>()).fake }
}

fn write<T>(result: Result<T, Status>, out: *mut T) -> i32 {
    match result {
        Ok(value) => {
            unsafe { out.write(value) };
            Status::OK.0
        }
        Err(status) => status.0,
    }
}

unsafe extern "C" fn reference_create(ctx: *mut c_void, count: u32, out: *mut u64) -> i32 {
    write(unsafe { fake(ctx) }.reference_create(count), out)
}

unsafe extern "C" fn reference_prepare(ctx: *mut c_void, slot: u64, image: *const Sa2EngineImage) -> i32 {
    let row = unsafe { &*image };
    if row.pose_count != 0 || row.struct_size as usize != size_of::<Sa2EngineImage>() || row.labels.is_null() {
        return Status::INVALID_ARGUMENT.0;
    }
    let image = EngineImage {
        revision: row.revision,
        labels: unsafe { slice::from_raw_parts(row.labels, SLOTS) },
        pose: None,
        digest: row.digest,
    };
    unsafe { fake(ctx) }.reference_prepare(slot, &image).map_or_else(|s| s.0, |_| 0)
}

unsafe extern "C" fn reference_retire(ctx: *mut c_void, slot: u64) -> i32 {
    unsafe { fake(ctx) }.reference_retire(slot).map_or_else(|s| s.0, |_| 0)
}

unsafe extern "C" fn frame_submit_references(
    ctx: *mut c_void, input: *const Sa2FrameInput, panes: *const Sa2Pane, slots: *const u64, count: u32, out: *mut u64,
) -> i32 {
    let mut panes = unsafe { slice::from_raw_parts(panes, count as usize) }.to_vec();
    let slots = unsafe { slice::from_raw_parts(slots, count as usize) };
    // Like preview_commit::submit_panes the fake does not draw a live preview.
    for (pane, &slot) in panes.iter_mut().zip(slots) {
        if slot == 0 {
            pane.flags &= !(PANE_PREVIEW | PANE_PREVIEW_BEFORE);
        }
    }
    write(unsafe { fake(ctx).frame_submit_references(&*input, &panes, slots) }, out)
}

unsafe extern "C" fn frame_reference(ctx: *mut c_void, id: u64, pane: u32, out: *mut Sa2ReferenceRow) -> i32 {
    write(unsafe { fake(ctx) }.frame_reference(id, pane), out)
}

unsafe extern "C" fn pick_poll_reference(
    ctx: *mut c_void, ticket: u64, out: *mut Sa2PickRow, source: *mut Sa2ReferenceRow,
) -> i32 {
    write(unsafe { fake(ctx) }.pick_poll_reference(ticket).map(|(row, src)| {
        unsafe { source.write(src) };
        row
    }), out)
}

unsafe extern "C" fn reference_render(
    ctx: *mut c_void, slot: u64, camera: *const f32, w: u32, h: u32, out: *mut u64,
) -> i32 {
    write(unsafe { fake(ctx).reference_render(slot, &*camera.cast::<[f32; 16]>(), w, h) }, out)
}

unsafe extern "C" fn reference_read(ctx: *mut c_void, ticket: u64, rgba: *mut u8, bytes: u32) -> i32 {
    unsafe { fake(ctx).reference_read(ticket, slice::from_raw_parts_mut(rgba, bytes as usize)) }
        .map_or_else(|s| s.0, |_| 0)
}

unsafe extern "C" fn reference_stop(ctx: *mut c_void, ticket: u64) -> i32 {
    unsafe { fake(ctx) }.reference_stop(ticket).map_or_else(|s| s.0, |_| 0)
}

pub fn table() -> ReferenceFunctions {
    ReferenceFunctions {
        reference_create, reference_prepare, reference_retire, frame_submit_references, frame_reference,
        pick_poll_reference, reference_render, reference_read, reference_stop,
    }
}

pub fn install(host: &mut ShellHost) -> u64 {
    let table = table();
    // SAFETY: these are the callbacks of this host's still-live shim.
    unsafe { host.bind_references(table) };
    let assets = super::checkout().join("assets");
    let state = c600_kernel::Kernel::load(&assets).unwrap().solved();
    let geometry = produce::GeometryInput::load(&assets).unwrap();
    let revision = produce::revision(&geometry.identity, 1, &state);
    host.upload_reference(&support::bundle(&state, &revision)).unwrap()
}
