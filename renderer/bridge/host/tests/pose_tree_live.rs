//! Live pose-tree host integration tests: the eight "what must never happen" rules through `ShellHost`'s C API.
//!
//! Self-contained headless harness over `FakeCore` (no `#[path]`, no product window, no Windows-only code).

mod clock;

use std::collections::HashSet;
use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use std::{ptr, slice};

use c600_check::{Grant, Policy};
use c600_command::{FrameChain, FrameStamp, PresentedFrame, ShownPreview};
use c600_digest::{hex, sha256, sha256_hex};
use c600_jumble::model::NP;
use c600_jumble::q5::identity4;
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_module::{resolve, Entry, Files, HostPolicy, Identity, Manifest, ModuleSets};
use c600_names::{Names, Object};
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore, PoseArrays, PreparationInput};
use c600_run::provenance::{self, Author, Profile};
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::own_views::*;
use c600_shell_host::panels::pose_input::{
    collect_poses, tree_rows, PoseBudget, PoseInputRefusal, TreeFactor, MAX_DISTINCT_POSES,
};
use c600_shell_host::preload::load_exact;
use c600_shell_host::programs::{m6h_program_text, m6h_set_program};
use c600_shell_host::results::*;
use c600_shell_host::*;
use c600_tools::tool::{checker, contract};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

struct Shim {
    fake: FakeCore,
}

unsafe fn shim<'a>(ctx: *mut c_void) -> &'a mut Shim {
    unsafe { &mut *ctx.cast::<Shim>() }
}

fn code<T>(result: Result<T, c600_render::abi::Status>, write: impl FnOnce(T)) -> i32 {
    match result {
        Ok(value) => {
            write(value);
            c600_render::abi::Status::OK.0
        }
        Err(status) => status.0,
    }
}

