//! K2 past pane tests over the fake core (no #[path], no window, no GPU).
//! Exercises the 7 "must never happen" invariants, binding checks, labels/poses builds,
//! evidence `past` rows, and slot/memory bounds.

mod clock;
mod pictures;
mod replay;

use std::collections::BTreeSet;
use std::ffi::{c_char, c_void};
use std::io::Read;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{ptr, slice};

use c600_command::code;
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore, PoseArrays, PreparationInput};
use c600_render_ffi::{CoreFunctions, ReferenceFunctions};
use c600_shell_host::films::{m6h_film_at, m6h_film_close, m6h_film_open, m6h_film_state, Picture};
use c600_shell_host::past::{
    m6h_bind_references, m6h_pick_record_poll, m6h_pick_record_request, m6h_set_pane_record,
};
use c600_shell_host::preview::m6h_preview_bind;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::services::m6h_views;
use c600_shell_host::turns::{Head, Opening, Puzzle, Turns};
use c600_shell_host::*;

const SIZE: (u32, u32) = (800, 600);
const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const ID: &str = "past";
const AFTER: u32 = PANE_PREVIEW;

// --- Self-contained FakeCore C shim (base + ABI 12 references, including poses) ---

struct Shim {
    fake: FakeCore,
    live_slots: BTreeSet<u64>,
    peak_slots: usize,
    ref_prepares: u64,
    /// The digests of the states that the references got, in order.
    prepared: Vec<[u8; 32]>,
    ref_pick_polls: u64,
    /// Raw `(slot, style, flags, resource_set)` submitted by the host BEFORE the fake strips preview flags.
    raw_ref_frames: Vec<Vec<(u64, u32, u32, u64)>>,
}

impl Shim {
    fn new() -> Self {
        Self {
            fake: FakeCore::on_surface(SIZE),
            live_slots: BTreeSet::new(),
            peak_slots: 0,
            ref_prepares: 0,
            prepared: Vec::new(),
            ref_pick_polls: 0,
            raw_ref_frames: Vec::new(),
        }
    }
}

unsafe fn shim<'a>(ctx: *mut c_void) -> &'a mut Shim {
    unsafe { &mut *ctx.cast::<Shim>() }
}

fn code_out<T>(result: Result<T, Status>, write: impl FnOnce(T)) -> i32 {
    match result {
        Ok(value) => {
            write(value);
            Status::OK.0
        }
        Err(status) => status.0,
    }
}

unsafe fn write_json(status: Status, text: &str, buffer: *mut c_char, size: u32, out_size: *mut u32) -> i32 {
    let needed = text.len() + 1;
    unsafe { *out_size = needed as u32 };
    if buffer.is_null() || (size as usize) < needed {
        return Status::INVALID_ARGUMENT.0;
    }
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), text.len());
        *buffer.add(text.len()) = 0;
    }
    status.0
}

fn sized<T>(struct_size: u32) -> bool {
    struct_size as usize == size_of::<T>()
}

unsafe extern "C" fn abi_version() -> u32 { ABI_VERSION }
unsafe extern "C" fn last_error(ctx: *mut c_void, buf: *mut c_char, size: u32) -> i32 {
    let text = unsafe { shim(ctx) }.fake.last_error();
    let n = text.len().min(size.saturating_sub(1) as usize);
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), buf.cast::<u8>(), n);
        *buf.add(n) = 0;
    }
    Status::OK.0
}
unsafe extern "C" fn describe(ctx: *mut c_void, buf: *mut c_char, size: u32, out: *mut u32) -> i32 {
    match unsafe { shim(ctx) }.fake.describe() {
        Ok(json) => unsafe { write_json(Status::OK, &json, buf, size, out) },
        Err(status) => status.0,
    }
}
unsafe extern "C" fn engine_adopt(ctx: *mut c_void, image: *const Sa2EngineImage, out: *mut u64) -> i32 {
    let row = unsafe { &*image };
    if !sized::<Sa2EngineImage>(row.struct_size) || row.labels.is_null() {
        return Status::INVALID_ARGUMENT.0;
    }
    let pose = (!row.pose_index.is_null()).then(|| unsafe {
        let n = row.pose_count as usize;
        PoseArrays {
            pose_index: slice::from_raw_parts(row.pose_index, PIECES),
            poses: slice::from_raw_parts(row.poses, n * 16),
            pose_lattice: slice::from_raw_parts(row.pose_lattice, n),
        }
    });
    let view = EngineImage {
        revision: row.revision,
        labels: unsafe { slice::from_raw_parts(row.labels, SLOTS) },
        pose,
        digest: row.digest,
    };
    code_out(unsafe { shim(ctx) }.fake.engine_adopt(&view), |rev| unsafe { *out = rev })
}
unsafe extern "C" fn prepare(ctx: *mut c_void, row: *const Sa2Preparation, out: *mut u64) -> i32 {
    let r = unsafe { &*row };
    let input = unsafe {
        PreparationInput {
            command: r.command,
            view: r.view,
            view_generation: r.view_generation,
            publication_generation: r.publication_generation,
            device_epoch: r.device_epoch,
            base_revision: r.base_revision,
            visibility: slice::from_raw_parts(r.visibility, SLOTS),
            interaction: slice::from_raw_parts(r.interaction, SLOTS),
            instances: slice::from_raw_parts(r.instances, SLOTS),
            input_digest: r.input_digest,
        }
    };
    code_out(unsafe { shim(ctx) }.fake.prepare(&input), |t| unsafe { *out = t })
}
unsafe extern "C" fn poll(ctx: *mut c_void, t: u64, out: *mut Sa2PollRow) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.poll(t), |r| unsafe { *out = r })
}
unsafe extern "C" fn activate(ctx: *mut c_void, set: u64, digest: *const u8) -> i32 {
    let d: [u8; 32] = unsafe { slice::from_raw_parts(digest, 32) }.try_into().unwrap();
    code_out(unsafe { shim(ctx) }.fake.activate(set, &d), |()| ())
}
unsafe extern "C" fn cancel(ctx: *mut c_void, t: u64, reason: i32, by: u64) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.cancel(t, reason, by), |()| ())
}
unsafe extern "C" fn retire(ctx: *mut c_void, set: u64) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.retire(set), |()| ())
}
unsafe extern "C" fn frame_submit(ctx: *mut c_void, input: *const Sa2FrameInput, out: *mut u64) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.frame_submit(unsafe { &*input }), |f| unsafe { *out = f })
}
unsafe extern "C" fn frame_reports(ctx: *mut c_void, rows: *mut Sa2FrameReport, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code_out(unsafe { shim(ctx) }.fake.frame_reports(rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn presented(ctx: *mut c_void, rows: *mut Sa2PresentedRow, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code_out(unsafe { shim(ctx) }.fake.presented(rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn pick_request(ctx: *mut c_void, frame: u64, x: u32, y: u32, out: *mut u64) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.pick_request(frame, x, y), |t| unsafe { *out = t })
}
unsafe extern "C" fn pick_poll(ctx: *mut c_void, t: u64, out: *mut Sa2PickRow) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.pick_poll(t), |r| unsafe { *out = r })
}
unsafe extern "C" fn recover(ctx: *mut c_void, buf: *mut c_char, size: u32, out: *mut u32) -> i32 {
    let s = unsafe { shim(ctx) };
    let (status, json) = s.fake.recover();
    if status == Status::OK {
        s.live_slots.clear();
    }
    unsafe { write_json(status, &json, buf, size, out) }
}
unsafe extern "C" fn counters(ctx: *mut c_void, out: *mut Sa2CounterValues) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.counters(), |r| unsafe { *out = r })
}
unsafe extern "C" fn device_status(ctx: *mut c_void, out: *mut i32) -> i32 {
    let (status, reason) = unsafe { shim(ctx) }.fake.device_status();
    unsafe { *out = reason };
    status.0
}
unsafe extern "C" fn view_shape_set(ctx: *mut c_void, view: u64, shape: *const Sa2ViewShape) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.view_shape_set(view, unsafe { shape.as_ref() }), |()| ())
}
unsafe extern "C" fn view_focus_set(ctx: *mut c_void, view: u64, focus: *const Sa2ViewFocus) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.view_focus_set(view, unsafe { focus.as_ref() }), |()| ())
}
unsafe extern "C" fn view_layout_set(ctx: *mut c_void, view: u64, layout: *const Sa2ViewLayout) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.view_layout_set(view, unsafe { layout.as_ref() }), |()| ())
}
unsafe extern "C" fn transform_set(
    ctx: *mut c_void, rev: u64, u: *const f32, v: *const f32, angle: f32, moving: *const u8, phase: f32,
) -> i32 {
    let moving = (!moving.is_null()).then(|| unsafe { slice::from_raw_parts(moving, PIECES) });
    let row = |p: *const f32| if p.is_null() { [0.0; 4] } else { unsafe { *p.cast::<[f32; 4]>() } };
    code_out(unsafe { shim(ctx) }.fake.transform_set(rev, &[row(u), row(v)], angle, moving, phase), |()| ())
}
unsafe extern "C" fn sticker_colours_set(ctx: *mut c_void, rgb: *const f32, count: u32) -> i32 {
    let table = if count == 0 { None } else { unsafe { rgb.cast::<StickerColours>().as_ref() } };
    code_out(unsafe { shim(ctx) }.fake.sticker_colours_set(table), |()| ())
}
unsafe extern "C" fn charts_set(ctx: *mut c_void, rev: u64, charts: *const u32, count: u32) -> i32 {
    let charts = (count != 0).then(|| unsafe { slice::from_raw_parts(charts, SLOTS) });
    code_out(unsafe { shim(ctx) }.fake.charts_set(rev, charts), |()| ())
}
unsafe extern "C" fn scene_look_set(ctx: *mut c_void, look: *const Sa2SceneLook) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.scene_look_set(unsafe { look.as_ref() }), |()| ())
}
unsafe extern "C" fn style_set(ctx: *mut c_void, rev: u64, bytes: *const u8, channel: u32) -> i32 {
    let bytes = (!bytes.is_null()).then(|| unsafe { slice::from_raw_parts(bytes, PIECES) });
    code_out(unsafe { shim(ctx) }.fake.style_set(rev, bytes, channel), |()| ())
}
unsafe extern "C" fn view_style_set(ctx: *mut c_void, slot: u32, style: *const Sa2ViewStyle) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.view_style_set(slot, unsafe { style.as_ref() }), |()| ())
}
unsafe extern "C" fn frame_submit_panes(
    ctx: *mut c_void, input: *const Sa2FrameInput, panes: *const Sa2Pane, count: u32, out: *mut u64,
) -> i32 {
    let mut panes = unsafe { slice::from_raw_parts(panes, count as usize) }.to_vec();
    for p in &mut panes {
        p.flags &= !(PANE_PREVIEW | PANE_PREVIEW_BEFORE);
    }
    code_out(unsafe { shim(ctx) }.fake.frame_submit_panes(unsafe { &*input }, &panes), |f| unsafe { *out = f })
}
unsafe extern "C" fn frame_panes(ctx: *mut c_void, frame: u64, rows: *mut Sa2PaneRow, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code_out(unsafe { shim(ctx) }.fake.frame_panes(frame, rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn status_style_set(ctx: *mut c_void, style: *const Sa2StatusStyle) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.status_style_set(unsafe { style.as_ref() }), |()| ())
}
unsafe extern "C" fn status_drawn(ctx: *mut c_void, pane: u32, words: *mut u32, count: u32) -> i32 {
    let words = unsafe { slice::from_raw_parts_mut(words, count as usize) };
    code_out(unsafe { shim(ctx) }.fake.status_drawn(pane, words), |()| ())
}
unsafe extern "C" fn view_pan_set(ctx: *mut c_void, view: u64, dx: i32, dy: i32) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.view_pan_set(view, dx, dy), |()| ())
}