unsafe fn write_json(
    status: c600_render::abi::Status,
    text: &str,
    buffer: *mut c_char,
    size: u32,
    out_size: *mut u32,
) -> i32 {
    let needed = text.len() + 1;
    unsafe { *out_size = needed as u32 };
    if buffer.is_null() || (size as usize) < needed {
        return c600_render::abi::Status::INVALID_ARGUMENT.0;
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

unsafe extern "C" fn abi_version() -> u32 {
    ABI_VERSION
}
unsafe extern "C" fn last_error_cb(ctx: *mut c_void, buffer: *mut c_char, size: u32) -> i32 {
    let text = unsafe { shim(ctx) }.fake.last_error();
    let n = text.len().min(size.saturating_sub(1) as usize);
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), n);
        *buffer.add(n) = 0;
    }
    c600_render::abi::Status::OK.0
}
unsafe extern "C" fn describe(ctx: *mut c_void, buffer: *mut c_char, size: u32, out_size: *mut u32) -> i32 {
    match unsafe { shim(ctx) }.fake.describe() {
        Ok(json) => unsafe { write_json(c600_render::abi::Status::OK, &json, buffer, size, out_size) },
        Err(status) => status.0,
    }
}
unsafe extern "C" fn engine_adopt(ctx: *mut c_void, image: *const Sa2EngineImage, out: *mut u64) -> i32 {
    let image = unsafe { &*image };
    if !sized::<Sa2EngineImage>(image.struct_size) || image.labels.is_null() {
        return c600_render::abi::Status::INVALID_ARGUMENT.0;
    }
    let n = image.pose_count as usize;
    let pose = (!image.pose_index.is_null()).then(|| unsafe {
        PoseArrays {
            pose_index: slice::from_raw_parts(image.pose_index, PIECES),
            poses: slice::from_raw_parts(image.poses, n * 16),
            pose_lattice: slice::from_raw_parts(image.pose_lattice, n),
        }
    });
    let view = EngineImage {
        revision: image.revision,
        labels: unsafe { slice::from_raw_parts(image.labels, SLOTS) },
        pose,
        digest: image.digest,
    };
    code(unsafe { shim(ctx) }.fake.engine_adopt(&view), |rev| unsafe { *out = rev })
}
unsafe extern "C" fn prepare(ctx: *mut c_void, row: *const Sa2Preparation, out: *mut u64) -> i32 {
    let row = unsafe { &*row };
    let input = unsafe {
        PreparationInput {
            command: row.command,
            view: row.view,
            view_generation: row.view_generation,
            publication_generation: row.publication_generation,
            device_epoch: row.device_epoch,
            base_revision: row.base_revision,
            visibility: slice::from_raw_parts(row.visibility, SLOTS),
            interaction: slice::from_raw_parts(row.interaction, SLOTS),
            instances: slice::from_raw_parts(row.instances, SLOTS),
            input_digest: row.input_digest,
        }
    };
    code(unsafe { shim(ctx) }.fake.prepare(&input), |t| unsafe { *out = t })
}
unsafe extern "C" fn poll_cb(ctx: *mut c_void, ticket: u64, out: *mut Sa2PollRow) -> i32 {
    code(unsafe { shim(ctx) }.fake.poll(ticket), |row| unsafe { *out = row })
}
unsafe extern "C" fn activate(ctx: *mut c_void, set: u64, digest: *const u8) -> i32 {
    let digest: [u8; 32] = unsafe { slice::from_raw_parts(digest, 32) }.try_into().unwrap();
    code(unsafe { shim(ctx) }.fake.activate(set, &digest), |()| ())
}
unsafe extern "C" fn cancel(ctx: *mut c_void, ticket: u64, reason: i32, by: u64) -> i32 {
    code(unsafe { shim(ctx) }.fake.cancel(ticket, reason, by), |()| ())
}
unsafe extern "C" fn retire(ctx: *mut c_void, set: u64) -> i32 {
    code(unsafe { shim(ctx) }.fake.retire(set), |()| ())
}
unsafe extern "C" fn frame_submit(ctx: *mut c_void, input: *const Sa2FrameInput, out: *mut u64) -> i32 {
    code(unsafe { shim(ctx) }.fake.frame_submit(unsafe { &*input }), |f| unsafe { *out = f })
}
unsafe extern "C" fn frame_reports(ctx: *mut c_void, rows: *mut Sa2FrameReport, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code(unsafe { shim(ctx) }.fake.frame_reports(rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn presented(ctx: *mut c_void, rows: *mut Sa2PresentedRow, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code(unsafe { shim(ctx) }.fake.presented(rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn pick_request(ctx: *mut c_void, frame: u64, x: u32, y: u32, out: *mut u64) -> i32 {
    code(unsafe { shim(ctx) }.fake.pick_request(frame, x, y), |t| unsafe { *out = t })
}
unsafe extern "C" fn pick_poll(ctx: *mut c_void, ticket: u64, out: *mut Sa2PickRow) -> i32 {
    code(unsafe { shim(ctx) }.fake.pick_poll(ticket), |r| unsafe { *out = r })
}
unsafe extern "C" fn recover(ctx: *mut c_void, buf: *mut c_char, size: u32, out_size: *mut u32) -> i32 {
    let (status, json) = unsafe { shim(ctx) }.fake.recover();
    unsafe { write_json(status, &json, buf, size, out_size) }
}
unsafe extern "C" fn counters(ctx: *mut c_void, out: *mut Sa2CounterValues) -> i32 {
    code(unsafe { shim(ctx) }.fake.counters(), |r| unsafe { *out = r })
}
unsafe extern "C" fn device_status(ctx: *mut c_void, out: *mut i32) -> i32 {
    let (status, reason) = unsafe { shim(ctx) }.fake.device_status();
    unsafe { *out = reason };
    status.0
}
unsafe extern "C" fn view_shape_set(ctx: *mut c_void, view: u64, shape: *const Sa2ViewShape) -> i32 {
    code(unsafe { shim(ctx) }.fake.view_shape_set(view, unsafe { shape.as_ref() }), |()| ())
}
unsafe extern "C" fn view_focus_set(ctx: *mut c_void, view: u64, focus: *const Sa2ViewFocus) -> i32 {
    code(unsafe { shim(ctx) }.fake.view_focus_set(view, unsafe { focus.as_ref() }), |()| ())
}
unsafe extern "C" fn view_layout_set(ctx: *mut c_void, view: u64, layout: *const Sa2ViewLayout) -> i32 {
    code(unsafe { shim(ctx) }.fake.view_layout_set(view, unsafe { layout.as_ref() }), |()| ())
}
unsafe extern "C" fn transform_set(
    ctx: *mut c_void,
    rev: u64,
    u: *const f32,
    v: *const f32,
    angle: f32,
    moving: *const u8,
    phase: f32,
) -> i32 {
    let moving = (!moving.is_null()).then(|| unsafe { slice::from_raw_parts(moving, PIECES) });
    let row = |p: *const f32| if p.is_null() { [0.0; 4] } else { unsafe { *p.cast::<[f32; 4]>() } };
    code(unsafe { shim(ctx) }.fake.transform_set(rev, &[row(u), row(v)], angle, moving, phase), |()| ())
}
unsafe extern "C" fn sticker_colours_set(ctx: *mut c_void, rgb: *const f32, count: u32) -> i32 {
    let table = if count == 0 { None } else { unsafe { rgb.cast::<StickerColours>().as_ref() } };
    code(unsafe { shim(ctx) }.fake.sticker_colours_set(table), |()| ())
}
unsafe extern "C" fn charts_set(ctx: *mut c_void, rev: u64, charts: *const u32, _count: u32) -> i32 {
    let charts = (!charts.is_null()).then(|| unsafe { slice::from_raw_parts(charts, SLOTS) });
    code(unsafe { shim(ctx) }.fake.charts_set(rev, charts), |()| ())
}
unsafe extern "C" fn scene_look_set(ctx: *mut c_void, look: *const Sa2SceneLook) -> i32 {
    code(unsafe { shim(ctx) }.fake.scene_look_set(unsafe { look.as_ref() }), |()| ())
}
unsafe extern "C" fn style_set(ctx: *mut c_void, rev: u64, bytes: *const u8, channel: u32) -> i32 {
    let bytes = (!bytes.is_null()).then(|| unsafe { slice::from_raw_parts(bytes, PIECES) });
    code(unsafe { shim(ctx) }.fake.style_set(rev, bytes, channel), |()| ())
}
unsafe extern "C" fn view_style_set(ctx: *mut c_void, slot: u32, style: *const Sa2ViewStyle) -> i32 {
    code(unsafe { shim(ctx) }.fake.view_style_set(slot, unsafe { style.as_ref() }), |()| ())
}
unsafe extern "C" fn frame_submit_panes(
    ctx: *mut c_void,
    input: *const Sa2FrameInput,
    panes: *const Sa2Pane,
    count: u32,
    out: *mut u64,
) -> i32 {
    let panes = unsafe { slice::from_raw_parts(panes, count as usize) };
    code(unsafe { shim(ctx) }.fake.frame_submit_panes(unsafe { &*input }, panes), |f| unsafe { *out = f })
}
unsafe extern "C" fn frame_panes(ctx: *mut c_void, frame: u64, rows: *mut Sa2PaneRow, cap: u32, out: *mut u32) -> i32 {
    let rows = unsafe { slice::from_raw_parts_mut(rows, cap as usize) };
    code(unsafe { shim(ctx) }.fake.frame_panes(frame, rows), |n| unsafe { *out = n as u32 })
}
unsafe extern "C" fn status_style_set(ctx: *mut c_void, style: *const Sa2StatusStyle) -> i32 {
    code(unsafe { shim(ctx) }.fake.status_style_set(unsafe { style.as_ref() }), |()| ())
}
unsafe extern "C" fn status_drawn(ctx: *mut c_void, pane: u32, words: *mut u32, count: u32) -> i32 {
    let words = unsafe { slice::from_raw_parts_mut(words, count as usize) };
    code(unsafe { shim(ctx) }.fake.status_drawn(pane, words), |()| ())
}
unsafe extern "C" fn view_pan_set(ctx: *mut c_void, view: u64, dx: i32, dy: i32) -> i32 {
    code(unsafe { shim(ctx) }.fake.view_pan_set(view, dx, dy), |()| ())
}

fn core_functions() -> CoreFunctions {
    CoreFunctions {
        abi_version,
        last_error: last_error_cb,
        describe,
        engine_adopt,
        prepare,
        poll: poll_cb,
        activate,
        cancel,
        retire,
        frame_submit,
        frame_reports,
        presented,
        pick_request,
        pick_poll,
        recover,
        counters,
        device_status,
        view_shape_set,
        style_set,
        view_style_set,
        frame_submit_panes,
        frame_panes,
        view_focus_set,
        view_layout_set,
        transform_set,
        sticker_colours_set,
        scene_look_set,
        charts_set,
        status_style_set,
        status_drawn,
        view_pan_set,
    }
}

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn menu_ia_path() -> String {
    checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().unwrap().to_owned()
}

fn fresh(name: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-tree-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder.to_str().unwrap().to_owned()
}

fn models() -> &'static (Arc<Kernel>, Arc<Exact>, Arc<Menu>, Names) {
    static MODELS: OnceLock<(Arc<Kernel>, Arc<Exact>, Arc<Menu>, Names)> = OnceLock::new();
    MODELS.get_or_init(|| {
        let assets = checkout().join("assets");
        let kernel = Arc::new(Kernel::load(&assets).expect("kernel"));
        let exact = load_exact(&assets).expect("exact");
        let bytes = std::fs::read(menu_ia_path()).expect("menu file");
        let doc = json::parse(&bytes).expect("menu json");
        let menu = Arc::new(Menu::from_record(&exact, doc.get("menu").unwrap()).expect("menu"));
        let names = Names::new(kernel.clone(), exact.clone()).expect("names");
        (kernel, exact, menu, names)
    })
}

fn read_text(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buf = vec![0u8; size as usize];
    assert_eq!(call(buf.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buf.pop(), Some(0));
    String::from_utf8(buf).expect("UTF-8")
}

struct HostRun {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: String,
}

impl HostRun {
    fn open(name: &str, puzzle: u32) -> HostRun {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface((640, 480)) }));
        let assets = checkout().join("assets").to_str().unwrap().to_owned();
        let mut host = ptr::null_mut();
        let code = unsafe { m6h_create(&core_functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = HostRun { shim, host, folder: fresh(name) };
        unsafe {
            run.ok(m6h_set_viewport(host, 640, 480));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
            let menu = menu_ia_path();
            run.ok(m6h_open_session(
                host,
                puzzle,
                run.folder.as_ptr(),
                run.folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
            run.ok(m6h_pump(host));
        }
        run
    }

    fn error(&self) -> String {
        read_text(|b, s, o| unsafe { m6h_last_error(self.host, b, s, o) })
    }

    fn answer(&self) -> Value {
        let txt = read_text(|b, s, o| unsafe { m6h_answer(self.host, b, s, o) });
        json::parse(txt.as_bytes()).expect("json answer")
    }

    fn ok(&self, c: i32) {
        assert_eq!(c, M6H_OK, "host error: {}", self.error());
    }

    fn twist(&self, cap: u32, item: u64) {
        self.turns().twist_letter(cap, item).expect("twist_letter");
        unsafe { self.ok(m6h_pump(self.host)) };
    }

    /// One step back or forth: `way` is `undo` or `redo`.
    fn step(&self, way: &str) {
        let mut latest = 0;
        self.ok(unsafe { m6h_receipts(self.host, 0, &mut latest) });
        let receipts = self.answer();
        let newest = receipts.get("receipts").and_then(Value::as_array).and_then(|all| all.last()).expect("a receipt");
        let hint = newest.get("history").and_then(|all| all.get("mechanical")?.get(way)).expect("a hint").clone();
        let (row, args) = (format!("session.{way}"), json::object([("hint", hint)]));
        let receipt = self.turns().invoke(&row, args).expect(way);
        assert!(matches!(receipt.status, c600_command::Status::Committed(_)), "{way}: {:?}", receipt.status);
        unsafe { self.ok(m6h_pump(self.host)) };
    }

    fn commit_word(&self, pairs: &[(u32, u64)], post: &str, seq: &mut u64) {
        let turns = self.turns();
        let pin = turns.pinned_menu().unwrap();
        let letters: Vec<Value> = pairs
            .iter()
            .map(|&(cap, item)| {
                let req = String::from_utf8_lossy(&c600_kernel::request::menu_request(&pin.identity, &pin.order, item))
                    .into_owned();
                json::object([
                    ("cap", Value::Int(cap as i64)),
                    (
                        "letter",
                        json::object([
                            ("request", Value::String(req)),
                            ("operation", json::object([("kind", Value::String("menu_direct".into()))])),
                            (
                                "menu",
                                json::object([
                                    ("set", Value::String(pin.identity.clone())),
                                    ("order", Value::String(pin.order.clone())),
                                ]),
                            ),
                        ]),
                    ),
                ])
            })
            .collect();
        let word = Value::Array(letters);
        let draft = json::object([("draft", json::object([("letters", word.clone())]))]);
        let prev_rec = turns.invoke("operation.preview", draft).expect("operation.preview");
        assert!(
            matches!(prev_rec.status.name(), "accepted" | "completed" | "running"),
            "operation.preview status: {:?}",
            prev_rec.status
        );
        let pending = clock::wait_until("the word's preview", || {
            turns.run_jobs().expect("preview job");
            turns.pending().ok_or("computing")
        });
        *seq += 1;
        let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
        let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: *seq };
        let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
        assert_eq!(turns.present(&frame).expect("present preview"), Some(pending.id));
        let args = json::object([
            ("letters", word),
            ("preview", Value::Int(pending.id as i64)),
            ("orbits", Value::Array(vec![])),
            ("post", Value::String(post.to_owned())),
            ("revision", turns.revision_ref().unwrap()),
        ]);
        let receipt = turns.invoke("jumble.word.commit", args).expect("jumble.word.commit");
        assert_eq!(receipt.status.name(), "committed", "word commit status: {:?}", receipt.status);
    }

    fn turns(&self) -> &mut turns::Turns {
        unsafe { (*self.host).turns_for_test() }
    }

    fn ask_pose_tree(&self, piece: &str, right: bool) -> Result<u64, String> {
        let mut job = 0u64;
        let c = unsafe { m6h_own_view_pose_tree(self.host, piece.as_ptr(), piece.len(), u32::from(right), &mut job) };
        if c == M6H_OK {
            Ok(job)
        } else {
            Err(self.error())
        }
    }

    fn own_view_status(&self) -> u64 {
        let mut change = 0u64;
        self.ok(unsafe { m6h_own_view_status(self.host, &mut change) });
        change
    }

    fn own_view_read(&self) -> Value {
        self.ok(unsafe { m6h_own_view_read(self.host) });
        self.answer()
    }

    fn own_view_drawing(&self, gen: u64) -> Result<Value, String> {
        let c = unsafe { m6h_own_view_drawing(self.host, gen) };
        if c == M6H_OK {
            Ok(self.answer())
        } else {
            Err(self.error())
        }
    }

    fn own_view_pick(&self, gen: u64, row: u32) -> Result<Value, String> {
        let c = unsafe { m6h_own_view_pick(self.host, gen, row) };
        if c == M6H_OK {
            Ok(self.answer())
        } else {
            Err(self.error())
        }
    }

    fn jobs(&self) -> Value {
        self.ok(unsafe { m6h_jobs(self.host) });
        self.answer()
    }

    fn cancel_job(&self, owner: u32, job: u64) -> (bool, Value) {
        let mut out = 0u32;
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut out) });
        (out != 0, self.answer())
    }

    fn wait_pose_tree(&self, job: u64) -> Value {
        clock::wait_until(&format!("the end of the pose tree job {job}"), || {
            let _ = self.own_view_status();
            let read = self.own_view_read();
            let ended = read.get("run").and_then(Value::as_object).is_some_and(|run| {
                run.get("job").and_then(Value::as_i64) == Some(job as i64)
                    && run.get("status").and_then(Value::as_str) != Some("running")
            });
            if ended { Ok(read) } else { Err(read.canonical()) }
        })
    }

    fn open_durable(name: &str) -> HostRun {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface((640, 480)) }));
        let assets = checkout().join("assets").to_str().unwrap().to_owned();
        let mut host = ptr::null_mut();
        let code = unsafe { m6h_create(&core_functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let folder = fresh(name);
        let run = HostRun { shim, host, folder: folder.clone() };
        unsafe {
            run.ok(m6h_set_viewport(host, 640, 480));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run.lifecycle_new(&folder);
        run
    }

    fn lifecycle_new(&self, folder: &str) {
        let req = json::object([
            ("row", Value::String("session.new".into())),
            (
                "args",
                json::object([
                    ("session", Value::String(folder.to_owned())),
                    ("menu", Value::String(menu_ia_path())),
                    ("puzzle", Value::String("jumble-on".into())),
                    ("confirm", Value::Bool(true)),
                ]),
            ),
        ])
        .canonical();
        unsafe {
            self.ok(m6h_lifecycle(self.host, req.as_ptr(), req.len()));
            self.ok(m6h_pump(self.host));
        }
    }

    fn switch_to_fresh_jumbled(&mut self, name: &str) {
        self.folder = fresh(name);
        self.lifecycle_new(&self.folder);
    }
}

impl Drop for HostRun {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

fn first_jumble_item(cap: usize) -> (usize, Twist) {
    let (_, exact, menu, _) = models();
    let tws = menu.for_cap(exact, cap).unwrap();
    let idx = (0..tws.len()).find(|&i| tws[i].kidx.is_none()).unwrap();
    (idx, tws[idx].clone())
}

fn piece_in_cap(cap: usize) -> usize {
    let (_, exact, _, _) = models();
    (0..NP).find(|&p| exact.model.in_sig(p, cap)).unwrap()
}

fn piece_outside_cap(cap: usize) -> usize {
    let (_, exact, _, _) = models();
    (0..NP).find(|&p| !exact.model.in_sig(p, cap)).unwrap()
}

/// Never 1: a tree of another solve, piece, side or state than the one named.
#[test]
fn never_wrong_solve_piece_side_or_state() {
    let (_, exact, menu, names) = models();
    let run = HostRun::open("never1", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, j1_tw) = first_jumble_item(0);
    run.twist(0, j1_idx as u64);

    let p_in = piece_in_cap(0);
    let p_out = piece_outside_cap(0);
    let p_in_name = names.display(Object::Piece(p_in)).expect("written piece name");
    let p_out_name = names.display(Object::Piece(p_out)).expect("written piece name");

    // Oracle for p_in left and right after one jumble twist.
    let solved = State::new(Some(menu.clone()));
    let trace_in = collect_poses(exact, p_in, &[j1_tw], &solved, PoseBudget::unlimited()).unwrap();
    let oracle_left = tree_rows(exact, &trace_in, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let oracle_right = tree_rows(exact, &trace_in, TreeFactor::Right, PoseBudget::unlimited()).unwrap();

    // Ask by written name (left by default).
    let job_l = run.ask_pose_tree(&p_in_name, false).expect("left tree job");
    let read_l = run.wait_pose_tree(job_l);
    let gen_l = read_l.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw_l = run.own_view_drawing(gen_l).unwrap();
    assert_eq!(draw_l.get("rows").and_then(Value::as_i64), Some(oracle_left.drawing().0.len() as i64));
    assert_eq!(draw_l.get("entry").and_then(Value::as_str), Some(format!("{p_in_name} (left)").as_str()));
    let pick_l = run.own_view_pick(gen_l, 0).unwrap();
    assert_eq!(pick_l.get("target").unwrap().get("id").and_then(Value::as_i64), Some(p_in as i64));

    // Ask for right side of the same piece: distinct row count (3 vs 2).
    let job_r = run.ask_pose_tree(&p_in_name, true).expect("right tree job");
    let read_r = run.wait_pose_tree(job_r);
    let gen_r = read_r.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw_r = run.own_view_drawing(gen_r).unwrap();
    assert_eq!(draw_r.get("rows").and_then(Value::as_i64), Some(oracle_right.drawing().0.len() as i64));
    assert_eq!(draw_r.get("entry").and_then(Value::as_str), Some(format!("{p_in_name} (right)").as_str()));

    // Ask for another piece (untouched by cap 0 twist: 1 row at height 0).
    let job_out = run.ask_pose_tree(&p_out_name, false).expect("other piece job");
    let read_out = run.wait_pose_tree(job_out);
    let gen_out = read_out.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw_out = run.own_view_drawing(gen_out).unwrap();
    assert_eq!(draw_out.get("rows").and_then(Value::as_i64), Some(1));

    // Advance state: earlier drawing becomes stale, never shown as current for the new state.
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let other_idx = (1..tws0.len()).find(|&i| *tws0[i].matrix != identity4() && tws0[i].kidx.is_some()).unwrap();
    run.twist(0, other_idx as u64);
    let _ = run.own_view_status();
    let stale_read = run.own_view_read();
    let stale_msg = stale_read.get("drawing").unwrap().get("stale").and_then(Value::as_str);
    assert!(stale_msg.is_some(), "drawing must be marked stale after state changes: {}", stale_read.canonical());
}

/// Never 1 again: a tree with a turn that the solve went back from. A solve with undone and redone turns, one of them
/// on a branch that it left, has the tree of the turns that stand, as another solve that made those alone and as the
/// independent computation from the solved puzzle have it. All turns are of one cap, where a wrong tree would come out
/// too: any of them may follow any other.
#[test]
fn never_an_undone_turn_in_the_tree() {
    let (_, exact, menu, _) = models();
    let items = menu.for_cap(exact, 0).unwrap();
    let first = first_jumble_item(0).0;
    let others = (1..items.len()).filter(|&i| i != first && *items[i].matrix != identity4());
    let [left, second, third, undone] = others.take(4).collect::<Vec<_>>().try_into().unwrap();

    let run = HostRun::open("back-and-forth", M6H_PUZZLE_JUMBLE_ON);
    let turn = |item: usize| run.twist(0, item as u64);
    turn(first);
    turn(left);
    ["undo", "undo", "redo"].iter().for_each(|way| run.step(way));
    [second, third, undone].into_iter().for_each(turn);
    ["undo", "redo", "undo"].iter().for_each(|way| run.step(way));

    let stand = [first, second, third];
    let straight = HostRun::open("straight", M6H_PUZZLE_JUMBLE_ON);
    stand.iter().for_each(|&item| straight.twist(0, item as u64));

    let (piece, solved) = (piece_in_cap(0), State::new(Some(menu.clone())));
    let oracle = |turns: &[usize], factor| {
        let word: Vec<Twist> = turns.iter().map(|&item| items[item].clone()).collect();
        let trace = collect_poses(exact, piece, &word, &solved, PoseBudget::unlimited()).unwrap();
        let tree = tree_rows(exact, &trace, factor, PoseBudget::unlimited()).unwrap();
        (tree.drawing().0.len(), tree.drawing().1.to_vec())
    };
    for (right, factor) in [(false, TreeFactor::Left), (true, TreeFactor::Right)] {
        let [drawn, wanted] = [&run, &straight].map(|run| {
            let read = run.wait_pose_tree(run.ask_pose_tree(&piece.to_string(), right).expect("a tree's job"));
            let drawing = read.get("drawing").and_then(|drawing| drawing.get("generation")).and_then(Value::as_i64);
            run.own_view_drawing(drawing.unwrap_or_else(|| panic!("no tree: {}", read.canonical())) as u64).unwrap()
        });
        for part in ["entry", "layout", "rows", "marks", "edges", "unplaced_rows", "unplaced_edges", "coverage"] {
            assert_eq!(drawn.get(part).expect(part), wanted.get(part).expect(part), "{part}, right: {right}");
        }
        assert_eq!(drawn.get("coverage"), Some(&Value::Null), "the whole history");
        let (rows, edges) = oracle(&stand, factor);
        assert_eq!(drawn.get("rows").and_then(Value::as_i64), Some(rows as i64));
        let pair = |edge: &Value| [0, 1].map(|at| edge.as_array().unwrap()[at].as_i64().unwrap() as usize);
        assert_eq!(drawn.get("edges").and_then(Value::as_array).unwrap().iter().map(pair).collect::<Vec<_>>(), edges);
        assert_ne!(oracle(&[first, left, second, third], factor), (rows, edges), "the left turn would be seen");
    }
}

/// Never 2: an answer after a switch of the solve that is drawn in the next one.
#[test]
fn never_answer_after_solve_switch_in_next() {
    let mut run = HostRun::open_durable("never2-a");
    let ((gate, pass), ends) = (clock::Gate::new(), clock::ThreadEnds::new());
    let mark = ends.mark();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            mark();
            pass.block();
        })));
    }
    let job1 = run.ask_pose_tree("0", false).expect("job1 starts");
    gate.wait_arrived("worker entered job1");

    // Switch to solve 2 while job1 is still running on solve 1; the switch must not wait for job1.
    gate.did_not_wait("solve switch waited for pose tree worker", || {
        run.switch_to_fresh_jumbled("never2-b");
    });
    // Only now is there an answer of solve 1 that could come into solve 2.
    ends.wait("job1's worker ends");
    unsafe { run.ok(m6h_pump(run.host)) };

    let _ = run.own_view_status();
    let read2 = run.own_view_read();
    assert_eq!(read2.get("drawing"), Some(&Value::Null), "solve 1 drawing leaked into solve 2: {}", read2.canonical());
    assert_eq!(read2.get("run"), Some(&Value::Null), "solve 1 run leaked into solve 2: {}", read2.canonical());
    let jobs2 = run.jobs();
    let live = jobs2.get("jobs").and_then(Value::as_array).unwrap();
    assert!(
        live.iter().all(|j| j.get("job").and_then(Value::as_i64) != Some(job1 as i64)),
        "solve 1 job listed in solve 2"
    );

    // Also verify an already-completed (unpolled) answer from solve 2 never leaks into solve 3.
    let _job2 = run.ask_pose_tree("0", false).expect("job2 starts");
    // No call of the host's comes between: each one would take the answer.
    ends.wait("job2's worker ends");
    run.switch_to_fresh_jumbled("never2-c");
    let _ = run.own_view_status();
    let read3 = run.own_view_read();
    assert_eq!(read3.get("drawing"), Some(&Value::Null), "solve 2 drawing leaked into solve 3: {}", read3.canonical());
    assert_eq!(read3.get("run"), Some(&Value::Null), "solve 2 run leaked into solve 3: {}", read3.canonical());
}

/// Never 3: a cut history drawn as a whole one.
#[test]
fn never_cut_history_drawn_as_whole() {
    let (_, exact, menu, _) = models();
    let run = HostRun::open("never3", M6H_PUZZLE_JUMBLE_ON);
    // Commit MAX_PREFIXES (4,096) turns via jumble.word.commit in chunks so history exceeds MAX_PREFIXES - 1 (4,095).
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let r_idx = (1..tws0.len()).find(|&i| tws0[i].kidx.is_some() && *tws0[i].matrix != identity4()).unwrap();
    let r_inv = (1..tws0.len())
        .find(|&i| c600_jumble::q5::matmul(&tws0[i].matrix, &tws0[r_idx].matrix) == identity4())
        .unwrap();
    // Commit 2,048 pairs (= 4,096 turns) using jumble.word.commit via 8 words of 512 turns.
    let pairs_512: Vec<(u32, u64)> = (0..512).map(|k| (0, if k % 2 == 0 { r_idx } else { r_inv } as u64)).collect();
    let post = run.turns().head().unwrap().digest();
    let mut seq = 0u64;
    for _ in 0..8 {
        run.commit_word(&pairs_512, &post, &mut seq);
    }
    unsafe { run.ok(m6h_pump(run.host)) };

    let piece = piece_in_cap(0);
    let job = run.ask_pose_tree(&piece.to_string(), false).expect("cut pose tree job");
    let read = run.wait_pose_tree(job);
    let gen = read.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw = run.own_view_drawing(gen).unwrap();
    let coverage = draw.get("coverage").expect("coverage field");
    assert!(coverage.as_object().is_some(), "cut history drawn as whole (coverage is null): {}", draw.canonical());
    assert_eq!(coverage.get("incomplete").and_then(Value::as_i64), Some(1));
    let stated = coverage.get("stated").and_then(Value::as_str).unwrap_or("");
    assert!(stated.contains("4095") && stated.contains("4096"), "coverage stated did not report cut: {stated}");
    // There must be an incomplete end mark anchored on a complete pose, and pickable.
    let marks = draw.get("marks").and_then(Value::as_array).unwrap();
    let end_mark = marks.iter().find(|m| m.as_array().unwrap()[5].as_str() == Some("incomplete"));
    assert!(end_mark.is_some(), "missing incomplete end mark in cut drawing");
    let end_row = end_mark.unwrap().as_array().unwrap()[0].as_i64().unwrap() as u32;
    let picked = run.own_view_pick(gen, end_row).unwrap();
    assert_eq!(picked.get("status").and_then(Value::as_str), Some("incomplete"));

    // Also verify TreeData itself refuses height_record_value() when cut.
    let solved = State::new(Some(menu.clone()));
    let trace = collect_poses(exact, piece, &[tws0[r_idx].clone()], &solved, PoseBudget::unlimited()).unwrap();
    let mut tree = tree_rows(exact, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    tree.mark_history_cut(1, false);
    assert!(matches!(tree.height_record_value(), Err(PoseInputRefusal::HistoryCut { .. })));
}

/// Never: a tree that was refused is told as cancelled, because the solve closed before anybody had asked for the answer.
#[test]
fn never_a_refused_tree_told_as_cancelled_when_its_solve_closes() {
    let mut run = HostRun::open_durable("refused-a");
    let ends = clock::ThreadEnds::new();
    let mark = ends.mark();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            mark();
            panic!("on purpose")
        })));
    }
    let job = run.ask_pose_tree("0", false).expect("the job starts");
    // Only the worker's own end is waited for: nothing that is asked of the host here may take the answer.
    ends.wait("the worker that fails");
    run.switch_to_fresh_jumbled("refused-b");
    let (record, why) = view_result(run.host, job).expect("the end of the job");
    assert_eq!(record.status, M6H_VIEW_STATUS_REFUSED);
    let code = json::parse(why.as_bytes()).unwrap().get("code").and_then(Value::as_str).unwrap().to_owned();
    assert_eq!(code, "pose_input:engine_error", "{why}");
}