// ABI 12 reference callbacks (labels AND poses)
unsafe extern "C" fn reference_create(ctx: *mut c_void, count: u32, out: *mut u64) -> i32 {
    let s = unsafe { shim(ctx) };
    code_out(s.fake.reference_create(count), |slot| {
        s.live_slots.insert(slot);
        s.peak_slots = s.peak_slots.max(s.live_slots.len());
        unsafe { *out = slot };
    })
}
unsafe extern "C" fn reference_prepare(ctx: *mut c_void, slot: u64, image: *const Sa2EngineImage) -> i32 {
    let row = unsafe { &*image };
    if !sized::<Sa2EngineImage>(row.struct_size) || row.labels.is_null() {
        return Status::INVALID_ARGUMENT.0;
    }
    let pose = if row.pose_count == 0 {
        None
    } else {
        if row.pose_index.is_null() || row.poses.is_null() || row.pose_lattice.is_null() {
            return Status::INVALID_ARGUMENT.0;
        }
        let n = row.pose_count as usize;
        Some(unsafe {
            PoseArrays {
                pose_index: slice::from_raw_parts(row.pose_index, PIECES),
                poses: slice::from_raw_parts(row.poses, n * 16),
                pose_lattice: slice::from_raw_parts(row.pose_lattice, n),
            }
        })
    };
    let image = EngineImage {
        revision: row.revision,
        labels: unsafe { slice::from_raw_parts(row.labels, SLOTS) },
        pose,
        digest: row.digest,
    };
    let s = unsafe { shim(ctx) };
    let res = s.fake.reference_prepare(slot, &image);
    if res.is_ok() {
        s.ref_prepares += 1;
        s.prepared.push(row.digest);
    }
    res.map_or_else(|st| st.0, |_| 0)
}
unsafe extern "C" fn reference_retire(ctx: *mut c_void, slot: u64) -> i32 {
    let s = unsafe { shim(ctx) };
    let res = s.fake.reference_retire(slot);
    if res.is_ok() {
        s.live_slots.remove(&slot);
    }
    res.map_or_else(|st| st.0, |_| 0)
}
unsafe extern "C" fn frame_submit_references(
    ctx: *mut c_void, input: *const Sa2FrameInput, panes: *const Sa2Pane, slots: *const u64, count: u32, out: *mut u64,
) -> i32 {
    let mut panes = unsafe { slice::from_raw_parts(panes, count as usize) }.to_vec();
    let slots = unsafe { slice::from_raw_parts(slots, count as usize) };
    let s = unsafe { shim(ctx) };
    // Capture host-submitted bindings BEFORE stripping preview flags for FakeCore.
    s.raw_ref_frames.push(
        panes.iter().zip(slots).map(|(p, &slot)| (slot, p.style, p.flags, p.resource_set)).collect(),
    );
    for (pane, &slot) in panes.iter_mut().zip(slots) {
        if slot == 0 {
            pane.flags &= !(PANE_PREVIEW | PANE_PREVIEW_BEFORE);
        }
    }
    code_out(s.fake.frame_submit_references(unsafe { &*input }, &panes, slots), |f| unsafe { *out = f })
}
unsafe extern "C" fn frame_reference(ctx: *mut c_void, id: u64, pane: u32, out: *mut Sa2ReferenceRow) -> i32 {
    code_out(unsafe { shim(ctx) }.fake.frame_reference(id, pane), |r| unsafe { *out = r })
}
unsafe extern "C" fn pick_poll_reference(
    ctx: *mut c_void, ticket: u64, out: *mut Sa2PickRow, source: *mut Sa2ReferenceRow,
) -> i32 {
    let s = unsafe { shim(ctx) };
    s.ref_pick_polls += 1;
    code_out(s.fake.pick_poll_reference(ticket), |(row, src)| unsafe {
        *out = row;
        *source = src;
    })
}
unsafe extern "C" fn reference_render(
    ctx: *mut c_void, slot: u64, camera: *const f32, w: u32, h: u32, out: *mut u64,
) -> i32 {
    code_out(
        unsafe { shim(ctx) }.fake.reference_render(slot, unsafe { &*camera.cast::<[f32; 16]>() }, w, h),
        |t| unsafe { *out = t },
    )
}
unsafe extern "C" fn reference_read(ctx: *mut c_void, ticket: u64, rgba: *mut u8, bytes: u32) -> i32 {
    unsafe { shim(ctx) }
        .fake
        .reference_read(ticket, unsafe { slice::from_raw_parts_mut(rgba, bytes as usize) })
        .map_or_else(|st| st.0, |_| 0)
}
unsafe extern "C" fn reference_stop(ctx: *mut c_void, ticket: u64) -> i32 {
    unsafe { shim(ctx) }.fake.reference_stop(ticket).map_or_else(|st| st.0, |_| 0)
}

unsafe extern "C" fn preview_poses_ok(
    _: *mut c_void, _: u64, _: *const i32, _: u32, _: *const f32, _: *const i32, _: u32, _: *const u8,
) -> i32 {
    0
}
unsafe extern "C" fn preview_transform_ok(
    _: *mut c_void, _: u64, _: *const f32, _: *const f32, _: f32, _: *const u8, _: u32, _: f32,
) -> i32 {
    0
}

fn base_table() -> CoreFunctions {
    CoreFunctions {
        abi_version, last_error, describe, engine_adopt, prepare, poll, activate, cancel, retire,
        frame_submit, frame_reports, presented, pick_request, pick_poll, recover, counters, device_status,
        view_shape_set, style_set, view_style_set, frame_submit_panes, frame_panes, view_focus_set,
        view_layout_set, transform_set, sticker_colours_set, scene_look_set, charts_set,
        status_style_set, status_drawn, view_pan_set,
    }
}

fn ref_table() -> ReferenceFunctions {
    ReferenceFunctions {
        reference_create, reference_prepare, reference_retire, frame_submit_references,
        frame_reference, pick_poll_reference, reference_render, reference_read, reference_stop,
    }
}

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn menu_path() -> String {
    checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().unwrap().to_owned()
}