/// Never 4: a request without an answer, or with two.
#[test]
fn never_zero_or_two_answers_per_request() {
    let run = HostRun::open("never4", M6H_PUZZLE_JUMBLE_ON);
    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass.block();
        })));
    }

    // 1. Running job listed in ShellHost::jobs under M6H_JOB_VIEW ("view") and cancelled by m6h_job_cancel.
    let j1 = run.ask_pose_tree("0", false).expect("j1");
    gate.wait_arrived("j1 running");
    let listed = run.jobs();
    let jobs_arr = listed.get("jobs").and_then(Value::as_array).unwrap();
    assert!(
        jobs_arr.iter().any(|j| j.get("owner").and_then(Value::as_str) == Some("view")
            && j.get("job").and_then(Value::as_i64) == Some(j1 as i64)
            && j.get("state").and_then(Value::as_str) == Some("running")),
        "j1 not listed as running view job: {}",
        listed.canonical()
    );

    // 2. Waiting job replaces waiting job; cancel stops waiting job immediately; running job still winds down.
    let j2 = run.ask_pose_tree("1", false).expect("j2");
    let j3 = run.ask_pose_tree("2", false).expect("j3");
    let (cancelled_j3, _) = run.cancel_job(M6H_JOB_VIEW, j3);
    assert!(cancelled_j3, "waiting j3 should cancel immediately");
    let (cancelled_j3_again, _) = run.cancel_job(M6H_JOB_VIEW, j3);
    assert!(!cancelled_j3_again, "cancelled j3 must not cancel twice");
    let _ = j2; // j2 was replaced by j3

    // Release j1 (already replaced), then submit j4 and let it finish cleanly.
    gate.open();
    unsafe { (*run.host).watch_pose_trees(None) };
    let j4 = run.ask_pose_tree("0", false).expect("j4");
    let read4 = run.wait_pose_tree(j4);
    assert_eq!(read4.get("run").unwrap().get("job").and_then(Value::as_i64), Some(j4 as i64));
    assert_eq!(read4.get("run").unwrap().get("status").and_then(Value::as_str), Some("completed"));
    assert_eq!(read4.get("run").unwrap().get("view").and_then(Value::as_str), Some("drawn"));

    // Invalid piece name is refused immediately and leaves no dangling job.
    assert!(run.ask_pose_tree("not-a-piece", false).is_err());
    let live_after = run.jobs();
    assert!(live_after.get("jobs").and_then(Value::as_array).unwrap().is_empty());
}