fn fresh_folder(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-past-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

fn text_val(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(v: &'a Value, keys: &[&str]) -> &'a Value {
    keys.iter().fold(v, |cur, k| cur.get(k).unwrap_or(&Value::Null))
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: PathBuf,
}

impl Run {
    fn open(tag: &str, puzzle: u32, bind_refs: bool) -> Self {
        let shim = Box::into_raw(Box::new(Shim::new()));
        let assets = checkout().join("assets").to_str().unwrap().to_owned();
        let mut host = ptr::null_mut();
        let table = base_table();
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let folder = fresh_folder(tag);
        let run = Run { shim, host, folder };
        run.fake().complete();
        unsafe {
            run.ok(m6h_pump(host));
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
            run.ok(m6h_preview_bind(host, Some(preview_poses_ok), Some(preview_transform_ok)));
            if bind_refs {
                let refs = ref_table();
                run.ok(m6h_bind_references(host, &refs, size_of::<ReferenceFunctions>()));
            }
            let f = run.folder.to_str().unwrap();
            let m = menu_path();
            run.ok(m6h_open_session(host, puzzle, f.as_ptr(), f.len(), m.as_ptr(), m.len(), ptr::null(), 0, ptr::null_mut()));
        }
        run.install();
        run
    }

    #[allow(clippy::mut_from_ref)]
    fn shim_mut(&self) -> &mut Shim {
        unsafe { &mut *self.shim }
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        &mut self.shim_mut().fake
    }

    fn read_text(&self, call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
        let mut size = 0;
        call(ptr::null_mut(), 0, &mut size);
        let mut buf = vec![0u8; size as usize];
        assert_eq!(call(buf.as_mut_ptr(), size, &mut size), M6H_OK);
        buf.pop();
        String::from_utf8(buf).unwrap()
    }

    fn error(&self) -> String {
        self.read_text(|b, s, o| unsafe { m6h_last_error(self.host, b, s, o) })
    }

    fn answer(&self) -> Value {
        let s = self.read_text(|b, n, o| unsafe { m6h_answer(self.host, b, n, o) });
        json::parse(s.as_bytes()).unwrap()
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    fn install(&self) {
        for _ in 0..3 {
            self.fake().complete();
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    fn press(&self, chord: &str) -> (u32, u64) {
        let mut key = M6hKey::default();
        self.ok(unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key) });
        self.ok(unsafe { m6h_key_up(self.host, chord.as_ptr(), chord.len()) });
        self.install();
        (key.press, key.engine_revision)
    }

    fn invoke(&self, row: &str, args: &Value) -> Value {
        let s = args.canonical();
        let mut job = 0;
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), s.as_ptr(), s.len(), &mut job) });
        self.answer()
    }

    fn live_digest(&self) -> String {
        self.ok(unsafe { m6h_state_digest(self.host) });
        self.answer().get("digest").and_then(Value::as_str).unwrap().to_owned()
    }

    fn set_two_panes(&self) {
        let half = SIZE.0 / 2;
        unsafe {
            self.ok(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
            self.ok(m6h_set_pane(self.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0));
        }
    }

    fn open_record(&self, view: &str, source: &str) {
        let args = json::object([("view", text_val(view)), ("source", json::object([("built_in", text_val(source))]))]);
        let r = self.invoke("view.open", &args);
        assert_eq!(at(&r, &["status", "name"]), &text_val("accepted"), "{}", r.canonical());
        self.ok(unsafe { m6h_film_open(self.host, view.as_ptr(), view.len()) });
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            self.ok(unsafe { m6h_film_state(self.host, view.as_ptr(), view.len()) });
            let st = self.answer();
            if st.get("status").and_then(Value::as_str) != Some("pending") {
                assert_eq!(st.get("why"), Some(&Value::Null), "{}", st.canonical());
                break;
            }
            assert!(Instant::now() < until, "film timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn film_at(&self, view: &str, pos: u32) -> Value {
        self.ok(unsafe { m6h_film_at(self.host, view.as_ptr(), view.len(), pos) });
        self.answer()
    }

    fn film_state(&self, view: &str) -> Value {
        self.ok(unsafe { m6h_film_state(self.host, view.as_ptr(), view.len()) });
        self.answer()
    }

    fn film_close(&self, view: &str) {
        self.ok(unsafe { m6h_film_close(self.host, view.as_ptr(), view.len()) });
    }

    fn bind_pane(&self, pane: u32, view: &str) {
        self.ok(unsafe { m6h_set_pane_record(self.host, pane, view.as_ptr(), view.len()) });
    }

    fn frame(&self) -> M6hFrame {
        let mut f = M6hFrame::default();
        self.ok(unsafe { m6h_frame(self.host, &mut f) });
        f
    }

    fn confirm(&self) -> Vec<M6hPresented> {
        self.fake().complete();
        let last = self.fake().submitted.len() as u64;
        if last > 0 {
            let _ = self.fake().show(last);
        }
        let mut rows = vec![M6hPresented::default(); 32];
        let mut count = 0;
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 32, &mut count) });
        rows.truncate(count as usize);
        rows
    }

    /// Wait until a submitted+confirmed frame has `drawn.position == want_pos` (bounded).
    fn wait_drawn(&self, view: &str, want_pos: i64) -> Value {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            self.frame();
            self.confirm();
            let st = self.film_state(view);
            if st.get("drawn").and_then(|d| d.get("position")).and_then(Value::as_i64) == Some(want_pos) {
                return st;
            }
            assert!(Instant::now() < until, "timed out waiting for drawn pos {want_pos}; last={}", st.canonical());
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

// ================================================================================================
// Binding contract: null/size checks and unbound fallback message
// ================================================================================================

#[test]
fn binding_checks_null_size_and_unbound_fallback() {
    let run = Run::open("binding", M6H_PUZZLE_JUMBLE_OFF, false);
    run.set_two_panes();
    run.open_record(ID, "record/0");

    // Unbound: every past-pane call answers the required message while live panes still draw.
    let code = unsafe { m6h_set_pane_record(run.host, 1, ID.as_ptr(), ID.len()) };
    assert_eq!(code, M6H_E_UNAVAILABLE);
    assert_eq!(run.error(), "This build cannot draw an earlier state.");
    let mut t = 0;
    assert_eq!(unsafe { m6h_pick_record_request(run.host, 500, 100, &mut t) }, M6H_E_UNAVAILABLE);
    assert_eq!(run.error(), "This build cannot draw an earlier state.");
    assert_eq!(unsafe { m6h_pick_record_poll(run.host, 1) }, M6H_E_UNAVAILABLE);
    assert_eq!(run.error(), "This build cannot draw an earlier state.");

    // Live panes go on normally without references bound.
    let f = run.frame();
    assert_eq!((f.held, f.panes), (0, 2));

    // Null table and wrong size are refused.
    assert_eq!(unsafe { m6h_bind_references(run.host, ptr::null(), size_of::<ReferenceFunctions>()) }, M6H_E_INVALID_ARGUMENT);
    let refs = ref_table();
    assert_eq!(unsafe { m6h_bind_references(run.host, &refs, size_of::<ReferenceFunctions>() - 8) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(unsafe { m6h_bind_references(run.host, &refs, 0) }, M6H_E_INVALID_ARGUMENT);

    // Table with one null function pointer inside is refused without UB.
    let mut bad = [ptr::null::<c_void>(); 9];
    let raw: [*const c_void; 9] = unsafe { ptr::read((&refs as *const ReferenceFunctions).cast()) };
    bad.copy_from_slice(&raw);
    bad[4] = ptr::null();
    assert_eq!(
        unsafe { m6h_bind_references(run.host, bad.as_ptr().cast(), size_of::<ReferenceFunctions>()) },
        M6H_E_INVALID_ARGUMENT
    );

    // Valid table succeeds and unlocks m6h_set_pane_record.
    run.ok(unsafe { m6h_bind_references(run.host, &refs, size_of::<ReferenceFunctions>()) });
    run.bind_pane(1, ID);
    let st = run.wait_drawn(ID, 0);
    assert_eq!(st.get("drawn").and_then(|d| d.get("entry")).and_then(Value::as_i64), Some(0));
}

// ================================================================================================
// Never 1: `drawn` never names another entry than the image on the screen
// (walk fast through positions, close and open another record, lose the device in between)
// ================================================================================================

#[test]
fn never_1_drawn_always_matches_screen() {
    let run = Run::open("never1", M6H_PUZZLE_JUMBLE_OFF, true);
    let mut digests = vec![run.live_digest()];
    for chord in ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "KeyJ", "KeyK"] {
        run.press(chord);
        digests.push(run.live_digest());
    }
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);

    // Before confirmation, `drawn` is null.
    assert_eq!(run.film_state(ID).get("drawn"), Some(&Value::Null));

    // Draw & confirm position 0.
    let st0 = run.wait_drawn(ID, 0);
    assert_eq!(at(&st0, &["drawn", "digest"]), &text_val(&digests[0]));

    // Walk fast through positions 1..=last without confirming: `drawn` MUST still name pos 0!
    let calc = at(&st0, &["calculated"]).as_i64().unwrap() as u32;
    let last_pos = calc - 1;
    for p in 1..=last_pos {
        let st = run.film_at(ID, p);
        assert_eq!(at(&st, &["drawn", "position"]), &Value::Int(0), "unconfirmed seek must not advance drawn");
        assert_eq!(at(&st, &["drawn", "digest"]), &text_val(&digests[0]));
    }
    let want_entry = at(&run.film_state(ID), &["entry"]).as_i64().unwrap() as u64;
    assert_eq!(want_entry, 6);
    // Wait for last_pos bundle to upload and submit (without confirming): `drawn` STILL names pos 0!
    let mut last_row = None;
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let f = run.frame();
        let last_id = run.fake().submitted.len() as u64;
        run.fake().complete();
        if f.panes == 2 {
            let row = run.fake().frame_reference(last_id, 1).unwrap();
            last_row = Some((f.panes, last_id, row.slot, row.revision));
            if row.revision == want_entry {
                break;
            }
        }
        assert!(Instant::now() < until, "never saw rev {want_entry}; last_row={last_row:?}, state={}", run.film_state(ID).canonical());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(at(&run.film_state(ID), &["drawn", "position"]), &Value::Int(0), "submitted != confirmed");
    // Now confirm: `drawn` must switch to last_pos, entry 6, digest[6].
    run.confirm();
    let st6 = run.film_state(ID);
    assert_eq!(at(&st6, &["drawn", "position"]), &Value::Int(last_pos as i64));
    assert_eq!(at(&st6, &["drawn", "entry"]), &Value::Int(6));
    assert_eq!(at(&st6, &["drawn", "digest"]), &text_val(&digests[6]));

    // Close and open another record ("record/0/0-2") under the SAME view name while a frame of the old film is unconfirmed.
    run.frame(); // unconfirmed frame carrying old film's slot
    run.film_close(ID);
    run.open_record(ID, "record/0/0-2");
    run.bind_pane(1, ID);
    // Confirming the old film's frame MUST NOT stamp `drawn` onto the newly opened film!
    run.confirm();
    assert_eq!(run.film_state(ID).get("drawn"), Some(&Value::Null), "old film confirmation leaked to new film");

    // Confirm the new film's pos 1.
    run.film_at(ID, 1);
    let st1 = run.wait_drawn(ID, 1);
    assert_eq!(at(&st1, &["drawn", "entry"]), &Value::Int(1));
    assert_eq!(at(&st1, &["drawn", "digest"]), &text_val(&digests[1]));

    // Lose the device in between: old frame / slot must vanish, recovery + reopen starts with drawn = null until confirmed.
    run.fake().remove_device();
    assert_eq!(unsafe { m6h_frame(run.host, ptr::null_mut()) }, M6H_E_UNAVAILABLE);
    run.ok(unsafe { m6h_recover(run.host) });
    run.install();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    assert_eq!(run.film_state(ID).get("drawn"), Some(&Value::Null));
    run.film_at(ID, 2);
    let st2 = run.wait_drawn(ID, 2);
    assert_eq!(at(&st2, &["drawn", "entry"]), &Value::Int(2));
    assert_eq!(at(&st2, &["drawn", "digest"]), &text_val(&digests[2]));
}

/// The answers that the window gets on its way through a record, for its own test (`K2PastWalksTheHostsOwnAnswers`): the
/// state after each entry, the receipt of `view.open`, the record once it is read, and for each position (the turn of
/// `KeyL` has two) what the seek and the drawn frame say.
/// `C600_WRITE_ANSWERS=1` writes the file anew.
#[test]
fn the_windows_way_through_a_record() {
    let run = Run::open("window", M6H_PUZZLE_JUMBLE_OFF, true);
    let mut after = vec![text_val(&run.live_digest())];
    for chord in ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "KeyJ", "KeyK"] {
        run.press(chord);
        after.push(text_val(&run.live_digest()));
    }
    let mut latest = 0;
    run.ok(unsafe { m6h_receipts(run.host, 0, &mut latest) });
    run.set_two_panes();
    run.open_record("history", "record/0");
    run.ok(unsafe { m6h_receipts(run.host, latest, &mut latest) });
    let receipts = run.answer();
    run.bind_pane(1, "history");
    let until = Instant::now() + Duration::from_secs(30);
    let ready = loop {
        let state = run.film_state("history");
        if at(&state, &["calculated"]) == &Value::Int(8) && at(&state, &["status"]) == &text_val("ready") {
            break state;
        }
        assert!(Instant::now() < until, "{}", state.canonical());
        std::thread::sleep(Duration::from_millis(2));
    };
    let steps = (0..8)
        .map(|position| {
            let answer = run.film_at("history", position);
            json::object([("answer", answer), ("drawn", run.wait_drawn("history", position.into()))])
        })
        .collect::<Vec<_>>();
    let session = at(&receipts, &["receipts"]).as_array().and_then(|all| all.last()).expect("a receipt");
    let epoch = at(session, &["after", "epoch"]).canonical();
    let request = at(session, &["request"]).as_str().unwrap().to_owned();
    // The process counts its openings, and the other tests of this file have some too.
    let opening = at(session, &["opening"]).canonical();
    let session = at(session, &["after", "session"]).as_str().unwrap().to_owned();
    let after = Value::Array(after);
    let told = json::object([("after", after), ("at", Value::Array(steps)), ("ready", ready), ("receipts", receipts)]);
    let told = told.canonical().replace(&session, "one session").replace(&epoch, "1").replace(&request, &"0".repeat(64));
    let told = told.replace(&opening, "\"o2\"");
    let told = told.replace("{\"answer\"", "\n{\"answer\"") + "\n";
    let file = checkout().join("tools/looklab/tests/host_past_answers.json");
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, &told).unwrap();
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    assert!(was == told, "the host answers otherwise than the file: write it anew and run the window's tests\n{told}");
}