/// Never 5: a full or slow computation that holds the frame, the exit or a press.
#[test]
fn never_holds_frame_exit_or_press() {
    let run = HostRun::open("never5", M6H_PUZZLE_JUMBLE_ON);
    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass.block();
        })));
    }

    let _job = gate.check_call("submit blocked", || run.ask_pose_tree("0", false).expect("submit"));
    gate.wait_arrived("worker entered");

    // Frame does not wait.
    gate.check_call("frame held by pose tree", || {
        let mut frame = M6hFrame::default();
        run.ok(unsafe { m6h_frame(run.host, &mut frame) });
    });

    // Status poll does not wait.
    gate.check_call("status held", || {
        let _ = run.own_view_status();
    });

    // Press does not wait.
    gate.check_call("press held", || {
        let chord = "KeyJ";
        let mut key = M6hKey::default();
        run.ok(unsafe { m6h_key_down(run.host, chord.as_ptr(), chord.len(), 0, &mut key) });
    });

    // Close / exit does not wait even though worker is still held behind the gate.
    gate.check_call("close held", || {
        let mut pass = 0u32;
        run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
    });
    // Dropping `run` calls `m6h_destroy`, which must also not wait for the held worker!
    gate.did_not_wait("destroy held", || drop(run));
}

/// Never 6: a journal entry, a changed draft, preview or lock by asking.
#[test]
fn never_changes_journal_draft_preview_or_lock() {
    let run = HostRun::open("never6", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, _) = first_jumble_item(0);
    run.twist(0, j1_idx as u64);

    // Lock orbit 0 (protection), set a draft word, and record journal position / preview state before asking.
    let protect_args = json::object([("orbits", Value::Array(vec![Value::Int(0)]))]);
    let prot_rec = run.turns().invoke("protection.orbit.set", protect_args).expect("lock orbit 0");
    assert_eq!(prot_rec.status.name(), "completed");
    let draft_letters: [i32; 2] = [1, 2];
    run.ok(unsafe { m6h_set_draft_word(run.host, draft_letters.as_ptr(), draft_letters.len()) });
    unsafe { run.ok(m6h_pump(run.host)) };

    let snapshot_state = || {
        let mut latest = 0u64;
        run.ok(unsafe { m6h_receipts(run.host, 0, &mut latest) });
        let rev = run.turns().revision_ref().unwrap();
        let pending = run.turns().pending();
        let (p_comm, p_ref) = run.turns().presses();
        (latest, rev, pending, p_comm, p_ref)
    };
    let before_pos = snapshot_state();

    let piece = piece_in_cap(0);
    let job = run.ask_pose_tree(&piece.to_string(), false).expect("pose tree job");
    let read = run.wait_pose_tree(job);
    let gen = read.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw = run.own_view_drawing(gen).unwrap();
    let marks = draw.get("marks").and_then(Value::as_array).unwrap();
    assert!(!marks.is_empty());
    for mark in marks {
        let row = mark.as_array().unwrap()[0].as_i64().unwrap() as u32;
        let _ = run.own_view_pick(gen, row).unwrap();
    }

    let after_pos = snapshot_state();
    assert_eq!(before_pos, after_pos, "asking or picking changed journal, preview, or lock");
}

/// Never 7: the tree used to propose a turn (it is an observation: no advice, no ranking).
#[test]
fn never_proposes_turn_advice_or_ranking() {
    let (_, _, _, names) = models();
    let run = HostRun::open("never7", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, _) = first_jumble_item(0);
    run.twist(0, j1_idx as u64);

    let piece = piece_in_cap(0);
    let piece_name = names.display(Object::Piece(piece)).unwrap();
    let job = run.ask_pose_tree(&piece_name, false).expect("pose tree job");
    let read = run.wait_pose_tree(job);
    let gen = read.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    assert_eq!(read.get("drawing").unwrap().get("takes"), Some(&Value::Null));

    let draw = run.own_view_drawing(gen).unwrap();
    assert_eq!(draw.get("author").and_then(Value::as_str), Some("program"), "must be marked as program's own view");
    assert_ne!(draw.get("author").and_then(Value::as_str), Some("own"));
    assert_ne!(draw.get("author").and_then(Value::as_str), Some("forked_built_in"));

    let pick = run.own_view_pick(gen, 0).unwrap();
    assert_eq!(pick.get("source"), Some(&Value::Null), "program view has no script source");
    assert_eq!(pick.get("target").unwrap().get("kind").and_then(Value::as_str), Some("piece"));
    assert_eq!(pick.get("target").unwrap().get("id").and_then(Value::as_i64), Some(piece as i64));
    assert_eq!(pick.get("piece_name").and_then(Value::as_str), Some(piece_name.as_str()));
    let fields = pick.get("fields").and_then(Value::as_array).unwrap();
    let keys: HashSet<&str> = fields.iter().filter_map(|f| f.as_array()?[0].as_str()).collect();
    assert!(keys.contains("h") && keys.contains("visits") && keys.contains("piece"), "mark must name piece, h, visits");

    // No advice, ranking, or proposed turn anywhere in answers, and no pending preview created.
    let combined = format!("{} {} {}", read.canonical(), draw.canonical(), pick.canonical()).to_lowercase();
    for forbidden in ["recommend", "suggest", "advise", "best_move", "ranking", "propose"] {
        assert!(!combined.contains(forbidden), "observation output contains `{forbidden}`");
    }
    assert!(run.turns().pending().is_none(), "pose tree must never propose a turn/preview");
}