// ================================================================================================
// Never 2: A frame, preview confirmation, completion or unit's record never takes earlier state for present
// ================================================================================================

#[test]
fn never_2_earlier_state_never_taken_for_present() {
    if std::env::var_os("M600_PAST_EVIDENCE_CHILD").is_some() {
        run_evidence_child();
        return;
    }

    let run = Run::open("never2", M6H_PUZZLE_JUMBLE_OFF, true);
    let d0 = run.live_digest();
    run.press("KeyJ");
    let (_, live_rev) = run.press("KeyK");
    let d2 = run.live_digest();
    assert_ne!(d0, d2);

    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    // Record pane shows entry 0 (solved!) while live is at rev 3 (2 turns).
    let st = run.wait_drawn(ID, 0);
    assert_eq!(at(&st, &["drawn", "digest"]), &text_val(&d0));

    // Frame stamp names live revision, never record entry 0.
    let f = run.frame();
    assert_eq!((f.engine_revision, f.publication_revision, f.panes, f.held), (live_rev, live_rev, 2, 0));
    let pres = run.confirm();
    assert_eq!(pres.last().unwrap().engine_revision, live_rev);

    // Preview confirmation: stage a word preview; record pane must NOT confirm it.
    let step = json::object([("kind", text_val("word")), ("moves", Value::Array(vec![Value::Int(1)]))]);
    let draft = json::object([("recipe", Value::Array(vec![step]))]);
    let preview_r = run.invoke("operation.preview", &json::object([("draft", draft)]));
    let pid = preview_r.get("job").and_then(Value::as_i64).unwrap_or(0);
    run.install();
    run.frame();
    run.confirm();
    let exec_args = json::object([("preview", Value::Int(pid))]).canonical();
    let mut exec_job = 0;
    let exec_code = unsafe {
        m6h_invoke(run.host, b"operation.execute".as_ptr(), 17, exec_args.as_ptr(), exec_args.len(), &mut exec_job)
    };
    if exec_code == M6H_OK {
        let exec = run.answer();
        assert_eq!(at(&exec, &["status", "name"]), &text_val("refused"), "{}", exec.canonical());
        assert_eq!(at(&exec, &["status", "code"]), &text_val(code::NO_FRESH_PREVIEW));
    } else {
        assert!(run.error().contains(code::NO_FRESH_PREVIEW), "{}", run.error());
    }

    // Close session check: live head is still d2 (2 turns), NOT d0 (solved)!
    let mut pass = 0;
    run.ok(unsafe { m6h_close_session(run.host, live_rev, &mut pass) });
    assert_eq!(pass, 1);
    let check_s = run.read_text(|b, n, o| unsafe { m6h_check(run.host, b, n, o) });
    let check = json::parse(check_s.as_bytes()).unwrap();
    assert_eq!(check.get("live"), Some(&text_val(&d2)));
    assert_eq!(check.get("shown"), Some(&text_val(&d2)));

    // Evidence stream check in a child process inheriting a real M600_EVIDENCE pipe (Windows).
    #[cfg(windows)]
    {
        let (mut reader, writer) = std::io::pipe().unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "never_2_earlier_state_never_taken_for_present", "--nocapture", "--test-threads=1"])
            .env("M600_PAST_EVIDENCE_CHILD", "1")
            .stdin(writer)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let read_thread = std::thread::spawn(move || {
            let mut raw = String::new();
            reader.read_to_string(&mut raw).unwrap();
            raw
        });
        let output = child.wait_with_output().unwrap();
        let raw = read_thread.join().unwrap();
        assert!(
            output.status.success(),
            "evidence child failed: status={:?} raw_len={} stdout={} stderr={}",
            output.status,
            raw.len(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let lines: Vec<Value> = raw.lines().map(|l| json::parse(l.as_bytes()).unwrap()).collect();
        let rows = &lines[..lines.len() - 1];
        let past_rows: Vec<&Value> = rows.iter().filter(|r| r.get("kind") == Some(&text_val("past"))).collect();
        // We confirmed entry 0 twice (only 1 `past` row!), then entry 1 once (2nd `past` row!).
        assert_eq!(past_rows.len(), 2, "expected 2 past rows (deduped on same drawn): {past_rows:?}");
        assert_eq!(past_rows[0].get("order").and_then(Value::as_i64), Some(0));
        assert_eq!(past_rows[1].get("order").and_then(Value::as_i64), Some(1));
        assert_ne!(past_rows[0].get("state"), past_rows[1].get("state"));
        for row in &past_rows {
            for k in ["epoch", "id", "row", "frame", "order", "state", "at", "from", "kind", "launch", "seq"] {
                assert!(row.get(k).is_some(), "missing {k} in {}", row.canonical());
            }
        }
        // Each `past` row must match a delivered `frame` row submitted AFTER the record was there, with actions == 1 (live Local only, never live Global).
        let frame_rows: Vec<&Value> = rows.iter().filter(|r| r.get("kind") == Some(&text_val("frame"))).collect();
        fn fkey(r: &Value) -> (Option<&Value>, Option<&Value>, Option<&Value>, Option<&Value>) {
            (r.get("epoch"), r.get("id"), r.get("row"), r.get("frame"))
        }
        for past in &past_rows {
            let matched = frame_rows
                .iter()
                .find(|fr| fkey(fr) == fkey(past))
                .unwrap_or_else(|| panic!("no matching frame row for past {}", past.canonical()));
            assert_eq!(
                matched.get("actions").and_then(Value::as_i64),
                Some(1),
                "matching frame row for past must count only live Local, not VIEW record pane: {}",
                matched.canonical()
            );
        }
    }
}