/// Release measurement: 256 poses, 4,096 turns, and frame-thread submit scaling (1 turn vs 4,096 turns).
#[test]
#[ignore]
fn measure_256_poses_4096_turns_and_frame_thread() {
    let (_, exact, menu, _) = models();

    // 1. Frame-thread submit latency at 1 turn vs 4,096 turns (both must be flat O(1)).
    let run1 = HostRun::open("meas-1", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, _) = first_jumble_item(0);
    run1.twist(0, j1_idx as u64);
    let t1 = Instant::now();
    let job1 = run1.ask_pose_tree("0", false).unwrap();
    let submit_1_us = t1.elapsed().as_micros();
    let _ = run1.wait_pose_tree(job1);

    let run4096 = HostRun::open("meas-4096", M6H_PUZZLE_JUMBLE_ON);
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let r_idx = (1..tws0.len()).find(|&i| tws0[i].kidx.is_some() && *tws0[i].matrix != identity4()).unwrap();
    let r_inv = (1..tws0.len())
        .find(|&i| c600_jumble::q5::matmul(&tws0[i].matrix, &tws0[r_idx].matrix) == identity4())
        .unwrap();
    let pairs_512: Vec<(u32, u64)> = (0..512).map(|k| (0, if k % 2 == 0 { r_idx } else { r_inv } as u64)).collect();
    let post4096 = run4096.turns().head().unwrap().digest();
    let mut seq = 0u64;
    for _ in 0..8 {
        run4096.commit_word(&pairs_512, &post4096, &mut seq);
    }
    unsafe { run4096.ok(m6h_pump(run4096.host)) };

    let piece = piece_in_cap(0);
    let t4096 = Instant::now();
    let job4096 = run4096.ask_pose_tree(&piece.to_string(), false).unwrap();
    let submit_4096_us = t4096.elapsed().as_micros();
    let t_wait = Instant::now();
    let read4096 = run4096.wait_pose_tree(job4096);
    let end_to_end_4096_ms = t_wait.elapsed().as_secs_f64() * 1000.0;
    let gen4096 = read4096.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let t_draw = Instant::now();
    let draw4096 = run4096.own_view_drawing(gen4096).unwrap();
    let drawing_4096_us = t_draw.elapsed().as_micros();

    // 2. 256 distinct poses in a live solve (progress-checked witness word committed in one jumble.word.commit).
    let solved = State::new(Some(menu.clone()));
    let piece256 = (0..NP).find(|&p| exact.model.signature(p).len() >= 4).unwrap();
    let home_sig = exact.model.signature(piece256);
    let mut probe = solved.clone();
    let mut seen_k: HashSet<u16> = HashSet::from([0u16]);
    let mut pairs_256: Vec<(usize, usize)> = Vec::new();
    let mut cap_cursor = 0usize;
    while seen_k.len() < MAX_DISTINCT_POSES {
        let cur_k = probe.pose_of(piece256).kidx().unwrap();
        let perm = &exact.kplus.perms[cur_k as usize];
        let mut advanced = false;
        for step in 0..home_sig.len() {
            let cap = perm[home_sig[(cap_cursor + step) % home_sig.len()] as usize] as usize;
            let tws = menu.for_cap(exact, cap).unwrap();
            for (item, tw) in tws.iter().enumerate() {
                if tw.kidx.is_some() && *tw.matrix != identity4() {
                    let next_k = exact.kplus.compose(tw.kidx.unwrap(), cur_k);
                    if seen_k.insert(next_k) {
                        assert_eq!(probe.apply(exact, tw, None, &[]).unwrap().status, Status::Admissible);
                        pairs_256.push((cap, item));
                        cap_cursor = cap_cursor + step + 1;
                        advanced = true;
                        break;
                    }
                }
            }
            if advanced {
                break;
            }
        }
        assert!(advanced);
    }
    let run256 = HostRun::open("meas-256", M6H_PUZZLE_JUMBLE_ON);
    let pairs_256_u: Vec<(u32, u64)> = pairs_256.iter().map(|&(c, i)| (c as u32, i as u64)).collect();
    let mut seq256 = 0u64;
    run256.commit_word(&pairs_256_u, &probe.digest(exact), &mut seq256);
    unsafe { run256.ok(m6h_pump(run256.host)) };
    let t256_sub = Instant::now();
    let job256 = run256.ask_pose_tree(&piece256.to_string(), false).unwrap();
    let submit_256_us = t256_sub.elapsed().as_micros();
    let t256 = Instant::now();
    let read256 = run256.wait_pose_tree(job256);
    let end_to_end_256_ms = t256.elapsed().as_secs_f64() * 1000.0;
    let gen256 = read256.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw256 = run256.own_view_drawing(gen256).unwrap();
    let draw256_bytes = draw256.canonical().len();

    eprintln!(
        "MEASURE_LIVE: submit_1_us={} submit_256_us={} submit_4096_us={} | e2e_256_ms={:.2} (rows={} json_B={}) | e2e_4096_ms={:.2} (draw_us={} cut={})",
        submit_1_us,
        submit_256_us,
        submit_4096_us,
        end_to_end_256_ms,
        draw256.get("rows").and_then(Value::as_i64).unwrap_or(0),
        draw256_bytes,
        end_to_end_4096_ms,
        drawing_4096_us,
        draw4096.get("coverage").unwrap().canonical(),
    );
}

fn view_result(host: *mut ShellHost, ticket: u64) -> Result<(M6hViewResult, String), (i32, String)> {
    let mut rec = M6hViewResult::default();
    let code = unsafe { m6h_view_result(host, ticket, &mut rec) };
    let err = read_text(|b, s, o| unsafe { m6h_last_error(host, b, s, o) });
    if code == M6H_OK { Ok((rec, err)) } else { Err((code, err)) }
}

fn witness_distinct_poses(target: usize) -> (usize, Vec<(u32, u64)>, String) {
    let (_, exact, menu, _) = models();
    let solved = State::new(Some(menu.clone()));
    let piece = (0..NP).find(|&p| exact.model.signature(p).len() >= 4).unwrap();
    let home_sig = exact.model.signature(piece);
    let mut probe = solved;
    let mut seen_k: HashSet<u16> = HashSet::from([0u16]);
    let mut pairs: Vec<(u32, u64)> = Vec::new();
    let mut cap_cursor = 0usize;
    while seen_k.len() < target {
        let cur_k = probe.pose_of(piece).kidx().unwrap();
        let perm = &exact.kplus.perms[cur_k as usize];
        let mut advanced = false;
        for step in 0..home_sig.len() {
            let cap = perm[home_sig[(cap_cursor + step) % home_sig.len()] as usize] as usize;
            let tws = menu.for_cap(exact, cap).unwrap();
            for (item, tw) in tws.iter().enumerate() {
                if tw.kidx.is_some() && *tw.matrix != identity4() {
                    let next_k = exact.kplus.compose(tw.kidx.unwrap(), cur_k);
                    if seen_k.insert(next_k) {
                        assert_eq!(probe.apply(exact, tw, None, &[]).unwrap().status, Status::Admissible);
                        pairs.push((cap as u32, item as u64));
                        cap_cursor = cap_cursor + step + 1;
                        advanced = true;
                        break;
                    }
                }
            }
            if advanced { break; }
        }
        assert!(advanced, "must advance distinct pose count");
    }
    (piece, pairs, probe.digest(exact))
}

/// A script that draws, and whose run goes on: its runtime is a program that waits for its input.
fn install_running_script(run: &HostRun) {
    const CODE: &str = "edition \"6cs-1\";\nmodule plot requires [];\nexport command draw() -> Unit effects [view] {\n    return publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"piece\", label = \"\", layout = \"xy\", link = \"piece\", radii = list<Nat>(), rows = list<record { piece: List<Nat>, x: Nat }>(record { piece = list<Nat>(7), x = 1 }), size = \"\", status = \"\", v = 1, value = \"\", x = \"x\", y = \"x\" });\n}\n";
    install_script(run, "plot", "draw", CODE);
}

/// A script that draws nothing, and whose run goes on.
fn install_quiet_script(run: &HostRun) {
    const CODE: &str =
        "edition \"6cs-1\";\nmodule quiet requires [];\nexport command count() -> Nat effects [] { return 1; }\n";
    install_script(run, "quiet", "count", CODE);
}

fn install_script(run: &HostRun, module: &str, function: &str, source: &str) {
    let digest = sha256_hex(source.as_bytes());
    let route = "typed";
    unsafe {
        run.ok(m6h_program_text(
            run.host,
            digest.as_ptr(),
            digest.len(),
            route.as_ptr(),
            route.len(),
            ptr::null(),
            0,
        ));
    }
    let meta = run.answer();
    let id_json = meta.get("identity").unwrap().clone();
    let parsed = provenance::parse(id_json.canonical().as_bytes()).unwrap();
    let identity = Identity::from_json(&parsed).unwrap();
    let manifest = Manifest {
        module: module.into(),
        edition: "6cs-1".into(),
        source: sha256(source.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![identity.clone()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", source.as_bytes());
    let lock = resolve(&manifest, &files).unwrap().bytes();
    let mut sets = ModuleSets::new(contract(), checker(), Some(HostPolicy::v1()));
    let entry = Entry {
        module: module.into(),
        function: function.into(),
        author: Author::Own,
        profile: Profile::Solving,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let checked = sets.of(&identity).check(&manifest, &lock, &files, &[entry]).unwrap();
    let bundle = json::object([
        ("module", Value::String(module.into())),
        ("file", Value::String("src/root.6cs".into())),
        ("text", Value::String(source.into())),
        ("manifest", Value::String(String::from_utf8(manifest).unwrap())),
        ("lock", Value::String(String::from_utf8(lock).unwrap())),
        ("author", Value::String("own".into())),
        ("entries", Value::Array(vec![Value::String(function.into())])),
        ("closure", Value::String(hex(&checked.digest))),
        ("puzzle", meta.get("puzzle").unwrap().clone()),
        ("profile", meta.get("profile").unwrap().clone()),
        ("identity", id_json),
    ])
    .canonical();
    let runtime = PathBuf::from(std::env::var_os("SystemRoot").expect("Windows"))
        .join("System32/sort.exe")
        .to_string_lossy()
        .into_owned();
    unsafe { run.ok(m6h_set_program(run.host, bundle.as_ptr(), bundle.len(), runtime.as_ptr(), runtime.len())) };
    run.turns().register_row(module, function, function, None).expect("register script row");
}

fn commit_retained_letters(run: &HostRun, letters: &[i32], seq: &mut u64) {
    let moves: Vec<Value> = letters.iter().map(|&l| Value::Int(i64::from(l))).collect();
    let step = json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))]);
    let draft = json::object([("recipe", Value::Array(vec![step]))]);
    let turns = run.turns();
    let r = turns.invoke("operation.preview", json::object([("draft", draft)])).expect("retained preview");
    assert!(matches!(r.status.name(), "accepted" | "completed" | "running"), "retained preview status: {:?}", r.status);
    let pending = clock::wait_until("the retained preview", || {
        turns.run_jobs().unwrap();
        turns.pending().ok_or("computing")
    });
    *seq += 1;
    let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
    let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: *seq };
    let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
    turns.present(&frame).expect("present retained preview");
    let r2 = turns.invoke("operation.execute", json::object([("preview", Value::Int(pending.id as i64))])).expect("execute retained");
    assert_eq!(r2.status.name(), "committed", "retained commit: {:?}", r2.status);
    unsafe { run.ok(m6h_pump(run.host)) };
}

/// Repair 1: pose-tree job terminal answers via m6h_view_result (published, refused, cancelled).
#[test]
fn repair1_view_result_for_published_refused_and_cancelled() {
    let run = HostRun::open("rep1", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, _) = first_jumble_item(0);
    run.twist(0, j1_idx as u64);

    // 1. Published end.
    let job_ok = run.ask_pose_tree("0", false).expect("published job");
    let _ = run.wait_pose_tree(job_ok);
    let (rec_ok, _) = view_result(run.host, job_ok).expect("m6h_view_result must hold published pose-tree ticket");
    assert_eq!(rec_ok.status, M6H_VIEW_STATUS_PUBLISHED, "published tree must report M6H_VIEW_STATUS_PUBLISHED");

    // 2. Cancelled end (user cancels running tree).
    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass.block();
        })));
    }
    let job_cancel = run.ask_pose_tree("0", false).expect("cancel job");
    gate.wait_arrived("worker entered");
    let mut ended = 0u32;
    unsafe { run.ok(m6h_job_cancel(run.host, M6H_JOB_VIEW, job_cancel, &mut ended)) };
    assert_eq!(ended, 1);
    gate.open();
    let _ = run.wait_pose_tree(job_cancel);
    let (rec_c, err_c) = view_result(run.host, job_cancel).expect("m6h_view_result must hold cancelled pose-tree ticket");
    assert_eq!(rec_c.status, M6H_VIEW_STATUS_REFUSED);
    let parsed_c = json::parse(err_c.as_bytes()).expect("refusal JSON");
    assert!(
        parsed_c.get("code").and_then(Value::as_str).is_some_and(|c| c.contains(":cancelled.")),
        "cancelled tree must carry :cancelled. code, got {err_c}"
    );

    // 3. Refused end (state moves while tree is in flight -> refused with non-cancelled code and reason).
    let (gate2, pass2) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass2.block();
        })));
    }
    let job_ref = run.ask_pose_tree("0", false).expect("refused job");
    gate2.wait_arrived("worker entered");
    let (_, exact, menu, _) = models();
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let r_idx = (1..tws0.len()).find(|&i| tws0[i].kidx.is_some() && *tws0[i].matrix != identity4()).unwrap();
    run.twist(0, r_idx as u64);
    gate2.open();
    let _ = run.wait_pose_tree(job_ref);
    let (rec_r, err_r) = view_result(run.host, job_ref).expect("m6h_view_result must hold refused pose-tree ticket");
    assert_eq!(rec_r.status, M6H_VIEW_STATUS_REFUSED);
    let parsed_r = json::parse(err_r.as_bytes()).expect("refusal JSON");
    let code_r = parsed_r.get("code").and_then(Value::as_str).unwrap_or("");
    assert!(!code_r.is_empty() && !code_r.contains(":cancelled."), "refused tree must report failure code, got {err_r}");
    assert!(
        parsed_r.get("reason").and_then(Value::as_str).is_some_and(|r| !r.is_empty()),
        "refused tree must carry reason, got {err_r}"
    );
}

/// Repair 5: >256 distinct poses cuts the history further back instead of refusing the whole tree.
#[test]
fn repair5_over_256_distinct_poses_cuts_instead_of_refusing() {
    let (piece, pairs, post_digest) = witness_distinct_poses(260);
    assert_eq!(pairs.len(), 259);
    let run = HostRun::open("rep5", M6H_PUZZLE_JUMBLE_ON);
    let mut seq = 0u64;
    run.commit_word(&pairs, &post_digest, &mut seq);
    unsafe { run.ok(m6h_pump(run.host)) };

    let job = run.ask_pose_tree(&piece.to_string(), false).expect("260-pose tree job starts");
    let read = run.wait_pose_tree(job);
    assert_eq!(
        read.get("run").unwrap().get("status").and_then(Value::as_str),
        Some("completed"),
        ">256 distinct poses must cut history rather than fail: {}",
        read.canonical()
    );
    let gen = read.get("drawing").unwrap().get("generation").unwrap().as_i64().unwrap() as u64;
    let draw = run.own_view_drawing(gen).unwrap();
    let cov = draw.get("coverage").unwrap();
    assert_eq!(cov.get("incomplete").and_then(Value::as_i64), Some(1), "cut coverage must mark incomplete");
    let stated = cov.get("stated").and_then(Value::as_str).unwrap_or("");
    assert!(
        stated.contains("255") && stated.contains("259") && stated.contains("256"),
        "coverage must report cut turns and 256-pose limit: {stated}"
    );
}

/// Repair 6: a script that runs or waits keeps the panel, and a script that starts later takes the panel and ends the tree.
#[test]
fn repair6_script_holds_panel_and_takes_over_from_tree() {
    let run = HostRun::open("rep6", M6H_PUZZLE_JUMBLE_ON);
    install_running_script(&run);

    // 1. Script running in panel refuses pose tree before starting.
    let r = run.turns().invoke("tool.plot.draw", json::object([])).expect("invoke script");
    assert_eq!(r.status.name(), "running");
    let script_job1 = r.job.expect("script job");
    run.turns().run_jobs().unwrap();
    unsafe { run.ok(m6h_pump(run.host)) };
    let err = run.ask_pose_tree("0", false).expect_err("pose tree must be refused while script runs");
    assert_eq!(err, "the panel is in use by plot.draw; stop it or ask again");

    // Stop the running script so the panel is free, then start a watched pose tree.
    let mut ended = 0u32;
    unsafe { run.ok(m6h_job_cancel(run.host, M6H_JOB_SESSION, script_job1, &mut ended)) };
    clock::wait_until("the end of the cancelled script", || {
        unsafe { run.ok(m6h_pump(run.host)) };
        let jobs = run.jobs();
        let live = jobs.get("jobs").and_then(Value::as_array).unwrap();
        let read = run.own_view_read();
        let runs = read.get("run").and_then(|r| r.get("status")).and_then(Value::as_str) == Some("running");
        if live.is_empty() && !runs { Ok(()) } else { Err(read.canonical()) }
    });

    let ((gate, pass), ends) = (clock::Gate::new(), clock::ThreadEnds::new());
    let mark = ends.mark();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            mark();
            pass.block();
        })));
    }
    let tree_job = run.ask_pose_tree("0", false).expect("pose tree starts when panel free");
    gate.wait_arrived("worker entered");

    // Script starts later -> takes the panel and ends the tree.
    let r2 = run.turns().invoke("tool.plot.draw", json::object([])).expect("script starts");
    let script_job2 = r2.job.expect("script job 2");
    run.turns().run_jobs().unwrap();
    unsafe { run.ok(m6h_pump(run.host)) };
    gate.release("the script waited for the tree");
    // Only now is the tree there that comes too late.
    ends.wait("the tree's worker ends");
    unsafe { run.ok(m6h_pump(run.host)) };
    let (rec, err_json) = view_result(run.host, tree_job).expect("an ended tree has its view result");

    let read = run.own_view_read();
    assert_eq!(
        read.get("run").and_then(|r| r.get("row")).and_then(Value::as_str),
        Some("tool.plot.draw"),
        "script must hold panel: {}",
        read.canonical()
    );
    assert_eq!(read.get("drawing"), Some(&Value::Null), "late pose tree must not draw over script: {}", read.canonical());
    assert_eq!(rec.status, M6H_VIEW_STATUS_REFUSED);
    assert!(err_json.contains(":cancelled."), "superseded tree must report cancelled: {err_json}");

    let mut ended2 = 0u32;
    unsafe { run.ok(m6h_job_cancel(run.host, M6H_JOB_SESSION, script_job2, &mut ended2)) };
}