#[cfg(windows)]
fn run_evidence_child() {
    use std::os::windows::io::{AsHandle, IntoRawHandle};
    let dup = std::io::stdin().as_handle().try_clone_to_owned().unwrap();
    let handle = dup.into_raw_handle() as usize;
    std::env::set_var("M600_EVIDENCE", format!("7 {handle}"));
    let run = Run::open("ev-child", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.ok(unsafe { m6h_open_local(run.host) });
    run.install();
    let half = SIZE.0 / 2;
    unsafe {
        // Pane 0 is live LOCAL; pane 1 is record pane using VIEW.
        run.ok(m6h_set_pane(run.host, 0, LOCAL.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0));
    }
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    // Second frame with identical drawn must NOT emit a duplicate `past` row.
    run.frame();
    run.confirm();
    // Move to position 1 -> emits second `past` row.
    run.film_at(ID, 1);
    run.wait_drawn(ID, 1);
    drop(run);
}

#[cfg(not(windows))]
fn run_evidence_child() {}

// ================================================================================================
// Never 3: A click in record pane never becomes a turn, target or selection of live solve;
// pick_poll_reference names which image it hit, and nothing acts on it.
// ================================================================================================

#[test]
fn never_3_click_in_record_pane_never_acts_on_live_solve() {
    let run = Run::open("never3", M6H_PUZZLE_JUMBLE_OFF, true);
    let d0 = run.live_digest();
    run.press("KeyJ");
    let d1 = run.live_digest();
    let Head::Retained(one) = (unsafe { (*run.host).turns_for_test().head().unwrap() }) else { panic!("Jumble off") };
    let there = i64::from(one.labels()[42]);
    run.press("KeyK");
    let d2 = run.live_digest();

    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.film_at(ID, 1);
    run.wait_drawn(ID, 1);

    let read_roles = || {
        let q = br#"{"read":"solve.roles"}"#;
        run.ok(unsafe { m6h_solve_read(run.host, q.as_ptr(), q.len()) });
        run.answer()
    };
    let roles_before = read_roles();

    // Place a sticker hit inside pane 1 (record pane: x in 400..800).
    run.fake().place(550, 200, 42);
    // Live pick request inside record pane MUST be refused.
    let mut live_t = 0;
    assert_eq!(unsafe { m6h_pick_request(run.host, 550, 200, &mut live_t) }, M6H_E_UNAVAILABLE);

    // Record pick request on a live pane MUST be refused.
    let mut rec_t = 0;
    assert_eq!(unsafe { m6h_pick_record_request(run.host, 100, 200, &mut rec_t) }, M6H_E_INVALID_ARGUMENT);

    // Record pick request inside record pane succeeds and polls via pick_poll_reference.
    run.ok(unsafe { m6h_pick_record_request(run.host, 550, 200, &mut rec_t) });
    assert_ne!(rec_t, 0);
    // Live m6h_pick_poll MUST refuse a record pick ticket.
    let mut live_pick = M6hPick::default();
    assert_eq!(unsafe { m6h_pick_poll(run.host, rec_t, &mut live_pick) }, M6H_E_INVALID_ARGUMENT);

    run.fake().complete();
    run.ok(unsafe { m6h_pick_record_poll(run.host, rec_t) });
    let picked = run.answer();
    assert!(run.shim_mut().ref_pick_polls > 0, "must use pick_poll_reference");
    assert_eq!(at(&picked, &["state"]), &text_val("ready"));
    assert_eq!(at(&picked, &["hit"]), &Value::Bool(true));
    // The point is on the place 42, where the turn brought another sticker.
    assert_eq!((at(&picked, &["at"]), at(&picked, &["sticker"])), (&Value::Int(42), &Value::Int(there)));
    assert_ne!(there, 42);
    assert_eq!(at(&picked, &["entry"]), &Value::Int(1));
    assert_eq!(at(&picked, &["digest"]), &text_val(&d1));
    assert_ne!(at(&picked, &["digest"]), &text_val(&d0));

    // Nothing acted on the live solve: digest, target, selection unchanged.
    assert_eq!(run.live_digest(), d2);
    assert_eq!(read_roles(), roles_before);
}

// ================================================================================================
// W8: A click in the picture of an earlier state names the piece that stood there then: in the state of that step, never
// in the present one, nor in that of a step to which the film went after the click.
// ================================================================================================

/// The present state, which the test keeps beside the record: of a sticker its piece, the slot where it is, and whether
/// the piece is on the lattice.
struct Then(Head);

impl Then {
    fn now(run: &Run) -> Then {
        Then(unsafe { (*run.host).turns_for_test().head().unwrap() })
    }

    fn says(&self, kernel: &Kernel, sticker: u32) -> (i64, Option<u32>, bool) {
        match &self.0 {
            Head::Retained(state) => {
                let slot = state.labels().iter().position(|&label| label == sticker as i32).unwrap() as u32;
                (kernel.slot_positions()[sticker as usize] as i64, Some(slot), true)
            }
            Head::Jumbled(exact, state) => {
                let piece = exact.model.slot_piece[sticker as usize];
                let Some(k) = state.pose_of(piece as usize).kidx() else { return (i64::from(piece), None, false) };
                let tables = c600_jumble::levels::tables(exact).unwrap();
                let at = tables.slots(piece as usize).iter().position(|&home| home == sticker).unwrap();
                (i64::from(piece), Some(tables.piece_slots(exact, piece as usize, k).unwrap()[at]), true)
            }
        }
    }
}

/// Puts `sticker` under the point where the tests click, as the core numbers it in a picture of `then`: with Jumble off by
/// the place where it is drawn, with Jumble on by itself.
fn put(run: &Run, kernel: &Kernel, then: &Then, sticker: u32) {
    let drawn = match &then.0 {
        Head::Retained(_) => then.says(kernel, sticker).1.unwrap(),
        Head::Jumbled(..) => sticker,
    };
    run.fake().place(550, 200, drawn as usize);
}

fn whole_kernel() -> Kernel {
    Kernel::load(&checkout().join("assets")).unwrap()
}

/// The answer to a click on `sticker` in the record's pane, asked until it is there.
fn clicked(run: &Run, ticket: u64) -> Value {
    run.fake().complete();
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        run.ok(unsafe { m6h_pick_record_poll(run.host, ticket) });
        let answer = run.answer();
        if at(&answer, &["state"]) != &text_val("pending") {
            return answer;
        }
        assert!(Instant::now() < until, "the click was never answered");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn click(run: &Run) -> u64 {
    let mut ticket = 0;
    run.ok(unsafe { m6h_pick_record_request(run.host, 550, 200, &mut ticket) });
    ticket
}

#[track_caller]
fn names(answer: &Value, kernel: &Kernel, position: i64, sticker: u32, then: &Then) {
    let (piece, slot, lattice) = then.says(kernel, sticker);
    let told = |key| at(answer, &[key]).clone();
    let number = |n: Option<i64>| n.map_or(Value::Null, Value::Int);
    assert_eq!(told("state"), text_val("ready"), "{}", answer.canonical());
    assert_eq!((told("position"), told("sticker")), (Value::Int(position), Value::Int(i64::from(sticker))));
    let stood = told("stood");
    assert_eq!((told("piece"), at(&stood, &["piece"])), (Value::Int(piece), &Value::Int(piece)), "{}", answer.canonical());
    assert_eq!(at(&stood, &["lattice"]), &Value::Bool(lattice), "{}", answer.canonical());
    assert_eq!(told("at"), number(slot.map(i64::from)), "{}", answer.canonical());
    let place = slot.map(|slot| kernel.slot_positions()[slot as usize] as i64);
    assert_eq!(told("place"), number(place), "{}", answer.canonical());
    // The piece's other stickers too.
    let list = |key| at(&stood, &[key]).as_array().map(|all| all.iter().map(|v| v.as_i64().unwrap() as u32).collect::<Vec<_>>());
    let slots = lattice.then(|| list("stickers").unwrap().iter().map(|&s| then.says(kernel, s).1.unwrap()).collect::<Vec<_>>());
    assert_eq!(list("slots"), slots, "{}", answer.canonical());
}

/// A sticker that is somewhere else in each of these states.
fn wanderer(kernel: &Kernel, states: &[Then]) -> u32 {
    let differs = |s: &u32| {
        let at: BTreeSet<_> = states.iter().map(|then| then.says(kernel, *s).1).collect();
        at.len() == states.len()
    };
    (0..SLOTS as u32).step_by(7).find(differs).expect("a sticker that each turn moves")
}

#[test]
fn a_click_on_an_earlier_state_names_the_piece_that_stood_there_then() {
    let run = Run::open("click-then", M6H_PUZZLE_JUMBLE_OFF, true);
    let kernel = whole_kernel();
    let mut states = vec![Then::now(&run)];
    for chord in ["KeyJ", "KeyK"] {
        run.press(chord);
        states.push(Then::now(&run));
    }
    let sticker = wanderer(&kernel, &states);
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    for position in [1, 0, 2, 1] {
        put(&run, &kernel, &states[position as usize], sticker);
        run.film_at(ID, position);
        run.wait_drawn(ID, i64::from(position));
        let answer = clicked(&run, click(&run));
        names(&answer, &kernel, i64::from(position), sticker, &states[position as usize]);
    }
}

#[test]
fn a_click_keeps_its_step_when_the_film_goes_on() {
    let run = Run::open("click-goes-on", M6H_PUZZLE_JUMBLE_OFF, true);
    let kernel = whole_kernel();
    let mut states = vec![Then::now(&run)];
    for chord in ["KeyJ", "KeyK"] {
        run.press(chord);
        states.push(Then::now(&run));
    }
    let sticker = wanderer(&kernel, &states);
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    put(&run, &kernel, &states[1], sticker);
    run.film_at(ID, 1);
    run.wait_drawn(ID, 1);

    // The film goes on after the click, and its next picture is on the screen before the answer is asked for.
    let ticket = click(&run);
    run.fake().complete();
    run.film_at(ID, 2);
    run.wait_drawn(ID, 2);
    names(&clicked(&run, ticket), &kernel, 1, sticker, &states[1]);

    put(&run, &kernel, &states[2], sticker);
    // The next picture is uploaded, but the frame that the solver sees and clicks on has the one before.
    let uploads = run.shim_mut().ref_prepares;
    run.film_at(ID, 0);
    let until = Instant::now() + Duration::from_secs(15);
    while run.shim_mut().ref_prepares == uploads {
        run.ok(unsafe { m6h_pump(run.host) });
        assert!(Instant::now() < until, "the next picture was never uploaded");
        std::thread::sleep(Duration::from_millis(2));
    }
    names(&clicked(&run, click(&run)), &kernel, 2, sticker, &states[2]);
}

#[test]
fn a_click_on_a_picture_that_is_gone_names_nothing() {
    let run = Run::open("click-gone", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.fake().place(550, 200, 42);
    run.wait_drawn(ID, 0);
    let ticket = click(&run);
    run.film_close(ID);
    let answer = clicked(&run, ticket);
    assert_eq!(at(&answer, &["state"]), &text_val("stale"), "{}", answer.canonical());
    for key in ["sticker", "piece", "place", "at", "stood"] {
        assert_eq!(at(&answer, &[key]), &Value::Null, "{key}: {}", answer.canonical());
    }
    assert_eq!(at(&answer, &["hit"]), &Value::Bool(false));
    // The last frame still has the old picture in it, until the next one is drawn: nothing can be asked of it.
    let mut ticket = 0;
    assert_eq!(unsafe { m6h_pick_record_request(run.host, 550, 200, &mut ticket) }, M6H_E_UNAVAILABLE);
    assert_eq!(run.error(), "That picture is no longer shown.");
    // A click in a live picture is not answered here, and keeps its own answer.
    let Head::Retained(now) = Then::now(&run).0 else { panic!("Jumble off") };
    run.fake().place(100, 200, 42);
    run.ok(unsafe { m6h_pick_request(run.host, 100, 200, &mut ticket) });
    run.fake().complete();
    assert_eq!(unsafe { m6h_pick_record_poll(run.host, ticket) }, M6H_E_INVALID_ARGUMENT);
    let mut live = M6hPick::default();
    run.ok(unsafe { m6h_pick_poll(run.host, ticket, &mut live) });
    assert_eq!((live.state, live.sticker, live.slot), (M6H_PICK_READY, now.labels()[42] as u32, 42));
}

/// A turn of the pinned menu.
fn menu_letter(cap: u32, item: u64) -> Value {
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
    let request = menu_request(&set, &order, item);
    let binding = Binding { request, cap, operation: Operation::MenuDirect, menu: Some(MenuPin { set, order }) };
    let Value::Object(mut fields) = binding.to_json() else { panic!("binding is an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

#[test]
fn a_click_on_an_earlier_jumbled_state_says_whether_the_piece_stood_on_the_lattice() {
    let run = Run::open("click-jumbled", M6H_PUZZLE_JUMBLE_ON, true);
    let kernel = whole_kernel();
    let mut states = vec![Then::now(&run)];
    // Two turns of the menu; the first one takes pieces off the lattice.
    for (cap, item) in [(57, 17), (3, 1)] {
        let revision = unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
        let Value::Object(mut twist) = menu_letter(cap, item) else { panic!("an object") };
        twist.insert("revision".to_owned(), revision);
        let turned = run.invoke("jumble.twist.menu", &Value::Object(twist));
        assert_eq!(at(&turned, &["status", "name"]), &text_val("committed"), "{}", turned.canonical());
        run.install();
        states.push(Then::now(&run));
    }
    let of = |state: &Then, want: fn(&(i64, Option<u32>, bool), u32) -> bool| {
        (0..SLOTS as u32).step_by(7).find(|&s| want(&state.says(&kernel, s), s))
    };
    let off = of(&states[1], |said, _| !said.2).expect("the turn leaves pieces off the lattice");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    for (position, state) in [(2, &states[1]), (3, &states[2]), (1, &states[0])] {
        run.film_at(ID, position);
        run.wait_drawn(ID, i64::from(position));
        for sticker in [off, 42] {
            put(&run, &kernel, state, sticker);
            names(&clicked(&run, click(&run)), &kernel, i64::from(position), sticker, state);
        }
    }
}

// ================================================================================================
// Never 4: No image of another solve or closed film stays on screen after view.close, reset,
// opening another solve, or solve-leaving undo (while move-undo keeps entry in immutable record).
// ================================================================================================

#[test]
fn never_4_closed_reset_other_solve_or_undo_leaves_no_stale_image() {
    // 4a: view.close removes image on very next frame and retires slots.
    let run = Run::open("never4-close", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    assert_eq!(run.frame().panes, 2);
    let close_r = run.invoke("view.close", &json::object([("view", text_val(ID))]));
    assert_eq!(at(&close_r, &["status", "name"]), &text_val("accepted"), "{}", close_r.canonical());
    let f = run.frame();
    assert_eq!((f.panes, f.held), (1, 0), "closed film pane must be left out immediately");
    run.confirm();
    assert_eq!(run.shim_mut().live_slots.len(), 0, "slots must be retired after view.close");

    // 4b: session.reset changes solve -> closes film and removes image from screen.
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    let rev = unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
    let reset_args = json::object([("session", at(&rev, &["session"]).clone()), ("confirm", Value::Bool(true))]);
    let reset = unsafe { (*run.host).turns_for_test().invoke("session.reset", reset_args).unwrap() };
    assert!(matches!(reset.status, c600_command::Status::Committed(_)));
    run.install();
    let f = run.frame();
    assert_eq!((f.panes, f.held), (1, 0), "reset must drop previous solve's record image");
    run.confirm();
    assert_eq!(run.shim_mut().live_slots.len(), 0);

    // 4c: Opening another solve (retire_session + start_session) drops previous solve's record image.
    run.press("KeyJ");
    let solve_now = {
        let q = br#"{"read":"solve.record","solve":2}"#;
        run.ok(unsafe { m6h_solve_read(run.host, q.as_ptr(), q.len()) });
        if run.answer().get("refused") == Some(&Value::Null) { 2 } else { 0 }
    };
    run.open_record(ID, &format!("record/{solve_now}"));
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    let other_folder = fresh_folder("never4-other-solve");
    unsafe {
        (*run.host).retire_session().unwrap();
        assert_eq!(run.shim_mut().live_slots.len(), 0, "retire_session must retire record slots");
        let gate = (*run.host).gate().unwrap();
        let kernel = Arc::new(c600_kernel::Kernel::load(&checkout().join("assets")).unwrap());
        let assets = checkout().join("assets");
        let menu = menu_path();
        let opening = Opening {
            kernel,
            exact: Box::new(move || c600_shell_host::preload::load_exact(&assets)),
            folder: &other_folder,
            menu_file: Path::new(&menu),
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let turns = Turns::create(opening, Puzzle::JumbleOff).unwrap();
        (*run.host).start_session(turns, &other_folder).unwrap();
    }
    run.install();
    let f = run.frame();
    assert_eq!((f.panes, f.held), (1, 0), "another solve must never show previous solve's image");
    let _ = std::fs::remove_dir_all(&other_folder);

    // 4d: Undo within same solve keeps undone entry in immutable record; undo that leaves solve (undoing reset/scramble) drops image.
    let run2 = Run::open("never4-undo", M6H_PUZZLE_JUMBLE_OFF, true);
    run2.press("KeyJ");
    let d1 = run2.live_digest();
    run2.press("KeyK");
    let d2 = run2.live_digest();
    run2.set_two_panes();
    run2.open_record(ID, "record/0");
    run2.bind_pane(1, ID);
    run2.film_at(ID, 2);
    run2.wait_drawn(ID, 2);
    // Move-undo takes away turn 2 from live head (live returns to d1), while entry 2 stays in immutable record/0.
    run2.press("Ctrl+KeyZ");
    assert_eq!(run2.live_digest(), d1);
    let st = run2.wait_drawn(ID, 2);
    assert_eq!(at(&st, &["drawn", "entry"]), &Value::Int(2));
    assert_eq!(at(&st, &["drawn", "digest"]), &text_val(&d2));

    // Now start a new solve via reset, open record/4 (or current solve), then undo the reset -> solve changes back -> film closes & image vanishes!
    let rev = unsafe { (*run2.host).turns_for_test().revision_ref().unwrap() };
    let reset_args = json::object([("session", at(&rev, &["session"]).clone()), ("confirm", Value::Bool(true))]);
    let reset = unsafe { (*run2.host).turns_for_test().invoke("session.reset", reset_args).unwrap() };
    assert!(matches!(reset.status, c600_command::Status::Committed(_)));
    run2.install();
    run2.open_record(ID, "record/4");
    run2.bind_pane(1, ID);
    run2.wait_drawn(ID, 0);
    // Undo the reset: solve returns to solve 0, so record/4's solve is gone -> film must close and leave screen!
    run2.press("Ctrl+KeyZ");
    let f = run2.frame();
    assert_eq!((f.panes, f.held), (1, 0), "undo leaving solve must remove record image from screen");
    run2.confirm();
    assert_eq!(run2.shim_mut().live_slots.len(), 0);
}

// ================================================================================================
// Never 5: Frame thread never waits for worker, replays a word, or makes a bundle;
// live frame is never held because earlier picture is not ready; fast walk skips intermediates.
// ================================================================================================

#[test]
fn never_5_frame_thread_never_waits_for_worker_or_holds_live() {
    let run = Run::open("never5", M6H_PUZZLE_JUMBLE_OFF, true);
    for chord in ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "Shift+KeyK"] {
        run.press(chord);
    }
    run.set_two_panes();
    run.open_record(ID, "record/0");

    // Hold the bundle worker on a barrier so it cannot finish while we call m6h_frame!
    let (gate, pass) = clock::Gate::new();
    let (tx, rx) = channel();
    let entered = Arc::new(AtomicBool::new(false));
    let entered_w = entered.clone();
    let main_thread = std::thread::current().id();
    unsafe {
        (*run.host).watch_past(Some(Arc::new(move || {
            if !entered_w.swap(true, Ordering::AcqRel) {
                let _ = tx.send(std::thread::current().id());
                pass.block();
            }
        })));
    }

    run.bind_pane(1, ID);
    let worker_tid = clock::recv_before(&rx, "bundle worker started");
    gate.wait_arrived("bundle worker held at gate");
    assert_ne!(worker_tid, main_thread, "bundle must build on worker thread, not frame thread");

    // While worker is blocked, m6h_frame MUST return immediately without holding the live pane!
    let f = gate.check_call("frame thread stalled waiting for worker", || run.frame());
    assert_eq!((f.held, f.panes), (0, 1), "live frame must draw alone while record image is not ready");

    // Queue positions 1, 2, 3, 4, 5 while worker is blocked on pos 0; worker must coalesce and skip intermediates!
    for p in 1..=5u32 {
        run.film_at(ID, p);
    }
    let stats_before = unsafe { (*run.host).past_stats() };
    gate.release("frame thread stalled waiting for worker");

    let st = run.wait_drawn(ID, 5);
    assert_eq!(at(&st, &["drawn", "position"]), &Value::Int(5));
    let stats_after = unsafe { (*run.host).past_stats() };
    // At most 2 builds (pos 0 already in-flight + coalesced pos 5), NEVER 6!
    assert!(
        stats_after.builds - stats_before.builds <= 2,
        "expected intermediate positions to be skipped, got {} builds",
        stats_after.builds - stats_before.builds
    );

    // RPH-04 case in never_5: an undo leaving the solve during a long replay never blocks the frame thread.
    check_undo_during_long_replay("never5-rph04");
}

// ================================================================================================
// Never 6: No leaked slot: after 200 position changes and 20 films at most 2 are held;
// after a lost device the image comes again from the kept bundle or is made anew.
// ================================================================================================

#[test]
fn never_6_slots_always_returned_and_device_loss_recovers() {
    let run = Run::open("never6", M6H_PUZZLE_JUMBLE_OFF, true);
    for chord in ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "Shift+KeyK"] {
        run.press(chord);
    }
    run.set_two_panes();

    // 200 position changes in one film
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    for i in 1..=200u32 {
        let pos = i % 6;
        run.film_at(ID, pos);
        if i % 10 == 0 {
            run.wait_drawn(ID, pos as i64);
        } else {
            run.frame();
            run.fake().complete();
        }
        assert!(run.shim_mut().live_slots.len() <= 2, "more than 2 slots held at step {i}");
    }
    run.wait_drawn(ID, 200 % 6);
    assert!(run.shim_mut().peak_slots <= 2, "peak slots exceeded 2: {}", run.shim_mut().peak_slots);
    run.film_close(ID);
    run.frame();
    run.confirm();
    assert_eq!(run.shim_mut().live_slots.len(), 0);

    // 20 films opened, drawn, and closed in sequence
    for k in 0..20u32 {
        run.open_record(ID, "record/0");
        run.bind_pane(1, ID);
        let pos = (k % 6) as u32;
        run.film_at(ID, pos);
        run.wait_drawn(ID, pos as i64);
        assert!(run.shim_mut().live_slots.len() <= 2);
        run.film_close(ID);
        run.frame();
        run.confirm();
        assert_eq!(run.shim_mut().live_slots.len(), 0, "leaked slot on film {k}");
    }
    assert!(run.shim_mut().peak_slots <= 2, "peak slots across 20 films: {}", run.shim_mut().peak_slots);

    // Device loss: old slots invalidated; after recover, image comes again cleanly on new device epoch.
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.film_at(ID, 3);
    let before = run.wait_drawn(ID, 3);
    let epoch_before = run.frame().device_epoch;
    run.fake().remove_device();
    assert_eq!(unsafe { m6h_frame(run.host, ptr::null_mut()) }, M6H_E_UNAVAILABLE);
    run.ok(unsafe { m6h_recover(run.host) });
    run.install();
    assert_eq!(run.shim_mut().live_slots.len(), 0);
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.film_at(ID, 3);
    let after = run.wait_drawn(ID, 3);
    let epoch_after = run.frame().device_epoch;
    assert!(epoch_after > epoch_before);
    assert_eq!(at(&after, &["drawn", "digest"]), at(&before, &["drawn", "digest"]));
    assert!(run.shim_mut().live_slots.len() <= 2);
}

// ================================================================================================
// Never 7: A pane with a live style, a filter or a preview cannot be bound to an earlier image
// ================================================================================================

#[test]
fn never_7_no_live_style_filter_or_preview_on_record_pane() {
    let run = Run::open("never7", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.open_record(ID, "record/0");
    let half = SIZE.0 / 2;

    // 7a: Pane with a live style slot (style 1) refused.
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 1));
    }
    assert_eq!(unsafe { m6h_set_pane_record(run.host, 1, ID.as_ptr(), ID.len()) }, M6H_E_INVALID_ARGUMENT);

    // 7b: Pane with a filter hide/dim style slot (style 2 with STYLE_HIDE_UNMARKED) refused.
    let mut filter_style = Sa2ViewStyle::new();
    filter_style.dim_mode = STYLE_HIDE_UNMARKED;
    unsafe {
        run.ok(m6h_set_view_style(run.host, 2, &filter_style));
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 2));
    }
    assert_eq!(unsafe { m6h_set_pane_record(run.host, 1, ID.as_ptr(), ID.len()) }, M6H_E_INVALID_ARGUMENT);

    // 7c: Pane with PANE_PREVIEW flag refused (before and after binding).
    let step = json::object([("kind", text_val("word")), ("moves", Value::Array(vec![Value::Int(1)]))]);
    let draft = json::object([("recipe", Value::Array(vec![step]))]);
    run.invoke("operation.preview", &json::object([("draft", draft)]));
    run.install();
    unsafe {
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 1, AFTER));
    }
    assert_eq!(unsafe { m6h_set_pane_record(run.host, 1, ID.as_ptr(), ID.len()) }, M6H_E_INVALID_ARGUMENT);

    // Clear preview flag, bind record, then attempt to add PANE_PREVIEW BEFORE upload completes -> refused!
    let release = Arc::new(AtomicBool::new(false));
    let release_w = release.clone();
    unsafe {
        run.ok(m6h_set_pane_flags(run.host, 1, 0));
        (*run.host).watch_past(Some(Arc::new(move || {
            let until = Instant::now() + Duration::from_secs(10);
            while !release_w.load(Ordering::Acquire) && Instant::now() < until {
                std::thread::yield_now();
            }
        })));
    }
    run.bind_pane(1, ID);
    assert_eq!(unsafe { m6h_set_pane_flags(run.host, 1, AFTER) }, M6H_E_INVALID_ARGUMENT);
    release.store(true, Ordering::Release);
    run.wait_drawn(ID, 0);
    // Also refused after upload, and inspect raw host-submitted flags BEFORE fake strips anything!
    assert_eq!(unsafe { m6h_set_pane_flags(run.host, 1, AFTER) }, M6H_E_INVALID_ARGUMENT);
    unsafe { run.ok(m6h_set_pane_flags(run.host, 0, AFTER)); }
    run.frame();
    let last_raw = run.shim_mut().raw_ref_frames.last().expect("raw reference frame captured").clone();
    assert_eq!(last_raw.len(), 2);
    // Live pane 0 carried AFTER before fake stripped it; record pane 1 carried style=0, flags=0, resource_set=0.
    assert_eq!(last_raw[0].0, 0);
    assert_eq!(last_raw[0].2 & PANE_PREVIEW, PANE_PREVIEW, "host must submit live preview flag untouched");
    assert_ne!(last_raw[1].0, 0);
    assert_eq!((last_raw[1].1, last_raw[1].2 & !PANE_ANTIPODE, last_raw[1].3), (0, 0, 0));

    // Returning pane 1 to live via empty name unlocks style/preview again.
    run.bind_pane(1, "");
    run.ok(unsafe { m6h_set_pane_flags(run.host, 1, AFTER) });
}

// ================================================================================================
// Repair regression tests for RPH-01 .. RPH-08 (each reproduces the exact counterexample)
// ================================================================================================

/// RPH-01: Confirm pos 0, seek to 1, upload & submit 1, seek back to 0 before confirming 1,
/// confirm 1, then leave selection at 0 and keep submitting/confirming: pos 0 MUST reappear.
#[test]
fn rph_01_seek_back_before_confirm_never_blanks_record_pane() {
    let run = Run::open("rph01", M6H_PUZZLE_JUMBLE_OFF, true);
    let d0 = run.live_digest();
    run.press("KeyJ");
    let d1 = run.live_digest();
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);

    let st0 = run.wait_drawn(ID, 0);
    assert_eq!(at(&st0, &["drawn", "digest"]), &text_val(&d0));

    // Seek to 1, wait until a frame with revision 1 is submitted (do NOT confirm it yet!).
    run.film_at(ID, 1);
    let until = Instant::now() + Duration::from_secs(10);
    let frame_of_1 = loop {
        let f = run.frame();
        let id = run.fake().submitted.len() as u64;
        run.fake().complete();
        if f.panes == 2 && run.fake().frame_reference(id, 1).unwrap().revision == 1 {
            break id;
        }
        assert!(Instant::now() < until, "pos 1 was never submitted");
        std::thread::sleep(Duration::from_millis(2));
    };

    // Seek back to 0 BEFORE confirming frame_of_1!
    run.film_at(ID, 0);

    // Now confirm frame_of_1: drawn truthfully reflects 1, and pos 0 MUST NOT be lost!
    assert!(run.fake().show(frame_of_1));
    let mut rows = vec![M6hPresented::default(); 32];
    let mut count = 0;
    run.ok(unsafe { m6h_read_presented(run.host, rows.as_mut_ptr(), 32, &mut count) });
    assert_eq!(at(&run.film_state(ID), &["drawn", "digest"]), &text_val(&d1));

    // Leave selection at 0 without seeking again: subsequent frames MUST draw and confirm pos 0!
    let back = run.wait_drawn(ID, 0);
    assert_eq!(at(&back, &["drawn", "position"]), &Value::Int(0));
    assert_eq!(at(&back, &["drawn", "digest"]), &text_val(&d0));
}