/// A script that draws nothing has nothing to do with the panel: while it runs a tree can be asked for, and when it starts,
/// is stopped or fails while a tree is computed, the tree comes all the same.
#[test]
fn a_script_that_draws_nothing_leaves_the_panel_to_a_tree() {
    let run = HostRun::open("quiet", M6H_PUZZLE_JUMBLE_ON);
    install_quiet_script(&run);
    let pump = || unsafe { run.ok(m6h_pump(run.host)) };
    let starts = || {
        let r = run.turns().invoke("tool.quiet.count", json::object([])).expect("invoke script");
        assert_eq!(r.status.name(), "running");
        run.turns().run_jobs().unwrap();
        pump();
        r.job.expect("script job")
    };
    let stops = |job: u64| {
        let mut ended = 0u32;
        unsafe { run.ok(m6h_job_cancel(run.host, M6H_JOB_SESSION, job, &mut ended)) };
        assert_eq!(ended, 1);
        pump();
    };
    let drawn = |job: u64, what: &str| {
        let read = run.wait_pose_tree(job);
        let status = read.get("run").unwrap().get("status").and_then(Value::as_str);
        assert_eq!(status, Some("completed"), "{what}: {}", read.canonical());
        assert_ne!(read.get("drawing"), Some(&Value::Null), "{what}");
        assert_eq!(view_result(run.host, job).expect("its end").0.status, M6H_VIEW_STATUS_PUBLISHED, "{what}");
    };

    let script = starts();
    let tree = run.ask_pose_tree("0", false).expect("a tree while the script runs");
    drawn(tree, "asked for while the script runs");
    stops(script);
    assert_ne!(run.own_view_read().get("drawing"), Some(&Value::Null), "the tree stays when the script ends");

    let (gate, pass) = clock::Gate::new();
    unsafe { (*run.host).watch_pose_trees(Some(Arc::new(move || pass.block()))) };
    let tree = run.ask_pose_tree("0", true).expect("a tree");
    gate.wait_arrived("worker entered");
    let script = starts();
    let _ = run.own_view_status();
    stops(script);
    let _ = run.own_view_status();
    gate.open();
    drawn(tree, "a script came and went while it was computed");
}

/// Repair 7: outdated tree words say the tree is of an earlier state, never "its result is void".
#[test]
fn repair7_outdated_tree_words_never_say_void_script() {
    let run = HostRun::open("rep7", M6H_PUZZLE_JUMBLE_ON);
    let (j1_idx, _) = first_jumble_item(0);
    run.twist(0, j1_idx as u64);

    // 1. Drawn tree becomes outdated after a later turn.
    let job1 = run.ask_pose_tree("0", false).unwrap();
    let _ = run.wait_pose_tree(job1);
    let (_, exact, menu, _) = models();
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let r_idx = (1..tws0.len()).find(|&i| tws0[i].kidx.is_some() && *tws0[i].matrix != identity4()).unwrap();
    run.twist(0, r_idx as u64);
    let _ = run.own_view_status();
    let stale_read = run.own_view_read();
    let stale = stale_read.get("drawing").unwrap().get("stale").and_then(Value::as_str).unwrap_or("");
    assert_eq!(stale, "the tree is of an earlier state; ask again");

    // 2. Tree that finishes after state moved while in flight.
    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass.block();
        })));
    }
    let job2 = run.ask_pose_tree("0", false).unwrap();
    gate.wait_arrived("worker entered");
    run.twist(0, r_idx as u64);
    gate.open();
    let void_read = run.wait_pose_tree(job2);
    let detail = void_read.get("run").unwrap().get("detail").and_then(Value::as_str).unwrap_or("");
    assert_eq!(detail, "the tree is of an earlier state; ask again");
    assert!(!detail.contains("void"), "must not speak of script run result being void: {detail}");
}

/// Repair 9: a failed durable close keeps the session open and never strands the pose tree in "running".
#[test]
fn repair9_failed_durable_close_does_not_strand_tree_running() {
    let run = HostRun::open_durable("rep9");
    // An unsaved script, and a file where the solve keeps the texts of an exit: the close cannot keep it, so it fails and
    // the solve stays open.
    std::fs::write(std::path::Path::new(&run.folder).join("saves"), b"").unwrap();
    let r = run.turns().invoke("file.document.new", json::object([("kind", Value::String("script".into()))])).expect("new doc");
    assert_eq!(r.status.name(), "completed");
    unsafe { run.ok(m6h_pump(run.host)) };

    let (gate, pass) = clock::Gate::new();
    unsafe {
        (*run.host).watch_pose_trees(Some(Arc::new(move || {
            pass.block();
        })));
    }
    let _job = run.ask_pose_tree("0", false).unwrap();
    gate.wait_arrived("worker entered");

    let mut pass_flag = 0u32;
    let close_code = gate.did_not_wait("failed durable close waited for pose tree", || unsafe {
        m6h_close_session(run.host, 0, &mut pass_flag)
    });
    assert_ne!(close_code, M6H_OK, "a durable close that cannot keep an unsaved document must fail");

    let read = clock::wait_until("panel to leave running after failed durable close", || {
        let _ = run.own_view_status();
        let read = run.own_view_read();
        let status = read.get("run").and_then(|r| r.get("status")).and_then(Value::as_str);
        if status != Some("running") {
            Ok(read)
        } else {
            Err(read.canonical())
        }
    });
    let status = read.get("run").and_then(|r| r.get("status")).and_then(Value::as_str);
    assert_eq!(status, Some("completed"), "tree job should finish cleanly after failed close: {}", read.canonical());
}

/// Repair 3 measurement: 11,000 letters before the first turn that counts (before vs after backward undo).
#[test]
#[ignore]
fn measure_11000_letters_before_first_turn() {
    // Bench A: 11,000 retained letters before jumble.on (ending off-solved), then jumble.on + 10 jumble twists.
    let run_a = HostRun::open("meas-11k-ret", M6H_PUZZLE_JUMBLE_OFF);
    let mut seq = 0u64;
    let mut block: Vec<i32> = (0..11_000).map(|k| if k % 2 == 0 { 1 } else { -1 }).collect();
    block[10_999] = 1; // odd step so crossing state != solved
    commit_retained_letters(&run_a, &block, &mut seq);
    let rev = run_a.turns().revision_ref().unwrap();
    let on = run_a.turns().invoke("jumble.on", json::object([("revision", rev)])).expect("jumble.on");
    assert_eq!(on.status.name(), "committed");
    unsafe { run_a.ok(m6h_pump(run_a.host)) };
    let (j1_idx, _) = first_jumble_item(0);
    let (_, exact, menu, _) = models();
    let tws0 = menu.for_cap(exact, 0).unwrap();
    let j1_inv = (1..tws0.len())
        .find(|&i| c600_jumble::q5::matmul(&tws0[i].matrix, &tws0[j1_idx].matrix) == identity4())
        .unwrap();
    for k in 0..10 {
        run_a.twist(0, if k % 2 == 0 { j1_idx } else { j1_inv } as u64);
    }
    let piece = piece_in_cap(0);
    let ta = Instant::now();
    let job_a = run_a.ask_pose_tree(&piece.to_string(), false).unwrap();
    let sub_a_us = ta.elapsed().as_micros();
    let read_a = run_a.wait_pose_tree(job_a);
    let e2e_a_ms = ta.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(read_a.get("run").unwrap().get("status").and_then(Value::as_str), Some("completed"));

    // Bench B: 11,000 jumble turns before a 4,095-turn window (15,095 total turns since jumble.on).
    let run_b = HostRun::open("meas-11k-jmb", M6H_PUZZLE_JUMBLE_ON);
    let r_idx = (1..tws0.len()).find(|&i| tws0[i].kidx.is_some() && *tws0[i].matrix != identity4()).unwrap();
    let r_inv = (1..tws0.len())
        .find(|&i| c600_jumble::q5::matmul(&tws0[i].matrix, &tws0[r_idx].matrix) == identity4())
        .unwrap();
    let pairs_500: Vec<(u32, u64)> = (0..500).map(|k| (0, if k % 2 == 0 { r_idx } else { r_inv } as u64)).collect();
    let post_b = run_b.turns().head().unwrap().digest();
    let mut seq_b = 0u64;
    for _ in 0..30 {
        run_b.commit_word(&pairs_500, &post_b, &mut seq_b);
    }
    let pairs_95: Vec<(u32, u64)> = (0..94).map(|k| (0, if k % 2 == 0 { r_idx } else { r_inv } as u64)).collect();
    run_b.commit_word(&pairs_95, &post_b, &mut seq_b);
    run_b.twist(0, r_idx as u64); // 15,095 turns total
    let tb = Instant::now();
    let job_b = run_b.ask_pose_tree(&piece.to_string(), false).unwrap();
    let sub_b_us = tb.elapsed().as_micros();
    let read_b = run_b.wait_pose_tree(job_b);
    let e2e_b_ms = tb.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(read_b.get("run").unwrap().get("status").and_then(Value::as_str), Some("completed"));
    eprintln!(
        "MEASURE_11K: benchA_11k_retained_then_10_e2e_ms={:.2} (sub_us={}) | benchB_11k_omitted_plus_4095_e2e_ms={:.2} (sub_us={})",
        e2e_a_ms, sub_a_us, e2e_b_ms, sub_b_us
    );
}