/// RPH-02: Returning a record pane to live must keep live picks refused over that rectangle
/// until a replacement frame without the record is confirmed.
#[test]
fn rph_02_unbind_blocks_live_pick_until_replacement_confirmed() {
    let run = Run::open("rph02", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);

    // Unbind pane 1 back to live and submit a 2-live-pane replacement frame WITHOUT confirming it.
    run.bind_pane(1, "");
    let f = run.frame();
    assert_eq!((f.panes, f.held), (2, 0));
    run.fake().complete();
    run.fake().place(550, 200, 17);

    // Screen still shows the confirmed record on the right: live pick MUST be refused!
    let mut ticket = 0;
    assert_eq!(
        unsafe { m6h_pick_request(run.host, 550, 200, &mut ticket) },
        M6H_E_UNAVAILABLE,
        "live pick accepted over unconfirmed replacement of a record pane"
    );

    // Once the replacement frame is confirmed, live picks work again.
    run.confirm();
    run.ok(unsafe { m6h_pick_request(run.host, 550, 200, &mut ticket) });
    run.fake().complete();
    let mut pick = M6hPick::default();
    run.ok(unsafe { m6h_pick_poll(run.host, ticket, &mut pick) });
    assert_eq!((pick.state, pick.hit, pick.slot), (M6H_PICK_READY, 1, 17));
}

/// RPH-03: Healthy-device refused recovery preserves film & slots; direct m6h_destroy retires live slots.
#[test]
fn rph_03_healthy_recover_and_destroy_never_abandon_slots() {
    let run = Run::open("rph03", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);
    assert_eq!(run.shim_mut().live_slots.len(), 1);

    // Healthy-device m6h_recover is refused and MUST NOT drop the film or abandon the live slot.
    assert_ne!(unsafe { m6h_recover(run.host) }, M6H_OK);
    let st = run.film_state(ID);
    assert_eq!(at(&st, &["view"]), &text_val(ID), "healthy recover must keep film open");
    assert_eq!(run.shim_mut().live_slots.len(), 1);
    run.film_close(ID);
    run.frame();
    run.confirm();
    assert_eq!(run.shim_mut().live_slots.len(), 0, "closing after healthy recover must retire slot");

    // Direct m6h_destroy with an active drawn film while retaining the shim MUST retire its slots!
    let shim = Box::into_raw(Box::new(Shim::new()));
    let assets = checkout().join("assets").to_str().unwrap().to_owned();
    let folder = fresh_folder("rph03-destroy");
    let mut host = ptr::null_mut();
    let table = base_table();
    let refs = ref_table();
    unsafe {
        assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
        (*shim).fake.complete();
        assert_eq!(m6h_pump(host), M6H_OK);
        assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
        assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
        assert_eq!(m6h_bind_references(host, &refs, size_of::<ReferenceFunctions>()), M6H_OK);
        let (f, m) = (folder.to_str().unwrap(), menu_path());
        assert_eq!(m6h_open_session(host, M6H_PUZZLE_JUMBLE_OFF, f.as_ptr(), f.len(), m.as_ptr(), m.len(), ptr::null(), 0, ptr::null_mut()), M6H_OK);
        for _ in 0..2 { (*shim).fake.complete(); assert_eq!(m6h_pump(host), M6H_OK); }
        let half = SIZE.0 / 2;
        assert_eq!(m6h_set_pane(host, 0, VIEW.0, 0, 0, half, SIZE.1, 0), M6H_OK);
        assert_eq!(m6h_set_pane(host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0), M6H_OK);
        let open = json::object([("view", text_val(ID)), ("source", json::object([("built_in", text_val("record/0"))]))]).canonical();
        let mut job = 0;
        assert_eq!(m6h_invoke(host, b"view.open".as_ptr(), 9, open.as_ptr(), open.len(), &mut job), M6H_OK);
        assert_eq!(m6h_film_open(host, ID.as_ptr(), ID.len()), M6H_OK);
        assert_eq!(m6h_set_pane_record(host, 1, ID.as_ptr(), ID.len()), M6H_OK);
        let until = Instant::now() + Duration::from_secs(10);
        while (*shim).live_slots.is_empty() {
            let mut fr = M6hFrame::default();
            assert_eq!(m6h_frame(host, &mut fr), M6H_OK);
            (*shim).fake.complete();
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!((*shim).live_slots.len(), 1);
        m6h_destroy(host);
        let remaining = (*shim).live_slots.len();
        drop(Box::from_raw(shim));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(remaining, 0, "m6h_destroy abandoned live reference slots");
    }
}

/// RPH-04 (also called by never_5): A posted undo leaving the solve during a long replay must NOT block
/// m6h_frame or m6h_read_presented while the replay worker delays exiting after stop.
fn check_undo_during_long_replay(tag: &str) {
    let run = Run::open(tag, M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    // Reset to enter solve 2, then open record/2 with watch_film holding exit for 1.5s after stop is set.
    let rev = unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
    let reset_args = json::object([("session", at(&rev, &["session"]).clone()), ("confirm", Value::Bool(true))]);
    let reset = unsafe { (*run.host).turns_for_test().invoke("session.reset", reset_args).unwrap() };
    assert!(matches!(reset.status, c600_command::Status::Committed(_)));
    run.install();
    run.set_two_panes();

    let open = json::object([("view", text_val(ID)), ("source", json::object([("built_in", text_val("record/2"))]))]);
    let r = run.invoke("view.open", &open);
    assert_eq!(at(&r, &["status", "name"]), &text_val("accepted"));

    let (started_tx, started_rx) = channel();
    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_film(Some(Arc::new(move |stop| {
            let _ = started_tx.send(());
            let limit = Instant::now() + clock::GUARD;
            while !stop.load(Ordering::Acquire) && Instant::now() < limit {
                std::thread::yield_now();
            }
            // Hold replay worker exit behind the gate until after m6h_frame and m6h_read_presented return.
            pass.block();
        })));
    }
    run.ok(unsafe { m6h_film_open(run.host, ID.as_ptr(), ID.len()) });
    clock::recv_before(&started_rx, "replay worker started");
    run.bind_pane(1, ID);

    // Post Ctrl+KeyZ (undo reset -> leaves solve 2 -> key worker drops film -> hits watch_film gate).
    let mut ticket = 0;
    run.ok(unsafe { m6h_key_post(run.host, b"Ctrl+KeyZ".as_ptr(), 9, 0, 0, 0, 0, &mut ticket) });
    gate.wait_arrived("key worker began dropping film");

    // While key worker is blocked joining replay worker, m6h_frame and m6h_read_presented MUST NOT wait!
    let f = gate.check_call("m6h_frame waited on key/replay worker", || run.frame());
    gate.did_not_wait("m6h_read_presented waited on key/replay worker", || run.confirm());
    run.ok(unsafe { m6h_key_drain(run.host) });

    assert_eq!((f.held, f.panes), (0, 1), "live frame must draw alone and exclude retired film");
}

#[test]
fn rph_04_frame_never_waits_for_posted_undo_and_replay_stop() {
    check_undo_during_long_replay("rph04");
}

/// RPH-05: m6h_views must not count a pane bound to a record on VIEW as live Global.
#[test]
fn rph_05_views_readout_excludes_record_pane_from_live_views() {
    let run = Run::open("rph05", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.ok(unsafe { m6h_open_local(run.host) });
    run.install();
    let half = SIZE.0 / 2;
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, LOCAL.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0));
    }
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);

    run.ok(unsafe { m6h_views(run.host) });
    let ans = run.answer();
    let views = at(&ans, &["views"]).as_array().unwrap();
    let drawn_of = |name: &str| {
        views
            .iter()
            .find(|v| v.get("view").and_then(Value::as_str) == Some(name))
            .and_then(|v| v.get("drawn"))
            .and_then(|v| match v {
                Value::Bool(b) => Some(*b),
                _ => None,
            })
    };
    assert_eq!(drawn_of("global"), Some(false), "record pane on VIEW must not mark global drawn: {views:?}");
    assert_eq!(drawn_of("local"), Some(true));
    assert_eq!(drawn_of(ID), Some(true));
}

/// RPH-06: A record pane bound to LOCAL must respect Local visibility (hide, resize, show).
#[test]
fn rph_06_record_bound_to_local_respects_local_visibility() {
    let run = Run::open("rph06", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.ok(unsafe { m6h_open_local(run.host) });
    run.install();
    let half = SIZE.0 / 2;
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, LOCAL.0, half as i32, 0, half, SIZE.1, 0));
    }
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);

    // Hide Local: record bound to Local must leave the composite frame and survive viewport shrink!
    run.ok(unsafe { m6h_set_view_visible(run.host, LOCAL.0, 0) });
    let f = run.frame();
    assert_eq!((f.panes, f.held), (1, 0), "hidden Local record pane must be omitted");
    run.fake().target_size = (half, SIZE.1);
    run.ok(unsafe { m6h_set_viewport(run.host, half, SIZE.1) });
    let f_resized = run.frame();
    assert_eq!((f_resized.panes, f_resized.held), (1, 0), "hidden Local record pane must not break resize");
    run.confirm();
    assert_eq!(run.film_state(ID).get("drawn"), Some(&Value::Null), "drawn must be null while Local hidden");

    // Restore viewport and show Local again -> record pane comes back and confirms.
    run.fake().target_size = SIZE;
    run.ok(unsafe { m6h_set_viewport(run.host, SIZE.0, SIZE.1) });
    run.ok(unsafe { m6h_set_view_visible(run.host, LOCAL.0, 1) });
    let restored = run.wait_drawn(ID, 0);
    assert_eq!(at(&restored, &["drawn", "position"]), &Value::Int(0));
}

/// RPH-07: Rapid alternating seeks while worker is held must not retain O(N) label snapshots.
#[test]
fn rph_07_rapid_seeks_bound_queued_memory_and_avoid_frame_thread_copies() {
    let run = Run::open("rph07", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    run.press("KeyK");
    run.set_two_panes();
    run.open_record(ID, "record/0");

    let release = Arc::new(AtomicBool::new(false));
    let release_w = release.clone();
    let (entered_tx, entered_rx) = channel();
    let once = Arc::new(AtomicBool::new(false));
    unsafe {
        (*run.host).watch_past(Some(Arc::new(move || {
            if !once.swap(true, Ordering::AcqRel) {
                let _ = entered_tx.send(());
                let until = Instant::now() + Duration::from_secs(15);
                while !release_w.load(Ordering::Acquire) && Instant::now() < until {
                    std::thread::yield_now();
                }
            }
        })));
    }
    run.bind_pane(1, ID);
    entered_rx.recv_timeout(Duration::from_secs(10)).expect("worker entered on pos 0");

    // Alternate pos 1 and pos 2 for 200 seeks without calling m6h_frame; track weak refs to Film.values!
    let mut weaks = Vec::new();
    let mut peak_alive = 0usize;
    for i in 0..200u32 {
        let pos = if i % 2 == 0 { 1 } else { 2 };
        run.film_at(ID, pos);
        if let Some(Picture::Labels(arc)) = unsafe { (*run.host).at(ID) } {
            weaks.push(Arc::downgrade(&arc));
            drop(arc);
        }
        // A picture that is a kept state itself is no copy of it.
        let alive = weaks.iter().filter(|w| w.strong_count() > 0).map(|w| w.as_ptr() as *const i32 as usize);
        let alive = alive.collect::<BTreeSet<_>>().len();
        peak_alive = peak_alive.max(alive);
    }
    release.store(true, Ordering::Release);
    let final_st = run.wait_drawn(ID, 2);
    assert_eq!(at(&final_st, &["drawn", "position"]), &Value::Int(2));
    let stats = unsafe { (*run.host).past_stats() };
    // Film itself holds 1 `values` buffer; worker mailbox holds at most 1 job (built from checkpoint, not Film.values!).
    eprintln!(
        "RPH07_PEAK peak_alive_label_snapshots={peak_alive} peak_jobs={} peak_bundles={} peak_queued_bytes={} bundle_bytes={} gpu_bytes={} slots={}",
        stats.peak_jobs, stats.peak_bundles, stats.peak_queued_bytes, stats.bundle_bytes, stats.gpu_bytes, stats.slots_held
    );
    assert!(peak_alive <= 2, "unbounded label snapshots retained across 200 quick seeks: {peak_alive}");
    assert!(stats.peak_jobs <= 1, "expected at most 1 waiting job, got {}", stats.peak_jobs);
    assert!(stats.peak_bundles <= 2, "expected at most 2 bundles, got {}", stats.peak_bundles);
}

/// RPH-08: Delayed confirmation beyond 256 submitted frames must still update `drawn` and emit `past`.
#[test]
fn rph_08_delayed_confirmations_survive_beyond_256_frames() {
    let run = Run::open("rph08", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    let d1 = run.live_digest();
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.wait_drawn(ID, 0);

    // Seek to 1, wait for frame carrying pos 1 to be submitted, complete & show it WITHOUT reading presentations!
    run.film_at(ID, 1);
    let until = Instant::now() + Duration::from_secs(10);
    let changed_id = loop {
        let f = run.frame();
        let id = run.fake().submitted.len() as u64;
        run.fake().complete();
        if f.panes == 2 && run.fake().frame_reference(id, 1).unwrap().revision == 1 {
            break id;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(run.fake().show(changed_id));

    // Submit 260 newer frames without calling m6h_read_presented.
    for _ in 0..260 {
        run.frame();
        run.fake().complete();
    }

    // Now read the queued confirmation (changed_id): `drawn` MUST update to pos 1!
    let mut rows = vec![M6hPresented::default(); 64];
    let mut count = 0;
    run.ok(unsafe { m6h_read_presented(run.host, rows.as_mut_ptr(), 64, &mut count) });
    assert!(count > 0);
    let st = run.film_state(ID);
    assert_eq!(at(&st, &["drawn", "position"]), &Value::Int(1), "delayed confirmation dropped after 256 frames");
    assert_eq!(at(&st, &["drawn", "digest"]), &text_val(&d1));
}

// ================================================================================================
// Labels & Poses end-to-end check + timing and bytes measurement for ANSWER.md
// ================================================================================================

#[test]
fn labels_and_poses_bundle_upload_and_bytes() {
    // 1. Labels (Jumble off): "show me the state after entry 1"
    let run = Run::open("measure-labels", M6H_PUZZLE_JUMBLE_OFF, true);
    run.press("KeyJ");
    let d1 = run.live_digest();
    run.press("KeyK");
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.film_at(ID, 1);
    let st = run.wait_drawn(ID, 1);
    assert_eq!(at(&st, &["drawn", "entry"]), &Value::Int(1));
    assert_eq!(at(&st, &["drawn", "digest"]), &text_val(&d1));
    let label_stats = unsafe { (*run.host).past_stats() };
    assert!(label_stats.slots_held <= 2);

    // 2. Poses (Jumble on): entry 1 is jumble.on (solved poses), entry 2 is a menu turn (posed)
    let jrun = Run::open("measure-poses", M6H_PUZZLE_JUMBLE_ON, true);
    let dj1 = jrun.live_digest();
    jrun.press("KeyJ");
    let dj2 = jrun.live_digest();
    assert_ne!(dj1, dj2);
    jrun.press("KeyK");
    jrun.set_two_panes();
    jrun.open_record(ID, "record/0");
    jrun.bind_pane(1, ID);
    jrun.film_at(ID, 2);
    let jst = jrun.wait_drawn(ID, 2);
    assert_eq!(at(&jst, &["drawn", "entry"]), &Value::Int(2));
    assert_eq!(at(&jst, &["drawn", "digest"]), &text_val(&dj2));
    let pose_stats = unsafe { (*jrun.host).past_stats() };
    assert!(pose_stats.slots_held <= 2);

    eprintln!(
        "PAST_METRICS labels: build_us={} upload_us={} bundle_bytes={} gpu_bytes={} slots={}; \
         poses: build_us={} upload_us={} bundle_bytes={} gpu_bytes={} slots={}",
        label_stats.last_build_ns / 1000,
        label_stats.last_upload_ns / 1000,
        label_stats.bundle_bytes,
        label_stats.gpu_bytes,
        label_stats.slots_held,
        pose_stats.last_build_ns / 1000,
        pose_stats.last_upload_ns / 1000,
        pose_stats.bundle_bytes,
        pose_stats.gpu_bytes,
        pose_stats.slots_held,
    );
}
