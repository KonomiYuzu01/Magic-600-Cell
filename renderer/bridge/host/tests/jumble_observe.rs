//! Part 2 guard and contract tests for live detailed observations of the open jumbled solve
//! (`m6h_jumble_observe`, `renderer/bridge/host/src/jumble/`).
//!
//! Self-contained headless harness over `FakeCore` (no `#[path]`, no product window, no Windows-only code).

mod clock;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use std::{ptr, slice, thread};

use c600_command::{FrameChain, FrameStamp, PresentedFrame, ShownPreview};
use c600_jumble::corrections;
use c600_jumble::model::{NP, POLES};
use c600_jumble::nu;
use c600_jumble::observe::{self, cuts};
use c600_jumble::q5::{identity4, matmul, transpose};
use c600_jumble::state::{Cancel, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore, PoseArrays, PreparationInput};
use c600_shell_host::jumble::{m6h_jumble_observe, Probe, MAX_CORRECTION_SET, MAX_PAGE_BYTES, MAX_PAGE_ROWS};
use c600_shell_host::preload::load_exact;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::turns::{Head, Opening, Puzzle, Turns};
use c600_shell_host::*;

// ================================================================================================
// Self-contained FakeCore C shim (no #[path])
// ================================================================================================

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

// ================================================================================================
// Shared fixtures and test host harness
// ================================================================================================

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn menu_ia_path() -> PathBuf {
    checkout().join("research/jumbling/fixtures/wj-I_a.json")
}

fn models() -> &'static (Arc<Kernel>, Arc<Exact>) {
    static MODELS: OnceLock<(Arc<Kernel>, Arc<Exact>)> = OnceLock::new();
    MODELS.get_or_init(|| {
        let assets = checkout().join("assets");
        (Arc::new(Kernel::load(&assets).expect("kernel")), load_exact(&assets).expect("exact"))
    })
}

fn fixture_letters(path: &Path, count: usize) -> Vec<(u32, u64)> {
    let raw = std::fs::read(path).expect("fixture");
    let doc = json::parse(&raw).expect("JSON");
    let exact = &models().1;
    let menu = Menu::from_record(exact, doc.get("menu").expect("menu")).expect("menu");
    let records = doc.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records");
    let mut out = Vec::with_capacity(count);
    for rec in records.iter().take(count) {
        let tw = Twist::from_record(exact, rec).expect("twist");
        let cap = tw.grip;
        let twists = menu.for_cap(exact, cap).expect("for_cap");
        let item = twists.iter().position(|t| t.matrix == tw.matrix).expect("item in menu");
        out.push((cap as u32, item as u64));
    }
    out
}

fn field<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(v, |cur, k| cur.get(k).unwrap_or_else(|| panic!("missing `{k}` in {}", cur.canonical())))
}

fn fresh_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-obs2-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

struct Harness {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: PathBuf,
    extra_folders: Vec<PathBuf>,
}

impl Harness {
    fn new(tag: &str) -> Harness {
        let folder = fresh_dir(tag);
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface((800, 600)) }));
        let table = core_functions();
        let assets = checkout().join("assets").to_str().expect("utf8").to_owned();
        let mut host = ptr::null_mut();
        // SAFETY: shim outlives host; pointers valid.
        let rc = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(rc, M6H_OK, "m6h_create");
        Harness { shim, host, folder, extra_folders: Vec::new() }
    }

    fn host_mut(&self) -> &mut ShellHost {
        // SAFETY: single-threaded test owner between C calls.
        unsafe { &mut *self.host }
    }

    fn open_session(&self, puzzle: Puzzle, menu_file: &Path, letters: &[(u32, u64)]) {
        self.open_in(&self.folder, puzzle, menu_file, letters);
    }

    fn open_in(&self, folder: &Path, puzzle: Puzzle, menu_file: &Path, letters: &[(u32, u64)]) {
        let (kernel, exact) = models();
        let gate = self.host_mut().gate().expect("gate");
        let opening = Opening {
            kernel: kernel.clone(),
            exact: Box::new(|| Ok(exact.clone())),
            folder,
            menu_file,
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let mut turns = Turns::create(opening, puzzle).expect("Turns::create");
        for &(cap, item) in letters {
            turns.twist_letter(cap, item).expect("twist_letter");
        }
        self.host_mut().start_session(turns, folder).expect("start_session");
        self.settle();
    }

    /// Opens a solve that stands after `word`, which a few long commits bring there.
    fn open_after(&self, word: &[(u32, u64)]) {
        self.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
        for part in word.chunks(500) {
            self.commit_word(part);
        }
        self.settle();
    }

    /// Commits a whole word as one step: its preview, the frame that shows it, and `jumble.word.commit`.
    fn commit_word(&self, word: &[(u32, u64)]) {
        static SHOWN: AtomicU64 = AtomicU64::new(1_000_000);
        let (turns, letters) = (self.host_mut().turns_for_test(), letters_json(word));
        let post = {
            let (exact, mut end) = (&models().1, self.current_state());
            play(&mut end, word);
            end.digest(exact)
        };
        let draft = json::object([("draft", json::object([("letters", letters.clone())]))]);
        let receipt = turns.invoke("operation.preview", draft).expect("operation.preview");
        assert!(matches!(receipt.status.name(), "accepted" | "completed" | "running"), "{:?}", receipt.status);
        let pending = clock::wait_until("the word's preview", || {
            turns.run_jobs().expect("preview job");
            turns.pending().ok_or("computing")
        });
        let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
        let sequence = SHOWN.fetch_add(1, Ordering::Relaxed);
        let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence };
        let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
        assert_eq!(turns.present(&frame).expect("present preview"), Some(pending.id));
        let args = json::object([
            ("letters", letters),
            ("preview", Value::Int(pending.id as i64)),
            ("orbits", Value::Array(vec![])),
            ("post", Value::String(post)),
            ("revision", turns.revision_ref().unwrap()),
        ]);
        let receipt = turns.invoke("jumble.word.commit", args).expect("jumble.word.commit");
        assert_eq!(receipt.status.name(), "committed", "{:?}", receipt.status);
    }

    /// Commits one turn of the menu and shows its state.
    fn turn(&self, (cap, item): (u32, u64)) {
        self.host_mut().turns_for_test().twist_letter(cap, item).expect("a legal turn");
        self.settle();
    }

    /// One step back or forth, `undo` or `redo`, and shows its state.
    fn step(&self, way: &str) {
        let mut latest = 0;
        // SAFETY: live handle and writable counter.
        assert_eq!(unsafe { m6h_receipts(self.host, 0, &mut latest) }, M6H_OK, "{}", self.last_error());
        let receipts = self.read_answer().1;
        let newest = field(&receipts, "receipts").as_array().and_then(|all| all.last()).expect("a receipt").clone();
        let hint = field(&newest, &format!("history/mechanical/{way}")).clone();
        let args = json::object([("hint", hint)]);
        let receipt = self.host_mut().turns_for_test().invoke(&format!("session.{way}"), args).expect("a step");
        assert_eq!(receipt.status.name(), "committed", "{way}: {:?}", receipt.status);
        self.settle();
    }

    /// The number of the commit that the solve stands at.
    fn head_step(&self) -> i64 {
        let read = self.solve_read(r#"{"read":"draft.phases"}"#);
        let head = field(&read, "revision/head").as_str().expect("a head").to_owned();
        head.strip_prefix('e').and_then(|digits| digits.parse().ok()).expect("an event")
    }

    fn switch_session(&mut self, tag: &str, puzzle: Puzzle, menu_file: &Path, letters: &[(u32, u64)]) {
        self.host_mut().retire_session().expect("retire_session");
        self.open_fresh(tag, puzzle, menu_file, letters);
    }

    fn open_fresh(&mut self, tag: &str, puzzle: Puzzle, menu_file: &Path, letters: &[(u32, u64)]) {
        let next = fresh_dir(tag);
        self.open_in(&next, puzzle, menu_file, letters);
        self.extra_folders.push(next);
    }

    fn settle(&self) {
        // SAFETY: live handle.
        unsafe {
            assert_eq!(m6h_pump(self.host), M6H_OK);
            (*self.shim).fake.complete();
            assert_eq!(m6h_pump(self.host), M6H_OK);
            let mut frame = M6hFrame::default();
            assert_eq!(m6h_frame(self.host, &mut frame), M6H_OK);
            (*self.shim).fake.complete();
            assert_eq!(m6h_pump(self.host), M6H_OK);
        }
    }

    fn read_answer(&self) -> (String, Value) {
        self.read_json(m6h_answer)
    }

    fn read_json(&self, read: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> (String, Value) {
        let mut needed = 0u32;
        // SAFETY: live handle.
        let rc = unsafe { read(self.host, ptr::null_mut(), 0, &mut needed) };
        assert_eq!(rc, M6H_E_INVALID_ARGUMENT);
        let mut buf = vec![0u8; needed as usize];
        // SAFETY: live handle and as many writable bytes as it asked for.
        let rc = unsafe { read(self.host, buf.as_mut_ptr(), needed, &mut needed) };
        assert_eq!(rc, M6H_OK);
        let text = std::str::from_utf8(&buf[..needed as usize - 1]).expect("utf8").to_owned();
        let val = json::parse(text.as_bytes()).expect("valid JSON answer");
        (text, val)
    }

    fn observe_raw(&self, req: &str) -> i32 {
        // SAFETY: live handle and readable UTF-8 bytes.
        unsafe { m6h_jumble_observe(self.host, req.as_ptr(), req.len()) }
    }

    fn observe(&self, req: &str) -> (String, Value) {
        let rc = self.observe_raw(req);
        assert_eq!(rc, M6H_OK, "m6h_jumble_observe({req}) failed: {}", self.last_error());
        self.read_answer()
    }

    fn observe_settled(&self, req: &str) -> (String, Value) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let (raw, ans) = self.observe(req);
            if field(&ans, "state").as_str() != Some("pending") {
                return (raw, ans);
            }
            assert!(Instant::now() < deadline, "timed out waiting for {req}");
            thread::sleep(Duration::from_millis(2));
            // SAFETY: live handle.
            unsafe {
                assert_eq!(m6h_pump(self.host), M6H_OK);
            }
        }
    }

    fn last_error(&self) -> String {
        let mut buf = vec![0u8; 4096];
        let mut len = 0u32;
        // SAFETY: live handle.
        unsafe { m6h_last_error(self.host, buf.as_mut_ptr(), buf.len() as u32, &mut len) };
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..nul]).into_owned()
    }

    fn press(&self, chord: &str) -> u32 {
        let mut out = M6hKey::default();
        // SAFETY: live handle.
        let rc = unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut out) };
        assert_eq!(rc, M6H_OK, "press {chord}: {}", self.last_error());
        out.press
    }

    fn solve_read(&self, req: &str) -> Value {
        // SAFETY: live handle.
        let rc = unsafe { m6h_solve_read(self.host, req.as_ptr(), req.len()) };
        assert_eq!(rc, M6H_OK, "solve_read: {}", self.last_error());
        self.read_answer().1
    }

    fn current_head_digest(&self) -> String {
        let r = self.solve_read(r#"{"read":"draft.phases"}"#);
        field(&r, "revision/digest").as_str().expect("digest").to_owned()
    }

    fn current_state(&self) -> State {
        let Head::Jumbled(_, st) = self.host_mut().turns_for_test().head().expect("head") else {
            panic!("not jumbled");
        };
        st
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // SAFETY: destroy host before dropping shim.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
        for dir in &self.extra_folders {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn wait_until(mut cond: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn find_blocked_and_misaligned_caps(st: &State) -> (usize, usize) {
    let exact = &models().1;
    let mut probe = st.clone();
    let mut blocked = None;
    let mut misaligned = None;
    let rim = cuts::rim_summary(exact, &mut probe, None, None).expect("rim");
    let rows = field(&rim, "rows").as_array().expect("rows");
    for c in 0..POLES {
        let status = rows[c].get("status").and_then(Value::as_str);
        if status == Some("blocked") && blocked.is_none() {
            blocked = Some(c);
        }
        if status == Some("admissible") && rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|n| n > 0) && misaligned.is_none() {
            misaligned = Some(c);
        }
        if blocked.is_some() && misaligned.is_some() {
            break;
        }
    }
    (blocked.expect("blocked cap"), misaligned.expect("misaligned cap"))
}

fn snapshot_dir(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(cur).expect("read_dir") {
            let p = entry.expect("entry").path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p.strip_prefix(base).unwrap().to_path_buf();
                if let Ok(bytes) = std::fs::read(&p) {
                    out.insert(rel, bytes);
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn check_no_choice_keys(val: &Value) {
    const FORBIDDEN: &[&str] = &["best", "recommended", "recommendation", "rank", "ranking", "choice", "pick", "priority"];
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                assert!(!FORBIDDEN.contains(&lower.as_str()), "forbidden choice key `{k}` in answer");
                check_no_choice_keys(v);
            }
        }
        Value::Array(arr) => arr.iter().for_each(check_no_choice_keys),
        _ => {}
    }
}

// ================================================================================================
// Contract tests for all 5 observations + refusals + off state
// ================================================================================================

#[test]
fn all_five_observations_match_exact_kernel_math() {
    let h = Harness::new("all-five");
    // Before session open: state is "off".
    let (_, off) = h.observe(r#"{"kind":"nu"}"#);
    assert_eq!(field(&off, "state").as_str(), Some("off"));
    assert_eq!(field(&off, "key"), &Value::Null);

    // Invalid requests return M6H_E_INVALID_ARGUMENT.
    assert_eq!(h.observe_raw("not json"), M6H_E_INVALID_ARGUMENT);
    assert_eq!(h.observe_raw(r#"{"kind":"unknown"}"#), M6H_E_INVALID_ARGUMENT);
    assert_eq!(h.observe_raw(r#"{"kind":"straddlers","cap":600}"#), M6H_E_INVALID_ARGUMENT);
    assert_eq!(h.observe_raw(r#"{"kind":"seat_checks","cap":0,"seat":5}"#), M6H_E_INVALID_ARGUMENT);

    // Open jumbled session after 3 turns of wj-I_a.
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let exact = &models().1;
    let digest = st.digest(exact);
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);

    // 1. Straddlers of a blocked cap with proof point pairs.
    let (_, s_ans) = h.observe_settled(&format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#));
    assert_eq!(field(&s_ans, "state").as_str(), Some("complete"));
    assert_eq!(field(&s_ans, "key/digest").as_str(), Some(digest.as_str()));
    assert_eq!(field(&s_ans, "key/cap").as_i64(), Some(blocked_cap as i64));
    let want_s = st.clone().straddler_set(exact, blocked_cap, None).expect("straddler_set");
    assert_eq!(field(&s_ans, "result/blocked"), &Value::Bool(true));
    assert_eq!(field(&s_ans, "result/total").as_i64(), Some(want_s.certificates.len() as i64));
    let got_rows = field(&s_ans, "result/rows").as_array().expect("rows");
    assert!(!got_rows.is_empty());
    // Every returned row matches Certificate::to_json() (including point_below, point_above, h_below, h_above).
    for (got, want) in got_rows.iter().zip(want_s.certificates.iter()) {
        assert_eq!(got, &want.to_json());
    }

    // 2. Covers of a misaligned cap (and refusal on a blocked cap).
    let (_, c_ans) = h.observe_settled(&format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#));
    assert_eq!(field(&c_ans, "state").as_str(), Some("complete"));
    assert_eq!(field(&c_ans, "key/cap").as_i64(), Some(mis_cap as i64));
    let want_c = cuts::covers(exact, &mut st.clone(), mis_cap as i64, None).expect("covers");
    assert_eq!(field(&c_ans, "result/domain"), field(&want_c, "domain"));
    assert_eq!(field(&c_ans, "result/rows"), field(&want_c, "answers"));
    let (_, c_ref) = h.observe_settled(&format!(r#"{{"kind":"covers","cap":{blocked_cap}}}"#));
    assert_eq!(field(&c_ref, "state").as_str(), Some("refused"));
    assert_eq!(field(&c_ref, "result"), &Value::Null);

    // 3. Nu row (undefined off-lattice here, then defined on solved lattice + correction check).
    let (_, nu_off) = h.observe_settled(r#"{"kind":"nu","corrections":[[0,1],[3,-1]]}"#);
    assert_eq!(field(&nu_off, "state").as_str(), Some("complete"));
    assert_eq!(field(&nu_off, "result/nu/defined"), &Value::Bool(false));
    assert_eq!(field(&nu_off, "result/nu/undefined").as_str(), Some(nu::OFF_LATTICE));
    assert_eq!(field(&nu_off, "result/check/defined"), &Value::Bool(false));

    // 4. Twelve release checks of a held seat (seat 1 at misaligned cap).
    let (_, sc_ans) = h.observe_settled(&format!(r#"{{"kind":"seat_checks","cap":{mis_cap},"seat":1}}"#));
    assert_eq!(field(&sc_ans, "state").as_str(), Some("complete"));
    assert_eq!(field(&sc_ans, "key/cap").as_i64(), Some(mis_cap as i64));
    let checks = field(&sc_ans, "result/checks").as_array().expect("checks");
    assert_eq!(checks.len(), 12);
    let menu = st.menu().expect("menu");
    let g = menu.items[12].1.clone();
    let g_t = transpose(&g);
    let mut want_items: Vec<usize> = (0..menu.items.len())
        .filter(|&i| exact.kplus.index_of_matrix(&matmul(&menu.items[i].1, &g_t), &exact.model).is_some())
        .collect();
    want_items.sort_unstable();
    assert_eq!(want_items.len(), 12);
    for (entry, &item) in checks.iter().zip(&want_items) {
        assert_eq!(field(entry, "item").as_i64(), Some(item as i64));
        let tw = menu.item_at(exact, mis_cap, item).expect("item_at");
        let want_rc = cuts::release_check(exact, &st, &([mis_cap as i64, item as i64], tw), Some(mis_cap as i64), None)
            .expect("release_check");
        assert_eq!(field(entry, "check"), &want_rc);
    }

    // 5. Pieces of a refused exit from Jumble (off-lattice pieces here).
    let (_, ex_ans) = h.observe_settled(r#"{"kind":"exit_pieces","limit":1000}"#);
    assert_eq!(field(&ex_ans, "state").as_str(), Some("complete"));
    assert_eq!(field(&ex_ans, "result/allowed"), &Value::Bool(false));
    assert_eq!(field(&ex_ans, "result/reason").as_str(), Some("off_lattice"));
    assert_eq!(field(&ex_ans, "result/total").as_i64(), Some(st.off_lattice_count() as i64));

    // Also test on-lattice solved state: nu defined (all zeros), correction check predicts exact nu row, exit allowed!
    let h_sol = Harness::new("on-lattice");
    h_sol.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let (_, nu_on) = h_sol.observe_settled(r#"{"kind":"nu","corrections":[[0,1],[5,1]]}"#);
    assert_eq!(field(&nu_on, "state").as_str(), Some("complete"));
    assert_eq!(field(&nu_on, "result/nu/defined"), &Value::Bool(true));
    assert_eq!(field(&nu_on, "result/nu/is_zero"), &Value::Bool(true));
    let cat = corrections::catalogue().expect("cat");
    let expected_pred = cat.predict(&nu::NuVector::ZERO, &[(0, 1), (5, 1)]).expect("predict");
    assert_eq!(field(&nu_on, "result/check/predicted"), &expected_pred.to_json());
    assert_eq!(field(&nu_on, "result/check/labels_not_predicted"), &Value::Bool(true));
    // Unknown correction id refused with KN2:input.named_object_invalid.
    let (_, nu_bad) = h_sol.observe_settled(r#"{"kind":"nu","corrections":[[99,1]]}"#);
    assert_eq!(field(&nu_bad, "state").as_str(), Some("refused"));
    assert_eq!(field(&nu_bad, "refusal/code").as_str(), Some("KN2:input.named_object_invalid"));
    // Exit allowed on solved state.
    let (_, ex_ok) = h_sol.observe_settled(r#"{"kind":"exit_pieces"}"#);
    assert_eq!(field(&ex_ok, "state").as_str(), Some("complete"));
    assert_eq!(field(&ex_ok, "result/allowed"), &Value::Bool(true));
    assert_eq!(field(&ex_ok, "result/total").as_i64(), Some(0));
}

// ================================================================================================
// What must never happen (1 to 6)
// ================================================================================================

/// Never 1: An answer of another head, solve or cap is given as the present one; an overtaken
/// question answers after the newer one.
#[test]
fn never1_stale_head_solve_cap_or_overtaken_question() {
    let mut h = Harness::new("never1");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);
    let head1 = h.current_head_digest();

    let held = Arc::new(AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::<(String, String, u64)>::new()));
    let (held_c, seen_c) = (held.clone(), seen.clone());
    let probe: Probe = Arc::new(move |digest, kind, look, flag| {
        if look == 0 {
            seen_c.lock().unwrap().push((digest.to_owned(), kind.to_owned(), 0));
            let end = Instant::now() + Duration::from_secs(15);
            while held_c.load(Ordering::SeqCst) && !flag.load(Ordering::SeqCst) && Instant::now() < end {
                thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    });
    h.host_mut().jumble.probe = Some(probe);

    // 1a. Start covers(mis_cap) and hold it; overtake with straddlers(blocked_cap) -> old covers never answers.
    let req_old = format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#);
    let req_new = format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#);
    let (_, p1) = h.observe(&req_old);
    assert_eq!(field(&p1, "state").as_str(), Some("pending"));
    wait_until(|| seen.lock().unwrap().len() == 1, "first worker started");

    // Overtake with a newer question on another cap.
    let (_, p2) = h.observe(&req_new);
    assert_eq!(field(&p2, "state").as_str(), Some("pending"));
    assert_eq!(field(&p2, "kind").as_str(), Some("straddlers"));
    assert_eq!(field(&p2, "key/cap").as_i64(), Some(blocked_cap as i64));

    held.store(false, Ordering::SeqCst);
    let (_, got_new) = h.observe_settled(&req_new);
    assert_eq!(field(&got_new, "state").as_str(), Some("complete"));
    assert_eq!(field(&got_new, "kind").as_str(), Some("straddlers"));
    assert_eq!(field(&got_new, "key/cap").as_i64(), Some(blocked_cap as i64));
    assert_eq!(field(&got_new, "key/digest").as_str(), Some(head1.as_str()));

    // 1b. Change head (commit a twist) while a question is in flight: answer is never of the old head.
    held.store(true, Ordering::SeqCst);
    let n_before = seen.lock().unwrap().len();
    let (_, _) = h.observe(&req_old);
    wait_until(|| seen.lock().unwrap().len() > n_before, "covers restarted");
    assert_eq!(h.press("KeyJ"), M6H_PRESS_COMMITTED);
    let head2 = h.current_head_digest();
    assert_ne!(head2, head1);
    // Before display adopts head2, answer must be pending with head2's key (never head1's).
    let (_, mid) = h.observe(&req_old);
    assert_eq!(field(&mid, "state").as_str(), Some("pending"));
    assert_eq!(field(&mid, "key/digest").as_str(), Some(head2.as_str()));
    held.store(false, Ordering::SeqCst);
    h.settle();
    let (_, after_head) = h.observe_settled(&req_old);
    assert_eq!(field(&after_head, "key/digest").as_str(), Some(head2.as_str()));

    // Also verify a query already cached in `kept` for head1 (`req_new`) is never served stale for
    // head2: it must recompute for head2 and match head2's exact kernel result.
    let n_before_cached = seen.lock().unwrap().len();
    let (_, re_new) = h.observe_settled(&req_new);
    assert_eq!(field(&re_new, "key/digest").as_str(), Some(head2.as_str()));
    assert!(
        seen.lock().unwrap().len() > n_before_cached,
        "head1 cached answer must not be reused for head2"
    );
    let st2 = h.current_state();
    let expected2 = st2.clone().straddler_set(&models().1, blocked_cap, None).expect("straddler_set");
    assert_eq!(field(&re_new, "state").as_str(), Some("complete"));
    assert_eq!(field(&re_new, "result/blocked"), &Value::Bool(!expected2.certificates.is_empty()));
    assert_eq!(field(&re_new, "result/total").as_i64(), Some(expected2.certificates.len() as i64));

    // 1c. Switch to another solve: cached answer from solve 1 is never returned for solve 2.
    let opening1 = field(&after_head, "key/opening").as_str().unwrap().to_owned();
    h.switch_session("never1-other", Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let (_, other_ans) = h.observe_settled(&req_new);
    assert_ne!(field(&other_ans, "key/opening").as_str(), Some(opening1.as_str()));
    assert_eq!(field(&other_ans, "key/digest").as_str(), Some(head1.as_str()));
}

/// Never 2: Anything here changes the solve, its journal, its undo or its caches, or writes a file.
#[test]
fn never2_no_mutation_of_solve_journal_undo_caches_or_files() {
    let h = Harness::new("never2");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);

    let files_before = snapshot_dir(&h.folder);
    let hist_before = h.solve_read(r#"{"read":"history.page","history":"mechanical","limit":50,"before":null,"at":null}"#);
    let cache_before = h.host_mut().turns_for_test().jumbled_cache_state().expect("cache state");
    let digest_before = h.current_head_digest();

    // Run all 5 observations (plus cut-off and cancelled queries).
    for req in [
        format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#),
        format!(r#"{{"kind":"straddlers","cap":{blocked_cap},"budget":5}}"#),
        format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#),
        r#"{"kind":"nu","corrections":[[0,1]]}"#.to_owned(),
        format!(r#"{{"kind":"seat_checks","cap":{mis_cap},"seat":1}}"#),
        r#"{"kind":"exit_pieces"}"#.to_owned(),
    ] {
        let (_, ans) = h.observe_settled(&req);
        assert_ne!(field(&ans, "state").as_str(), Some("failed"), "{req}: {ans:?}");
    }

    assert_eq!(h.current_head_digest(), digest_before, "head digest changed");
    assert_eq!(
        h.host_mut().turns_for_test().jumbled_cache_state().expect("cache state"),
        cache_before,
        "live state caches mutated"
    );
    let hist_after = h.solve_read(r#"{"read":"history.page","history":"mechanical","limit":50,"before":null,"at":null}"#);
    assert_eq!(hist_after, hist_before, "journal / undo history changed");
    assert_eq!(snapshot_dir(&h.folder), files_before, "session files modified or created");
}

/// Never 3: The thread that draws waits for one of these; a stop is heard later than one item of the
/// work; two long searches run at once.
#[test]
fn never3_frame_thread_never_waits_stop_within_one_item_and_no_parallel_searches() {
    let h = Harness::new("never3");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);

    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let hold_look = Arc::new(AtomicU64::new(3));
    let last_look = Arc::new(AtomicU64::new(0));
    let first_kind_seen = Arc::new(AtomicBool::new(false));
    let (gate, pass) = clock::Gate::new();

    let (active_c, peak_c, hold_c, last_c, fk_c) =
        (active.clone(), peak.clone(), hold_look.clone(), last_look.clone(), first_kind_seen.clone());
    let probe: Probe = Arc::new(move |_, kind, look, _flag| {
        if look == 0 {
            let cur = active_c.fetch_add(1, Ordering::SeqCst) + 1;
            peak_c.fetch_max(cur, Ordering::SeqCst);
            if kind == "covers" {
                fk_c.store(true, Ordering::SeqCst);
            }
        }
        last_c.store(look, Ordering::SeqCst);
        if kind == "covers" && look == hold_c.load(Ordering::SeqCst) {
            pass.block();
        }
        Ok(())
    });
    // Track thread exit cleanly by also testing sequential concurrency via a second probe test below.
    h.host_mut().jumble.probe = Some(probe);

    // Hold covers at look 3.
    let req_covers = format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#);
    let (_, ans) = h.observe(&req_covers);
    assert_eq!(field(&ans, "state").as_str(), Some("pending"));
    gate.wait_arrived("covers reached look 3");

    // 3a. Frame-thread calls return immediately while worker is held.
    gate.check_call("frame thread waited", || {
        let (_, p) = h.observe(&req_covers);
        assert_eq!(field(&p, "state").as_str(), Some("pending"));
        // SAFETY: live handle.
        unsafe {
            assert_eq!(m6h_pump(h.host), M6H_OK);
            let mut frame = M6hFrame::default();
            assert_eq!(m6h_frame(h.host, &mut frame), M6H_OK);
        }
    });

    // 3b. Ask a second long search (straddlers) while covers is still held: must cancel covers and NOT
    // spawn a second worker until covers finishes (peak active workers == 1), AND covers must stop at look 3!
    let req_strad = format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#);
    gate.check_call("frame thread waited on overtaking search", || {
        let (_, p2) = h.observe(&req_strad);
        assert_eq!(field(&p2, "state").as_str(), Some("pending"));
    });
    // While covers is still held, straddlers has NOT started a second thread.
    assert_eq!(active.load(Ordering::SeqCst), 1, "a second long search started while first was running");

    // Release hold: covers must hear stop at look 3 (no look 4 before ending) and then straddlers runs.
    gate.release("frame thread waited");
    let (_, got_strad) = h.observe_settled(&req_strad);
    assert_eq!(field(&got_strad, "state").as_str(), Some("complete"));
    assert_eq!(field(&got_strad, "kind").as_str(), Some("straddlers"));

    // Explicit check of stop-within-one-item: hold covers at look 4, send explicit cancel, verify look stops at 4!
    let looks_covers = Arc::new(Mutex::new(Vec::<u64>::new()));
    let (gate2, pass2) = clock::Gate::new();
    let lc = looks_covers.clone();
    let probe2: Probe = Arc::new(move |_, kind, look, _| {
        if kind == "covers" {
            lc.lock().unwrap().push(look);
            if look == 4 {
                pass2.block();
            }
        }
        Ok(())
    });
    h.host_mut().jumble.probe = Some(probe2.clone());
    let (_, _) = h.observe(&req_covers);
    gate2.wait_arrived("covers reached look 4");
    h.host_mut().jumble.probe = None;
    gate2.did_not_wait("cancel waited on covers worker", || {
        let (_, can) = h.observe(&format!(r#"{{"kind":"covers","cap":{mis_cap},"cancel":true}}"#));
        assert_eq!(field(&can, "state").as_str(), Some("cancelled"));
    });
    clock::wait_until("cancelled covers worker exited", || {
        let refs = Arc::strong_count(&probe2);
        if refs == 1 {
            Ok(())
        } else {
            Err(refs)
        }
    });
    let recorded = looks_covers.lock().unwrap().clone();
    assert_eq!(recorded.last().copied(), Some(4), "stop heard later than one item: looks={recorded:?}");
    assert!(peak.load(Ordering::SeqCst) <= 2 && first_kind_seen.load(Ordering::SeqCst));
}

/// Never 4: A cut-off answer looks whole: a budget or a stop is said in the answer.
#[test]
fn never4_cutoff_or_stop_never_looks_whole() {
    let h = Harness::new("never4");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);

    // Budget cut-off on straddlers, covers, and seat_checks.
    for (tag, req) in [
        ("straddlers", format!(r#"{{"kind":"straddlers","cap":{blocked_cap},"budget":1}}"#)),
        ("covers", format!(r#"{{"kind":"covers","cap":{mis_cap},"budget":1}}"#)),
        ("seat_checks", format!(r#"{{"kind":"seat_checks","cap":{mis_cap},"seat":1,"budget":1}}"#)),
    ] {
        let (_, ans) = h.observe_settled(&req);
        assert_eq!(field(&ans, "state").as_str(), Some("cut_off"), "{tag}: {ans:?}");
        assert_eq!(field(&ans, "result"), &Value::Null, "{tag}: cut-off must not return result");
        assert_ne!(field(&ans, "cut_off"), &Value::Null, "{tag}: cut_off object required");
        assert_eq!(field(&ans, "cut_off/budget").as_i64(), Some(1), "{tag}: budget named");
    }

    // Explicit stop says cancelled.
    let (_, can) = h.observe(&format!(r#"{{"kind":"covers","cap":{mis_cap},"cancel":true}}"#));
    assert_eq!(field(&can, "state").as_str(), Some("cancelled"));
    assert_eq!(field(&can, "result"), &Value::Null);
    assert_eq!(field(&can, "cut_off/reason").as_str(), Some("cancelled"));
}

/// Never 5: A choice: the program lists in the model's own order and never ranks, recommends or picks.
#[test]
fn never5_model_order_and_no_choice() {
    let h = Harness::new("never5");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);

    // 1. Straddlers strictly ascending by piece id.
    let (_, s_ans) = h.observe_settled(&format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#));
    check_no_choice_keys(&s_ans);
    let pieces: Vec<i64> = field(&s_ans, "result/rows").as_array().unwrap().iter().map(|r| field(r, "piece").as_i64().unwrap()).collect();
    assert!(pieces.windows(2).all(|w| w[0] < w[1]), "straddlers not in ascending piece order");

    // 2. Covers strictly ascending by cap id.
    let (_, c_ans) = h.observe_settled(&format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#));
    check_no_choice_keys(&c_ans);
    let caps: Vec<i64> = field(&c_ans, "result/rows").as_array().unwrap().iter().map(|r| field(r, "cap").as_i64().unwrap()).collect();
    assert!(caps.windows(2).all(|w| w[0] < w[1]), "covers not in ascending cap order");

    // 3. Nu coordinates in NAMES order, catalogue in 0..35 id order.
    let (_, n_ans) = h.observe_settled(r#"{"kind":"nu"}"#);
    check_no_choice_keys(&n_ans);
    let cat_ids: Vec<i64> = field(&n_ans, "result/catalogue").as_array().unwrap().iter().map(|r| field(r, "id").as_i64().unwrap()).collect();
    assert_eq!(cat_ids, (0..36i64).collect::<Vec<_>>(), "catalogue not in fixed id order");

    // 4. Seat checks in strictly ascending menu-item order (NOT sorted by delta_N_c).
    let (_, sc_ans) = h.observe_settled(&format!(r#"{{"kind":"seat_checks","cap":{mis_cap},"seat":1}}"#));
    check_no_choice_keys(&sc_ans);
    let items: Vec<i64> = field(&sc_ans, "result/checks").as_array().unwrap().iter().map(|r| field(r, "item").as_i64().unwrap()).collect();
    assert!(items.windows(2).all(|w| w[0] < w[1]), "seat checks not in ascending menu-item order");

    // 5. Exit pieces strictly ascending by piece id.
    let (_, e_ans) = h.observe_settled(r#"{"kind":"exit_pieces","limit":1000}"#);
    check_no_choice_keys(&e_ans);
    let ep: Vec<i64> = field(&e_ans, "result/pieces").as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
    assert!(ep.windows(2).all(|w| w[0] < w[1]), "exit_pieces not in ascending piece order");
}

/// Never 6: An answer grows without a bound: say the largest size, and page it where it can pass 1,000 rows.
#[test]
fn never6_bounded_size_and_paging_past_1000_rows() {
    let h = Harness::new("never6");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let exact = &models().1;
    assert!(st.off_lattice_count() > 1000, "state has > 1,000 off-lattice pieces: {}", st.off_lattice_count());

    // Reject out-of-range limits and oversized correction sets.
    assert_eq!(h.observe_raw(r#"{"kind":"exit_pieces","limit":0}"#), M6H_E_INVALID_ARGUMENT);
    assert_eq!(
        h.observe_raw(&format!(r#"{{"kind":"exit_pieces","limit":{}}}"#, MAX_PAGE_ROWS + 1)),
        M6H_E_INVALID_ARGUMENT
    );
    assert_eq!(
        h.observe_raw(&format!(r#"{{"kind":"straddlers","cap":0,"limit":{}}}"#, MAX_PAGE_ROWS + 1)),
        M6H_E_INVALID_ARGUMENT
    );
    let big_set = vec!["[0,1]"; MAX_CORRECTION_SET + 1].join(",");
    assert_eq!(h.observe_raw(&format!(r#"{{"kind":"nu","corrections":[{big_set}]}}"#)), M6H_E_INVALID_ARGUMENT);

    // Walk ALL pages of exit_pieces (>> 1,000 off-lattice pieces) and verify exact reconstruction & bounds.
    let mut seen_exit = Vec::new();
    let mut after: Option<i64> = None;
    let mut pages = 0usize;
    loop {
        let after_json = after.map_or("null".to_owned(), |n| n.to_string());
        let (raw, ans) = h.observe_settled(&format!(r#"{{"kind":"exit_pieces","limit":1000,"after":{after_json}}}"#));
        assert_eq!(field(&ans, "state").as_str(), Some("complete"));
        assert!(raw.len() <= MAX_PAGE_BYTES + 4096, "page exceeded byte bound: {}", raw.len());
        let batch = field(&ans, "result/pieces").as_array().unwrap();
        assert!(batch.len() <= MAX_PAGE_ROWS);
        for v in batch {
            seen_exit.push(v.as_i64().unwrap() as u32);
        }
        pages += 1;
        match field(&ans, "result/next").as_i64() {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert!(pages >= 2, "expected multiple pages for > 1,000 pieces, got {pages}");
    let want_exit: Vec<u32> = (0..NP as u32).filter(|&p| st.pose_of(p as usize).kidx().is_none()).collect();
    assert_eq!(seen_exit, want_exit, "paged exit_pieces lost or duplicated pieces");

    // Walk ALL pages of straddlers (using limit=50 to test multi-page cursoring and byte bound).
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);
    let want_strad = st.clone().straddler_set(exact, blocked_cap, None).expect("straddler_set");
    let mut seen_strad = Vec::new();
    let mut after_s: Option<i64> = None;
    let mut spages = 0usize;
    loop {
        let after_json = after_s.map_or("null".to_owned(), |n| n.to_string());
        let (raw, ans) =
            h.observe_settled(&format!(r#"{{"kind":"straddlers","cap":{blocked_cap},"limit":50,"after":{after_json}}}"#));
        assert_eq!(field(&ans, "state").as_str(), Some("complete"));
        assert!(raw.len() <= MAX_PAGE_BYTES + 4096, "straddler page exceeded bound: {}", raw.len());
        let batch = field(&ans, "result/rows").as_array().unwrap();
        assert!(batch.len() <= 50);
        for row in batch {
            seen_strad.push(field(row, "piece").as_i64().unwrap() as u32);
        }
        spages += 1;
        match field(&ans, "result/next").as_i64() {
            Some(next) => after_s = Some(next),
            None => break,
        }
    }
    assert_eq!(seen_strad, want_strad.pieces, "paged straddlers mismatch");
    assert!(spages >= 1);

    // Walk ALL pages of covers (limit=20 -> 4 pages of 20 = 80 meeting caps).
    let mut seen_cov = Vec::new();
    let mut after_c: Option<i64> = None;
    let mut cpages = 0usize;
    loop {
        let after_json = after_c.map_or("null".to_owned(), |n| n.to_string());
        let (raw, ans) =
            h.observe_settled(&format!(r#"{{"kind":"covers","cap":{mis_cap},"limit":20,"after":{after_json}}}"#));
        assert_eq!(field(&ans, "state").as_str(), Some("complete"));
        assert!(raw.len() <= MAX_PAGE_BYTES + 4096);
        let batch = field(&ans, "result/rows").as_array().unwrap();
        assert!(batch.len() <= 20);
        for row in batch {
            seen_cov.push(field(row, "cap").as_i64().unwrap());
        }
        cpages += 1;
        match field(&ans, "result/next").as_i64() {
            Some(next) => after_c = Some(next),
            None => break,
        }
    }
    assert_eq!((cpages, seen_cov.len()), (4, 80));
    assert_eq!(seen_cov.iter().copied().collect::<BTreeSet<_>>().len(), 80);
}

/// Release cost measurement on a 200-letter state (run explicitly with `--release -- --ignored --nocapture`).
#[test]
#[ignore]
fn measure_release_costs_200_letters() {
    let h = Harness::new("cost-200");
    let letters = fixture_letters(&menu_ia_path(), 200);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let st = h.current_state();
    let exact = &models().1;
    // Warm shared tables first so we report steady-state per-observation costs.
    let _ = c600_jumble::observe::tables(exact);
    let (blocked_cap, mis_cap) = find_blocked_and_misaligned_caps(&st);
    eprintln!("200-letter state: off_lattice={}, blocked_cap={blocked_cap}, mis_cap={mis_cap}", st.off_lattice_count());

    for (label, req) in [
        ("straddlers", format!(r#"{{"kind":"straddlers","cap":{blocked_cap},"limit":1000}}"#)),
        ("covers", format!(r#"{{"kind":"covers","cap":{mis_cap},"limit":80}}"#)),
        ("nu+check", r#"{"kind":"nu","corrections":[[0,1],[5,-1]]}"#.to_owned()),
        ("seat_checks", format!(r#"{{"kind":"seat_checks","cap":{mis_cap},"seat":1}}"#)),
        ("exit_pieces", r#"{"kind":"exit_pieces","limit":1000}"#.to_owned()),
    ] {
        let t0 = Instant::now();
        let (raw, ans) = h.observe_settled(&req);
        let dt = t0.elapsed();
        eprintln!(
            "COST {label}: {:.2} ms, state={:?}, bytes={}",
            dt.as_secs_f64() * 1000.0,
            field(&ans, "state").as_str(),
            raw.len()
        );
    }

    // Also measure on-lattice nu + correction check (using solved state where nu::tables runs).
    let h_sol = Harness::new("cost-nu-on-lattice");
    h_sol.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let t0 = Instant::now();
    let (raw, ans) = h_sol.observe_settled(r#"{"kind":"nu","corrections":[[0,1],[5,-1]]}"#);
    eprintln!(
        "COST nu+check(on-lattice cold): {:.2} ms, state={:?}, bytes={}",
        t0.elapsed().as_secs_f64() * 1000.0,
        field(&ans, "state").as_str(),
        raw.len()
    );
    let t1 = Instant::now();
    let (raw2, ans2) = h_sol.observe_settled(r#"{"kind":"nu","corrections":[[1,1],[2,1]]}"#);
    eprintln!(
        "COST nu+check(on-lattice warm): {:.2} ms, state={:?}, bytes={}",
        t1.elapsed().as_secs_f64() * 1000.0,
        field(&ans2, "state").as_str(),
        raw2.len()
    );

    // Also verify straddlers > 1,000 rows paging on the 200-letter state if a blocked cap has > 1,000 straddlers.
    let mut big_cap = None;
    for c in (0..POLES).step_by(7) {
        let mut p = st.clone();
        if p.classify(exact, c, false, true, None).unwrap().status() == Status::Blocked {
            let set = p.straddler_set(exact, c, None).unwrap();
            if set.pieces.len() > 1000 {
                big_cap = Some((c, set.pieces.len()));
                break;
            }
        }
    }
    eprintln!("200-letter big blocked cap (>1000 straddlers): {big_cap:?}");
}

// ================================================================================================
// The gauges' questions: `after` and `trend` (K2, package P8-H)
// ================================================================================================

fn play(state: &mut State, word: &[(u32, u64)]) {
    let exact = &models().1;
    for &(cap, item) in word {
        let twist = state.menu().expect("a menu").item_at(exact, cap as usize, item as usize).expect("an item");
        assert_eq!(state.apply(exact, &twist, None, &[]).expect("no engine error").status, Status::Admissible);
    }
}

/// The menu that the words of these tests are of.
fn letters_menu() -> &'static Arc<Menu> {
    static MENU: OnceLock<Arc<Menu>> = OnceLock::new();
    MENU.get_or_init(|| {
        let file = json::parse(&std::fs::read(menu_ia_path()).expect("fixture")).expect("JSON");
        Arc::new(Menu::from_record(&models().1, file.get("menu").expect("menu")).expect("menu"))
    })
}

/// The letters of a word as the window names them and as the preview of a menu word takes them.
fn letters_json(word: &[(u32, u64)]) -> Value {
    let (set, order) = (&letters_menu().identity, &letters_menu().order);
    let letter = |&(cap, item): &(u32, u64)| {
        let request = c600_kernel::request::menu_request(set, order, item);
        let menu = json::object([("set", Value::String(set.clone())), ("order", Value::String(order.clone()))]);
        let letter = json::object([
            ("request", Value::String(String::from_utf8(request).expect("text"))),
            ("operation", json::object([("kind", Value::String("menu_direct".to_owned()))])),
            ("menu", menu),
        ]);
        json::object([("cap", Value::Int(i64::from(cap))), ("letter", letter)])
    };
    Value::Array(word.iter().map(letter).collect())
}

fn after_request(word: &[(u32, u64)], cap: Option<u32>) -> String {
    let cap = cap.map_or(Value::Null, |cap| Value::Int(i64::from(cap)));
    let kind = Value::String("after".to_owned());
    json::object([("kind", kind), ("letters", letters_json(word)), ("cap", cap)]).canonical()
}

/// SplitMix64.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    /// A legal word of `n` turns from `state`.
    fn word(&mut self, state: &State, n: usize) -> Vec<(u32, u64)> {
        let (exact, mut end, mut word) = (&models().1, state.clone(), Vec::new());
        let menu = state.menu().expect("a menu");
        while word.len() < n {
            let (cap, item) = (self.below(POLES), self.below(menu.items.len()));
            let twist = menu.item_at(exact, cap, item).expect("an item");
            let moves = *twist.matrix != identity4();
            if moves && end.apply(exact, &twist, None, &[]).expect("no engine error").status == Status::Admissible {
                word.push((cap as u32, item as u64));
            }
        }
        word
    }
}

/// The start of the acceptance words with this name, one that a reader may see.
fn visible_start(name: &str) -> Vec<(u32, u64)> {
    let file = std::fs::read(checkout().join("renderer/shell/k2_reference/ej_words.json")).expect("ej_words.json");
    let file = json::parse(&file).expect("JSON");
    let starts = field(&file, "states").as_array().expect("states");
    let start = starts.iter().find(|start| field(start, "name").as_str() == Some(name)).expect("the start");
    assert_eq!(field(start, "hidden"), &Value::Bool(false));
    let pair = |pair: &Value| {
        let pair = pair.as_array().expect("a turn");
        (pair[0].as_i64().unwrap() as u32, pair[1].as_i64().unwrap() as u64)
    };
    field(start, "word").as_array().expect("a word").iter().map(pair).collect()
}

/// What the reads of their own say of a state, slowly: N, the blocked caps, the pieces across `cap`, those at each height
/// and the largest height above 6.
#[derive(Debug, PartialEq)]
struct Slow {
    n: i64,
    blocked: Vec<i64>,
    across: i64,
    heights: Vec<i64>,
    above_6: i64,
    largest: Option<i64>,
}

fn slow_n(state: &State) -> i64 {
    observe::seam_cells_until(&models().1, state, Cancel::NEVER).expect("the misaligned cells").cells.len() as i64
}

/// The pieces at the heights 2, 4 and 6 and above 6, and the largest height above 6.
fn slow_heights(state: &State) -> ([i64; 4], Option<i64>) {
    let (totals, _) = observe::height_totals_until(&models().1, state, 1, Cancel::NEVER).expect("the heights");
    let count = |key: &str| field(&totals, &format!("height_counts/{key}")).as_i64();
    (["n_2", "n_4", "n_6", "n_above_6"].map(|key| count(key).expect("a count")), count("max_above_6"))
}

fn slowly(state: &State, cap: u32) -> Slow {
    let exact = &models().1;
    let survey = state.clone().survey(exact, &(0..POLES).collect::<Vec<_>>(), None).expect("survey");
    let blocked: Vec<i64> = (0..).zip(&survey).filter(|(_, &s)| s == Status::Blocked).map(|(cap, _)| cap).collect();
    let rims = cuts::rim_summary(exact, &mut state.clone(), None, None).expect("the rims");
    let rims = field(&rims, "rows").as_array().expect("rows").to_vec();
    let of_rims: Vec<i64> =
        (0..).zip(&rims).filter(|(_, r)| field(r, "blocked") == &Value::Bool(true)).map(|(c, _)| c).collect();
    assert_eq!(blocked, of_rims, "the survey and the rim summary name the same blocked caps");
    let ([heights @ .., above_6], largest) = slow_heights(state);
    Slow {
        n: slow_n(state),
        blocked,
        across: state.clone().straddler_set(exact, cap as usize, None).expect("straddlers").pieces.len() as i64,
        heights: heights.to_vec(),
        above_6,
        largest,
    }
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().expect("a list").iter().map(|n| n.as_i64().expect("a whole number")).collect()
}

/// Every number of a complete `after` against the two states that it compares.
fn says(answer: &Value, cap: u32, head: &str, now: &Slow, then: &Slow) {
    assert_eq!(field(answer, "state").as_str(), Some("complete"), "{}", answer.canonical());
    assert_eq!((field(answer, "key/digest").as_str(), field(answer, "result/head").as_str()), (Some(head), Some(head)));
    let number = |path: &str| field(answer, &format!("result/{path}")).as_i64();
    for (side, slow) in [("now", now), ("then", then)] {
        assert_eq!(number(&format!("n/{side}")), Some(slow.n), "N {side}");
        assert_eq!(number(&format!("blocked/{side}")), Some(slow.blocked.len() as i64), "blocked caps {side}");
        assert_eq!(number(&format!("cap/{side}")), Some(slow.across), "pieces across cap {cap} {side}");
        assert_eq!(ints(field(answer, &format!("result/heights/{side}"))), slow.heights, "heights {side}");
        assert_eq!(number(&format!("above_6/{side}")), Some(slow.above_6), "above 6 {side}");
        let largest = slow.largest.map_or(Value::Null, Value::Int);
        assert_eq!(field(answer, &format!("result/largest/{side}")), &largest, "the largest height above 6 {side}");
    }
    assert_eq!(number("cap/id"), Some(i64::from(cap)));
    let stay: Vec<i64> = now.blocked.iter().copied().filter(|cap| then.blocked.contains(cap)).collect();
    assert_eq!(ints(field(answer, "result/blocked/stay")), stay, "the caps that stay blocked, by their number");
    // The answer has these fields and no other: none compares two words, and none is a sum over several.
    let fields: Vec<&str> = field(answer, "result").as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(fields, ["above_6", "blocked", "cap", "head", "heights", "kind", "largest", "n"]);
    check_no_choice_keys(answer);
}

/// Test 1: `after` says what doing it says, for `words` random legal words of one to four turns. The named cap is in turn
/// one that is blocked now and any one.
fn after_equals_doing_it(tag: &str, start: &[(u32, u64)], words: u64) {
    let h = Harness::new(tag);
    h.open_after(start);
    let (exact, state) = (&models().1, h.current_state());
    let (head, now) = (state.digest(exact), slowly(&state, 0));
    let mut draw = Draw(start.len() as u64);
    for at in 0..words {
        let word = draw.word(&state, 1 + draw_len(at));
        let cap =
            if at % 2 == 0 { now.blocked[draw.below(now.blocked.len())] as u32 } else { draw.below(POLES) as u32 };
        let mut end = state.clone();
        play(&mut end, &word);
        let across = state.clone().straddler_set(exact, cap as usize, None).expect("straddlers").pieces.len() as i64;
        let now = Slow { across, blocked: now.blocked.clone(), heights: now.heights.clone(), ..now };
        let (_, answer) = h.observe_settled(&after_request(&word, Some(cap)));
        says(&answer, cap, &head, &now, &slowly(&end, cap));
    }
    assert_eq!(h.current_head_digest(), head, "the solve stands where it stood");
}

/// Three turns, the length of a repair, more often than one, two or four.
fn draw_len(at: u64) -> usize {
    [2, 0, 2, 1, 2, 3][(at % 6) as usize]
}

#[test]
fn after_equals_doing_it_at_height_2() {
    after_equals_doing_it("after-2-early", &fixture_letters(&menu_ia_path(), 3), 10);
    after_equals_doing_it("after-2", &fixture_letters(&menu_ia_path(), 40), 10);
}

#[test]
fn after_equals_doing_it_at_height_6() {
    after_equals_doing_it("after-6", &visible_start("EJ6"), 15);
}

#[test]
fn after_equals_doing_it_at_height_8() {
    after_equals_doing_it("after-8", &visible_start("EJ8"), 15);
}

/// The same with fifty words at each height (run explicitly with `--release -- --ignored`).
#[test]
#[ignore = "long"]
fn after_equals_doing_it_fifty_times_at_each_height() {
    let starts = [fixture_letters(&menu_ia_path(), 40), visible_start("EJ6"), visible_start("EJ8")];
    thread::scope(|scope| {
        for (at, start) in starts.iter().enumerate() {
            scope.spawn(move || after_equals_doing_it(&format!("fifty-{at}"), start, 50));
        }
    });
}

/// The turn that undoes `turn`.
fn undoing((cap, item): (u32, u64), state: &State) -> (u32, u64) {
    let (exact, menu) = (&models().1, state.menu().expect("a menu"));
    let turns = menu.for_cap(exact, cap as usize).expect("the cap's turns");
    let back = transpose(&turns[item as usize].matrix);
    (cap, turns.iter().position(|turn| *turn.matrix == back).expect("the menu has every turn's inverse") as u64)
}

/// Test 2: the word that undoes the last commit gives `then` = the state before it.
#[test]
fn after_the_word_that_undoes_the_last_one_the_state_before_it_stands() {
    let h = Harness::new("undoes");
    let letters = fixture_letters(&menu_ia_path(), 12);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters[..9]);
    let (before, exact) = (h.current_state(), &models().1);
    h.commit_word(&letters[9..]);
    h.settle();
    let state = h.current_state();
    let back: Vec<_> = letters[9..].iter().rev().map(|&turn| undoing(turn, &state)).collect();
    for cap in [57, 300, 301, 302] {
        let (_, answer) = h.observe_settled(&after_request(&back, Some(cap)));
        says(&answer, cap, &state.digest(exact), &slowly(&state, cap), &slowly(&before, cap));
    }
    // Another cap changes the answer to the same word only there: 57 again, which the program looks up in part.
    let (_, again) = h.observe_settled(&after_request(&back, Some(57)));
    says(&again, 57, &state.digest(exact), &slowly(&state, 57), &slowly(&before, 57));
    // Without a named cap the answer says so.
    let (_, answer) = h.observe_settled(&after_request(&back, None));
    assert_eq!((field(&answer, "result/cap"), field(&answer, "key/cap")), (&Value::Null, &Value::Null));
}

/// The gauges show what a preview would bring also where N is 0: at the start, for a turn that keeps every piece on the
/// lattice, and for the first jumble twist after it.
#[test]
fn after_answers_where_nothing_is_misaligned_too() {
    let h = Harness::new("lattice");
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let (exact, start) = (&models().1, h.current_state());
    let menu = start.menu().expect("a menu");
    let item = |lattice: bool| {
        let fits = |item: u64| {
            let twist = menu.item_at(exact, 57, item as usize).expect("an item");
            twist.kidx != Some(0) && twist.kidx.is_some() == lattice
        };
        (0..menu.items.len() as u64).find(|&item| fits(item)).expect("such a turn")
    };
    let (keeps, jumbles) = ((57, item(true)), (57, item(false)));
    for (committed, word) in [(None, vec![keeps]), (None, vec![jumbles]), (Some(keeps), vec![jumbles])] {
        committed.into_iter().for_each(|turn| h.turn(turn));
        let (state, cap) = (h.current_state(), 57);
        let mut end = state.clone();
        play(&mut end, &word);
        let (now, then) = (slowly(&state, cap), slowly(&end, cap));
        assert_eq!((now.n, now.blocked.len(), then.n > 0), (0, 0, word == [jumbles]));
        let (_, answer) = h.observe_settled(&after_request(&word, Some(cap)));
        says(&answer, cap, &state.digest(exact), &now, &then);
    }
}

/// The largest height is there while a piece stands above 6, and goes with the last one: the start EJ8 played up to its
/// first turn that brings a height of 8, and the turn that undoes it.
#[test]
fn the_largest_height_goes_with_the_last_piece_above_6() {
    let (start, exact) = (visible_start("EJ8"), &models().1);
    // Between a prefix without a height above 6, whose state is `before`, and one with it lies a turn that brings it.
    let (mut below, mut above, mut before) = (0, start.len(), State::new(Some(letters_menu().clone())));
    while above - below > 1 {
        let (middle, mut state) = ((below + above) / 2, before.clone());
        play(&mut state, &start[below..middle]);
        match slow_heights(&state).1 {
            Some(_) => above = middle,
            None => (below, before) = (middle, state),
        }
    }
    let h = Harness::new("largest");
    h.open_after(&start[..above]);
    let state = h.current_state();
    let back = [undoing(start[below], &state)];
    let (now, then) = (slowly(&state, 57), slowly(&before, 57));
    assert_eq!((now.largest, then.largest, then.heights[2] > 0), (Some(8), None, true), "from height 8 to 6");
    let (_, answer) = h.observe_settled(&after_request(&back, Some(57)));
    says(&answer, 57, &state.digest(exact), &now, &then);
    assert_eq!(field(&answer, "result/largest").canonical(), r#"{"now":8,"then":null}"#);
    // The newest step of the trend counts the pieces above 6, too. Its walk back through the whole start isn't waited for.
    let step = Step::slow(h.head_step(), &state);
    assert!(step.heights[3] > 0);
    let newest = || {
        let (_, answer) = h.observe(r#"{"kind":"trend"}"#);
        let row = answer.get("result")?.get("steps")?.as_array()?.last()?.clone();
        (row.as_array()?[1] != Value::Null).then(|| Step::read(&row))
    };
    wait_until(|| newest().is_some(), "the newest step is counted");
    assert_eq!(newest(), Some(step));
}

/// Test 3: an answer that was computed at one head is never given at another. A turn between the question and the answer
/// drops it, and one between two answers makes the program compute anew.
#[test]
fn an_answer_of_an_older_head_is_not_delivered() {
    let h = Harness::new("older-head");
    let letters = fixture_letters(&menu_ia_path(), 6);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters[..3]);
    let word = [letters[3]];
    let (gate, pass) = clock::Gate::new();
    let probe: Probe = Arc::new(move |_, _, look, _| {
        if look == 5 {
            pass.block();
        }
        Ok(())
    });
    h.host_mut().jumble.probe = Some(probe);
    for (at, request) in [after_request(&word, Some(57)), r#"{"kind":"trend","after_step":0,"limit":500}"#.to_owned()]
        .into_iter()
        .enumerate()
    {
        assert_eq!(field(&h.observe(&request).1, "state").as_str(), Some("pending"));
        if at == 0 {
            gate.wait_arrived("the worker is at work");
        }
        h.turn(letters[3 + at]);
        if at == 0 {
            gate.release("the turn waited for the worker");
        }
        let (now, state) = (h.current_head_digest(), h.current_state());
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let (_, answer) = h.observe(&request);
            assert_eq!(field(&answer, "key/digest").as_str(), Some(now.as_str()));
            if field(&answer, "result") != &Value::Null {
                assert_eq!(field(&answer, "result/head").as_str(), Some(now.as_str()));
            }
            if field(&answer, "state").as_str() == Some("complete") {
                if at == 0 {
                    assert_eq!(field(&answer, "result/n/now").as_i64(), Some(slow_n(&state)));
                } else {
                    let steps = field(&answer, "result/steps").as_array().unwrap();
                    assert_eq!(Step::read(steps.last().unwrap()), Step::slow(h.head_step(), &state));
                }
                break;
            }
            assert!(Instant::now() < deadline, "{}", answer.canonical());
            thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Test 3: closing or changing the solve while an answer is computed leaves no thread behind and no answer. The worker
/// waits in its fourth look at the flag until the flag is up, so it ends by being told to and in no other way.
#[test]
fn no_worker_outlives_its_solve() {
    let mut h = Harness::new("outlives");
    let letters = fixture_letters(&menu_ia_path(), 4);
    let requests = [after_request(&letters[3..], Some(57)), r#"{"kind":"trend"}"#.to_owned()];
    // The control at the close counts the turns that the host has shown, so they are made while the solve is open.
    let open = |h: &mut Harness, tag: &str| {
        h.open_fresh(tag, Puzzle::JumbleOn, &menu_ia_path(), &[]);
        letters[..3].iter().for_each(|&letter| h.turn(letter));
    };
    let held = || {
        let at_work = Arc::new(AtomicBool::new(false));
        let seen = at_work.clone();
        let probe: Probe = Arc::new(move |_, _, look, stop| {
            if look == 3 {
                seen.store(true, Ordering::SeqCst);
                let deadline = Instant::now() + Duration::from_secs(60);
                while !stop.load(Ordering::SeqCst) {
                    if Instant::now() > deadline {
                        return Err("nobody ended the worker".to_owned());
                    }
                    thread::sleep(Duration::from_millis(1));
                }
            }
            Ok(())
        });
        (probe, at_work)
    };
    for (at, (request, close)) in requests.iter().flat_map(|request| [(request, false), (request, true)]).enumerate() {
        open(&mut h, &format!("outlives-{at}"));
        let (probe, at_work) = held();
        h.host_mut().jumble.probe = Some(probe.clone());
        let (_, answer) = h.observe(request);
        assert_eq!(field(&answer, "state").as_str(), Some("pending"));
        wait_until(|| at_work.load(Ordering::SeqCst), "the worker is at work");
        h.host_mut().jumble.probe = None;
        assert_eq!(Arc::strong_count(&probe), 2, "the worker holds the other one");
        if close {
            // The control opens the folder again, which a reader of the journal would keep locked.
            let (mut pass, shown) = (0, field(&answer, "revision").as_i64().expect("a revision") as u64);
            // SAFETY: live handle and writable result.
            assert_eq!(unsafe { m6h_close_session(h.host, shown, &mut pass) }, M6H_OK, "{}", h.last_error());
            let (raw, check) = h.read_json(m6h_check);
            assert_eq!((pass, field(&check, "pass")), (1, &Value::Bool(true)), "{request}: {raw}");
            assert_eq!(field(&check, "reopen_error"), &Value::Null);
        } else {
            h.host_mut().retire_session().expect("retire_session");
        }
        assert_eq!(Arc::strong_count(&probe), 1, "a worker outlived its solve");
        let (_, off) = h.observe(request);
        assert_eq!((field(&off, "state").as_str(), field(&off, "result")), (Some("off"), &Value::Null));
    }
    // A host that goes while its worker works ends it, too.
    open(&mut h, "outlives-host");
    let (probe, at_work) = held();
    h.host_mut().jumble.probe = Some(probe.clone());
    h.observe(&requests[1]);
    wait_until(|| at_work.load(Ordering::SeqCst), "the worker is at work");
    drop(h);
    assert_eq!(Arc::strong_count(&probe), 1, "a worker outlived its host");
}

/// The preview of a word with a blocked turn takes a job, and says this at its end (`preview_commit.rs`).
const WORD_BLOCKED: &str = "KN2:input.word_blocked_prefix";

/// Test 4: what cannot be answered is refused with a sentence, and with the code that the preview of the same word has.
#[test]
fn what_cannot_be_answered_is_refused_with_a_sentence() {
    let mut h = Harness::new("refused");
    let request = after_request(&[(57, 1)], Some(57));
    let refusal = |h: &Harness, request: &str, state: &str| {
        let (_, answer) = h.observe_settled(request);
        assert_eq!(field(&answer, "state").as_str(), Some(state), "{}", answer.canonical());
        assert_eq!(field(&answer, "result"), &Value::Null);
        let words = field(&answer, "refusal/message").as_str().expect("a sentence").to_owned();
        assert!(words.starts_with(char::is_uppercase) && words.ends_with('.') && words.contains(' '), "{words}");
        assert!(!words.contains(['{', '"', '\n']) && !words.contains(".."), "{words}");
        (field(&answer, "refusal/code").as_str().expect("a code").to_owned(), words)
    };
    // No solve, and one with Jumble off.
    for kind in [request.as_str(), r#"{"kind":"trend"}"#] {
        assert_eq!(refusal(&h, kind, "off").0, "m6h:jumble.off");
    }
    h.open_session(Puzzle::JumbleOff, &menu_ia_path(), &[]);
    for kind in [request.as_str(), r#"{"kind":"trend"}"#] {
        let (code, words) = refusal(&h, kind, "off");
        assert_eq!((code.as_str(), words.starts_with("Jumble is off.")), ("m6h:jumble.off", true), "{words}");
    }

    // A cap that is none, and a question that is none, are answered as every malformed question here is.
    for bad in ["600", "-1", "1.5", "\"17\"", "[]"] {
        let raw = format!(r#"{{"kind":"after","letters":[],"cap":{bad}}}"#);
        assert_eq!(h.observe_raw(&raw), M6H_E_INVALID_ARGUMENT, "{bad}");
        let words = h.last_error();
        assert!(bad == "1.5" || words.contains("needs a cap in 0..599"), "{bad}: {words}");
    }
    for bad in
        [r#"{"kind":"after","cap":17}"#, r#"{"kind":"after","letters":{}}"#, r#"{"kind":"trend","after_step":-1}"#]
    {
        assert_eq!(h.observe_raw(bad), M6H_E_INVALID_ARGUMENT, "{bad}");
    }
    for limit in [0, MAX_PAGE_ROWS + 1] {
        assert_eq!(h.observe_raw(&format!(r#"{{"kind":"trend","limit":{limit}}}"#)), M6H_E_INVALID_ARGUMENT);
    }

    // Illegal words. The preview of a menu word refuses each of them with the same code.
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.switch_session("refused-word", Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let state = h.current_state();
    let blocked = slowly(&state, 0).blocked[0] as u32;
    let first = Draw(4).word(&state, 1)[0];
    let then_blocked = {
        let mut end = state.clone();
        play(&mut end, &[first]);
        slowly(&end, 0).blocked[0] as u32
    };
    let identity = state.menu().unwrap().items.iter().position(|item| item.1 == identity4()).unwrap() as u64;
    let turn = |cap: u32, item: u64| letters_json(&[(cap, item)]).as_array().unwrap()[0].clone();
    let changed = |change: &dyn Fn(&mut BTreeMap<String, Value>)| {
        let mut turn = turn(57, 1);
        let Value::Object(fields) = &mut turn else { unreachable!() };
        change(fields);
        turn
    };
    let within = |fields: &mut BTreeMap<String, Value>, key: &str, value: Value| {
        let Some(Value::Object(letter)) = fields.get_mut("letter") else { unreachable!() };
        letter.insert(key.to_owned(), value);
    };
    let words = [
        ("no turn", vec![]),
        ("a blocked first turn", vec![turn(blocked, 1)]),
        ("a blocked second turn", vec![turn(first.0, first.1), turn(then_blocked, 1)]),
        ("the item that moves nothing", vec![turn(57, identity)]),
        ("an item that the menu has not", vec![turn(57, 60)]),
        ("a cap that is none", vec![turn(600, 1)]),
        ("a second turn at a cap that is none", vec![turn(57, 1), turn(600, 1)]),
        ("a number", vec![Value::Int(1)]),
        ("a turn with a third field", vec![changed(&|fields| drop(fields.insert("more".to_owned(), Value::Null)))]),
        ("a turn without its cap", vec![changed(&|fields| drop(fields.remove("cap")))]),
        ("a letter with its cap inside", vec![changed(&|fields| within(fields, "cap", Value::Int(57)))]),
        ("a letter without a menu", vec![changed(&|fields| within(fields, "menu", Value::Null))]),
        ("a request that is no request", vec![changed(&|fields| within(fields, "request", Value::String("?".into())))]),
    ];
    for (name, word) in words {
        let kind = Value::String("after".to_owned());
        let asked = json::object([("kind", kind), ("letters", Value::Array(word.clone()))]).canonical();
        let (code, sentence) = refusal(&h, &asked, "refused");
        let turns = h.host_mut().turns_for_test();
        let draft = json::object([("draft", json::object([("letters", Value::Array(word))]))]);
        let receipt = turns.invoke("operation.preview", draft).expect("a receipt");
        let of_preview = receipt.status.code().unwrap_or_else(|| receipt.status.name());
        assert_eq!(code, if name.starts_with("a blocked") { WORD_BLOCKED } else { of_preview }, "{name}: {sentence}");
    }
}

/// A row of the trend: a commit's number, and N and the heights of the state after it.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    at: i64,
    n: i64,
    heights: [i64; 4],
}

impl Step {
    fn read(row: &Value) -> Step {
        let [at, n, heights] = row.as_array().expect("a row") else { panic!("{}", row.canonical()) };
        let heights = ints(heights).try_into().expect("four heights");
        Step { at: at.as_i64().expect("a step"), n: n.as_i64().expect("N"), heights }
    }

    fn slow(at: i64, state: &State) -> Step {
        Step { at, n: slow_n(state), heights: slow_heights(state).0 }
    }
}

/// The rows of a trend, walked page by page with `limit`, once every one is known.
fn whole_trend(h: &Harness, limit: usize) -> Vec<Step> {
    let (mut rows, mut from) = (Vec::new(), 0);
    loop {
        let (raw, answer) = h.observe_settled(&format!(r#"{{"kind":"trend","after_step":{from},"limit":{limit}}}"#));
        assert_eq!(field(&answer, "state").as_str(), Some("complete"), "{raw}");
        assert_eq!(field(&answer, "result/head").as_str(), Some(h.current_head_digest().as_str()));
        check_no_choice_keys(&answer);
        let page = field(&answer, "result/steps").as_array().unwrap();
        assert!(page.len() <= limit);
        rows.extend(page.iter().map(Step::read));
        match field(&answer, "result/next").as_i64() {
            Some(next) => {
                let last = rows.last().unwrap().at;
                assert_eq!((page.len(), last), (limit, next), "the next page begins after the last row");
                from = next;
            }
            None => return rows,
        }
    }
}

/// Test 5: after 40 commits with undo and redo the rows are what a slow count says, and undone steps are not in them.
#[test]
fn the_trend_equals_a_slow_count_with_undo_and_redo() {
    let h = Harness::new("trend");
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let trend = |h: &Harness| whole_trend(h, 7);
    assert_eq!(trend(&h), [], "Jumble went on, and nothing is committed yet");

    // The way that stands, and the steps that may be redone.
    let (mut way, mut undone, mut commits, mut draw) = (Vec::new(), Vec::new(), 0, Draw(5));
    while commits < 40 {
        match draw.below(10) {
            0..=1 if !way.is_empty() => {
                h.step("undo");
                undone.extend(way.pop());
            }
            2 if !undone.is_empty() => {
                h.step("redo");
                way.extend(undone.pop());
            }
            other => {
                let word = draw.word(&h.current_state(), if other == 3 { 4 } else { 1 });
                match word[..] {
                    [turn] => h.turn(turn),
                    _ => {
                        h.commit_word(&word);
                        h.settle();
                    }
                }
                (commits, undone) = (commits + 1, Vec::new());
                way.push(Step::slow(h.head_step(), &h.current_state()));
            }
        }
        // Now and then the window looks, so that an answer is built on what an earlier one left.
        if draw.below(4) == 0 {
            assert_eq!(trend(&h), way);
        }
    }
    assert_eq!(trend(&h), way);
    assert!(way.len() < 40 && way.last().unwrap().at > 40, "some commits were undone for good: {way:?}");
    // Far back and forth again, past what the walk has reached.
    for _ in 0..way.len() / 2 {
        h.step("undo");
        undone.extend(way.pop());
    }
    assert_eq!(trend(&h), way);
    while let Some(step) = undone.pop() {
        h.step("redo");
        way.push(step);
    }
    assert_eq!(trend(&h), way);

    // The same line after the solve is opened anew, when no N is known.
    h.host_mut().retire_session().expect("retire_session");
    let (kernel, exact) = models();
    let gate = h.host_mut().gate().expect("gate");
    let turns = Turns::resume(Opening {
        kernel: kernel.clone(),
        exact: Box::new(|| Ok(exact.clone())),
        folder: &h.folder,
        menu_file: &menu_ia_path(),
        overlay: None,
        gate: &gate,
        disk: None,
    });
    h.host_mut().start_session(turns.expect("Turns::resume"), &h.folder).expect("start_session");
    h.settle();
    assert_eq!(whole_trend(&h, MAX_PAGE_ROWS), way);
    let last = way.last().unwrap().at;
    let (_, answer) = h.observe_settled(&format!(r#"{{"kind":"trend","after_step":{last}}}"#));
    assert_eq!((field(&answer, "result/steps"), field(&answer, "result/next")), (&Value::Array(vec![]), &Value::Null));
}

/// The same state twice in one solve is two steps of the trend: a turn and its undoing are commits, too.
#[test]
fn a_state_that_comes_back_has_a_step_of_its_own() {
    let h = Harness::new("comes-back");
    let letters = fixture_letters(&menu_ia_path(), 4);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters[..3]);
    let (head, before) = (h.current_head_digest(), whole_trend(&h, 500));
    h.turn(letters[3]);
    h.turn(undoing(letters[3], &h.current_state()));
    assert_eq!(h.current_head_digest(), head, "the state is the one before");
    let now = whole_trend(&h, 500);
    assert_eq!((now.len(), &now[..3]), (5, &before[..]));
    assert_eq!(now[4], Step { at: now[4].at, ..before[2].clone() });
}

/// A way to another step and a new line from there: the trend has the steps that lead to where the solve stands, and none of
/// those that were left.
#[test]
fn the_trend_goes_where_the_solver_goes() {
    let h = Harness::new("ways");
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let mut draw = Draw(11);
    let mut turn = || {
        h.turn(draw.word(&h.current_state(), 1)[0]);
        Step::slow(h.head_step(), &h.current_state())
    };
    let first: Vec<Step> = (0..3).map(|_| turn()).collect();
    assert_eq!(whole_trend(&h, 500), first);
    let go = |row: &str, args: Value| {
        let receipt = h.host_mut().turns_for_test().invoke(row, args).expect("a way");
        assert_eq!(receipt.status.name(), "committed", "{row}: {:?}", receipt.status);
        h.settle();
    };
    go("session.branch.select", json::object([("head", Value::Int(first[1].at)), ("confirm", Value::Bool(true))]));
    assert_eq!(whole_trend(&h, 500), first[..2]);
    let other = turn();
    assert_eq!(whole_trend(&h, 500), [&first[..2], &[other]].concat());
    go("session.branch.open", json::object([("at", Value::Int(first[0].at))]));
    assert_eq!(whole_trend(&h, 500), first[..1]);
    let last = turn();
    assert_eq!(whole_trend(&h, 500), [&first[..1], &[last]].concat());
    // And back to the line that was left first, with its last step.
    go("session.branch.select", json::object([("head", Value::Int(first[2].at)), ("confirm", Value::Bool(true))]));
    assert_eq!(whole_trend(&h, 500), first);
}

/// A page of the trend gives what is known at once and `null` for the rest, the newest N first; it goes on beside the
/// frame, and neither side's questions stop the other's.
#[test]
fn the_trend_says_null_for_what_is_not_counted_yet() {
    let h = Harness::new("nulls");
    let letters = fixture_letters(&menu_ia_path(), 6);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let (gate, pass) = clock::Gate::new();
    let looks = Arc::new(AtomicU64::new(u64::MAX));
    let (hold, seen) = (looks.clone(), Arc::new(Mutex::new(BTreeSet::new())));
    let kinds = seen.clone();
    let probe: Probe = Arc::new(move |_, kind, look, _| {
        kinds.lock().unwrap().insert(kind.to_owned());
        if kind == "trend" && look >= hold.load(Ordering::SeqCst) {
            pass.block();
        }
        Ok(())
    });
    h.host_mut().jumble.probe = Some(probe);
    let request = r#"{"kind":"trend"}"#;
    let known = |answer: &Value| {
        let steps = answer.get("result").and_then(|result| result.get("steps")).and_then(Value::as_array);
        let known = |row: &Value| match row.as_array().expect("a row") {
            [_, Value::Null, Value::Null] => false,
            _ => Step::read(row).at > 0,
        };
        steps.map(|steps| steps.iter().map(known).collect::<Vec<_>>())
    };
    // Hold the walk as soon as one N is there.
    let mut partial = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !partial.contains(&true) {
        let (_, answer) = h.observe(request);
        partial = known(&answer).unwrap_or_default();
        if partial.contains(&true) {
            looks.store(0, Ordering::SeqCst);
        }
        assert!(Instant::now() < deadline);
        // SAFETY: live handle.
        assert_eq!(unsafe { m6h_pump(h.host) }, M6H_OK);
    }
    gate.wait_arrived("the walk is held");
    let (_, answer) = h.observe(request);
    let partial = known(&answer).expect("a page");
    assert_eq!((field(&answer, "state").as_str(), partial.len()), (Some("pending"), 6), "{}", answer.canonical());
    assert!(partial.windows(2).all(|two| two[1] || !two[0]), "the newest are counted first: {partial:?}");
    // A frame and the other questions go on while the walk is held.
    gate.check_call("the frame waited for the trend", || {
        h.settle();
        assert_eq!(known(&h.observe(request).1), Some(partial.clone()));
    });
    let (_, other) = h.observe_settled(r#"{"kind":"nu"}"#);
    assert_eq!(field(&other, "state").as_str(), Some("complete"));
    gate.release("the trend was waited for");
    looks.store(u64::MAX, Ordering::SeqCst);
    assert_eq!(whole_trend(&h, 500).len(), 6);
    assert_eq!(seen.lock().unwrap().iter().map(String::as_str).collect::<Vec<_>>(), ["nu", "trend"]);
}

/// Three rows, a preview and six pages of the trend asked for at every frame are all answered, one after another: a word
/// goes ahead of the trend, and no two of them are computed at once. A word that is asked for again is not computed again, and of five
/// words the four that were asked for last are kept.
#[test]
fn three_rows_a_preview_and_the_trend_are_answered_together_and_four_words_are_kept() {
    let h = Harness::new("rows");
    let letters = fixture_letters(&menu_ia_path(), 12);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let started = Arc::new(Mutex::new(Vec::<String>::new()));
    let starts = started.clone();
    let probe: Probe = Arc::new(move |_, kind, look, _| {
        if look == 0 {
            starts.lock().unwrap().push(kind.to_owned());
        }
        Ok(())
    });
    h.host_mut().jumble.probe = Some(probe);
    let mut draw = Draw(3);
    let state = h.current_state();
    let words: Vec<_> = (0..5).map(|_| after_request(&draw.word(&state, 3), Some(57))).collect();
    // The window asks for every page that it shows, so more questions than one belong to the trend.
    let pages = (0..6).map(|page| format!(r#"{{"kind":"trend","after_step":{},"limit":2}}"#, 2 * page));
    let asked: Vec<_> = words[..4].iter().cloned().chain(pages).collect();
    let mut answers = vec![None; asked.len()];
    let deadline = Instant::now() + Duration::from_secs(120);
    while answers.iter().any(Option::is_none) {
        for (request, answer) in asked.iter().zip(&mut answers) {
            let (raw, now) = h.observe(request);
            match field(&now, "state").as_str() {
                Some("pending") => {}
                Some("complete") => *answer = Some(raw),
                _ => panic!("{raw}"),
            }
        }
        // SAFETY: live handle.
        assert_eq!(unsafe { m6h_pump(h.host) }, M6H_OK);
        assert!(Instant::now() < deadline, "the questions stop one another: {:?}", started.lock().unwrap());
    }
    let computed = || started.lock().unwrap().iter().filter(|kind| *kind == "after").count();
    assert_eq!(computed(), 4, "each word is computed once: {:?}", started.lock().unwrap());
    // Asked for in turn a second and a third time, nothing is computed.
    let complete = |request: &String| field(&h.observe(request).1, "state").as_str() == Some("complete");
    assert!(asked.iter().chain(&asked).all(complete));
    // The first word is asked for once more, so the second one is the oldest when a fifth comes.
    assert!(complete(&words[0]));
    assert_eq!(computed(), 4);
    h.observe_settled(&words[4]);
    assert!([2, 3, 0, 4].iter().all(|&kept: &usize| complete(&words[kept])));
    assert_eq!(computed(), 5);
    assert!(!complete(&words[1]), "of five words four are kept");
    assert!(h.observe_settled(&words[1]).0.contains("complete"));
    assert_eq!(computed(), 6);
}

/// A word that the window asked for once, while another one was computed, does not keep the trend from its turn when only
/// the trend is asked for after that; neither do more words than answers are kept.
#[test]
fn a_word_that_nobody_asks_for_again_does_not_hold_up_the_trend() {
    let h = Harness::new("let-go");
    let letters = fixture_letters(&menu_ia_path(), 7);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters[..5]);
    let mut draw = Draw(4);
    for (words, &letter) in [2, 7].iter().zip(&letters[5..]) {
        h.turn(letter);
        let state = h.current_state();
        for _ in 0..*words {
            let (raw, answer) = h.observe(&after_request(&draw.word(&state, 3), None));
            assert_eq!(field(&answer, "state").as_str(), Some("pending"), "{raw}");
        }
        assert_eq!(whole_trend(&h, 500).last().map(|step| step.at), Some(h.head_step()));
    }
}

/// How often a read asks whether it is to stop.
fn looks(read: impl FnOnce(Cancel)) -> u64 {
    let looks = Cell::new(0);
    let count = || {
        looks.set(looks.get() + 1);
        false
    };
    read(Cancel(Some(&count)));
    looks.get()
}

/// Lets each walk of the trend look at its flag only so many times. Then it waits until it is told to end.
#[derive(Default)]
struct Leash {
    looks: AtomicU64,
    held: AtomicBool,
}

impl Leash {
    fn on(h: &Harness) -> Arc<Leash> {
        let leash = Arc::new(Leash::default());
        let worker = leash.clone();
        h.host_mut().jumble.probe = Some(Arc::new(move |_, _, look, stop| {
            if look >= worker.looks.load(Ordering::SeqCst) {
                worker.held.store(true, Ordering::SeqCst);
                let deadline = Instant::now() + Duration::from_secs(60);
                while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(1));
                }
            }
            Ok(())
        }));
        leash
    }

    /// Asks for the trend until its walk has looked `looks` times, or until every step is known; gives the last answer.
    fn walk(&self, h: &Harness, looks: u64) -> Value {
        self.looks.store(looks, Ordering::SeqCst);
        self.held.store(false, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let (raw, answer) = h.observe(r#"{"kind":"trend"}"#);
            if self.held.load(Ordering::SeqCst) || field(&answer, "state").as_str() == Some("complete") {
                return h.observe(r#"{"kind":"trend"}"#).1;
            }
            assert!(Instant::now() < deadline, "neither held nor whole: {raw}");
            // SAFETY: live handle.
            assert_eq!(unsafe { m6h_pump(h.host) }, M6H_OK);
        }
    }
}

/// Turns that come while the walk goes back do not send it back to the head: it counts what is new and goes on where it
/// was. Here no walk is long enough to undo the long word at once, and each ends with a new turn, so the steps below the
/// word are only reached by walks that go on.
#[test]
fn steady_turns_do_not_keep_the_old_steps_from_being_counted() {
    let h = Harness::new("steady");
    let mut draw = Draw(6);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let mut way = Vec::new();
    let turn = |way: &mut Vec<Step>, draw: &mut Draw| {
        h.turn(draw.word(&h.current_state(), 1)[0]);
        way.push(Step::slow(h.head_step(), &h.current_state()));
    };
    (0..3).for_each(|_| turn(&mut way, &mut draw));
    h.commit_word(&draw.word(&h.current_state(), 40));
    h.settle();
    way.push(Step::slow(h.head_step(), &h.current_state()));
    turn(&mut way, &mut draw);

    // One walk can count a new head and undo a few turns more.
    let (exact, state) = (&models().1, h.current_state());
    let count = looks(|cancel| drop(cuts::counts_until(exact, &state, cancel).expect("counts")));
    let back = {
        let (cap, item) = draw.word(&state, 1)[0];
        let twist = state.menu().expect("a menu").item_at(exact, cap as usize, item as usize).expect("an item");
        looks(|cancel| drop(state.clone().apply_until(exact, &twist, None, &[], cancel).expect("a turn")))
    };
    let leash = Leash::on(&h);
    let old = way.len();
    let mut walks = 0;
    loop {
        let answer = leash.walk(&h, count + 4 * back);
        let rows = field(&answer, "result/steps").as_array().expect("rows").to_vec();
        assert_eq!(rows.len(), way.len());
        let unknown = rows[..old].iter().filter(|row| row.as_array().unwrap()[1] == Value::Null).count();
        if unknown == 0 {
            break;
        }
        walks += 1;
        assert!(walks < 15, "{unknown} of {old} old steps are not counted (a count {count} looks, a turn {back})");
        turn(&mut way, &mut draw);
    }
    assert!(walks > 3, "the long word was undone at once, in {walks} walks (a count {count} looks, a turn {back})");
    leash.looks.store(u64::MAX, Ordering::SeqCst);
    turn(&mut way, &mut draw);
    assert_eq!(whole_trend(&h, 500), way);
}

/// Whatever comes while the trend is walked, turns, words, undo and redo, and wherever it is then: the rows are what a
/// slow count says.
#[test]
fn the_trend_is_right_whatever_comes_while_it_is_walked() {
    let h = Harness::new("whatever");
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &[]);
    let (mut way, mut undone, mut draw) = (Vec::<Step>::new(), Vec::new(), Draw(7));
    let leash = Leash::on(&h);
    let mut state = h.current_state();
    play(&mut state, &fixture_letters(&menu_ia_path(), 3));
    // The first read of all builds tables, and looks far more often than the later ones.
    let read = |cancel: Cancel| drop(cuts::counts_until(&models().1, &state, cancel).expect("counts"));
    let [_, count] = [looks(read), looks(read)];
    for round in 0..60 {
        match draw.below(8) {
            0 | 1 if !way.is_empty() => {
                h.step("undo");
                undone.extend(way.pop());
            }
            2 | 3 if !undone.is_empty() => {
                h.step("redo");
                way.extend(undone.pop());
            }
            other => {
                match draw.word(&h.current_state(), if other == 4 { 6 } else { 1 })[..] {
                    [turn] => h.turn(turn),
                    ref word => {
                        h.commit_word(word);
                        h.settle();
                    }
                }
                undone.clear();
                way.push(Step::slow(h.head_step(), &h.current_state()));
            }
        }
        if draw.below(10) > 0 {
            // Most walks end before they have counted one state, and leave a place to go on from.
            let most = if draw.below(4) > 0 { count } else { 12 * count };
            let answer = leash.walk(&h, 1 + draw.below(most as usize) as u64);
            // What is there already is right, too.
            let rows = answer.get("result").and_then(|result| result.get("steps")).and_then(Value::as_array);
            for (row, step) in rows.into_iter().flatten().zip(&way) {
                let known = row.as_array().expect("a row")[1] != Value::Null;
                assert!(!known || Step::read(row) == *step, "round {round}: {} is not {step:?}", row.canonical());
            }
        }
    }
    // Turns so quick that none is counted leave more places than are kept.
    for _ in 0..8 {
        h.turn(draw.word(&h.current_state(), 1)[0]);
        way.push(Step::slow(h.head_step(), &h.current_state()));
        leash.walk(&h, count / 2);
    }
    leash.looks.store(u64::MAX, Ordering::SeqCst);
    h.step("undo");
    way.pop();
    assert_eq!(whole_trend(&h, 7), way);
}

/// Never: a question changes the solve, its journal, its files, its caches or its preview, or the repair list (test 6; its
/// bytes from before this package are pinned in `c600-jumble/tests/after_word.rs`).
#[test]
fn the_gauges_change_nothing_and_the_repair_list_stays() {
    let h = Harness::new("nothing");
    let letters = fixture_letters(&menu_ia_path(), 3);
    h.open_session(Puzzle::JumbleOn, &menu_ia_path(), &letters);
    let exact = &models().1;
    let list = |h: &Harness| {
        cuts::repair_list(exact, &h.current_state(), 57, None, None, None).expect("the repair list").canonical()
    };
    // A preview stands while the questions are asked.
    let draft = json::object([("draft", json::object([("letters", letters_json(&[(57, 1)]))]))]);
    h.host_mut().turns_for_test().invoke("operation.preview", draft).expect("operation.preview");
    let preview = || {
        let turns = h.host_mut().turns_for_test();
        let pending = clock::wait_until("the word's preview", || {
            turns.run_jobs().expect("preview job");
            turns.pending().ok_or("computing")
        });
        (pending.id, pending.literal, pending.state)
    };
    let history = r#"{"read":"history.page","history":"mechanical","limit":50,"before":null,"at":null}"#;
    let stands = |h: &Harness| {
        let caches = h.host_mut().turns_for_test().jumbled_cache_state().expect("cache state");
        (h.current_head_digest(), h.solve_read(history), snapshot_dir(&h.folder), caches, list(h))
    };
    let (shown, before) = (preview(), stands(&h));
    let Value::Object(rows) = json::parse(before.4.as_bytes()).unwrap() else { panic!("a list") };
    let rows = rows["rows"].as_array().unwrap();
    assert!(rows.len() > 3);
    for row in rows.iter().take(3).map(ints) {
        // A row is x, d, y, z and N's change: the turns x at the cap, y at d and z at the cap.
        let [x, d, y, z, change] = row[..] else { panic!("{row:?}") };
        let word: Vec<_> = [(57, x), (d as u32, y), (57, z)]
            .into_iter()
            .filter(|&(_, item)| item != 0)
            .map(|(cap, item)| (cap, item as u64))
            .collect();
        let (_, answer) = h.observe_settled(&after_request(&word, Some(57)));
        let n = |side: &str| field(&answer, &format!("result/n/{side}")).as_i64().unwrap();
        assert!(n("then") - n("now") == change, "the row says {change}: {}", answer.canonical());
    }
    whole_trend(&h, 500);
    assert!(preview() == shown, "the preview is another one");
    let after = stands(&h);
    assert!(before == after, "a question changed the solve, its journal, its files, its caches or the repair list");
}

/// How long the end of a solve waits for the gauges' worker at height 8, from the flag to the worker's end, at moments
/// that are drawn (run explicitly with `--release -- --ignored --nocapture`).
#[test]
#[ignore = "a measurement, for a release build"]
fn measure_how_long_an_end_waits_for_the_worker() {
    let h = Harness::new("waits");
    let start = visible_start("EJ8");
    let (long, short) = start.split_at(start.len() - 10);
    h.open_after(long);
    short.iter().for_each(|&turn| h.turn(turn));
    let (state, mut draw) = (h.current_state(), Draw(10));
    let blocked = slowly(&state, 0).blocked[0] as u32;
    for (kind, longest) in [("after", 1300), ("trend", 400)] {
        let mut waits = Vec::new();
        while waits.len() < 100 {
            let request = match kind {
                "after" => after_request(&draw.word(&state, 3), Some(blocked)),
                _ => r#"{"kind":"trend"}"#.to_owned(),
            };
            // The worker holds the probe as long as it lives.
            let probe: Probe = Arc::new(|_, _, _, _| Ok(()));
            h.host_mut().jumble.probe = Some(probe.clone());
            let (raw, answer) = h.observe(&request);
            assert_eq!(field(&answer, "state").as_str(), Some("pending"), "the walk is too short: {raw}");
            h.host_mut().jumble.probe = None;
            thread::sleep(Duration::from_millis(draw.below(longest) as u64));
            let works = Arc::strong_count(&probe) == 2;
            let start = Instant::now();
            h.observe(&request.replacen('{', r#"{"cancel":true,"#, 1));
            while Arc::strong_count(&probe) == 2 {
                thread::yield_now();
            }
            if works {
                waits.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        waits.sort_by(f64::total_cmp);
        println!("{kind}: middle {:.1} ms, longest {:.1} ms of {}", waits[50], waits[99], waits.len());
    }
}

/// What the questions cost through the host (run explicitly with `--release -- --ignored --nocapture`).
#[test]
#[ignore = "a measurement, for a release build"]
fn measure_the_gauges_questions() {
    for (name, start) in [
        ("3 turns", fixture_letters(&menu_ia_path(), 3)),
        ("40 turns", fixture_letters(&menu_ia_path(), 40)),
        ("EJ6", visible_start("EJ6")),
        ("EJ8", visible_start("EJ8")),
    ] {
        let h = Harness::new("cost");
        let (long, short) = start.split_at(start.len().saturating_sub(10));
        h.open_after(long);
        short.iter().for_each(|&turn| h.turn(turn));
        let (state, mut draw) = (h.current_state(), Draw(9));
        let blocked = slowly(&state, 0).blocked[0] as u32;
        // The longest silence between two looks at the flag is the longest that closing the solve waits.
        let silence = Arc::new(Mutex::new((None, Duration::ZERO)));
        let looks = silence.clone();
        h.host_mut().jumble.probe = Some(Arc::new(move |_, _, look, _| {
            let (now, mut last) = (Instant::now(), looks.lock().unwrap());
            if let (Some(before), true) = (last.0, look > 0) {
                last.1 = last.1.max(now - before);
            }
            last.0 = Some(now);
            Ok(())
        }));
        let mut line = Vec::new();
        let words: Vec<_> = (0..3).map(|_| draw.word(&state, 3)).collect();
        // Three rows, and the first one again with another cap named.
        for (word, cap) in [(0, blocked), (1, blocked), (2, blocked), (0, 599)] {
            let request = after_request(&words[word], Some(cap));
            let start = Instant::now();
            h.observe_settled(&request);
            line.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let start = Instant::now();
        let steps = whole_trend(&h, 500).len();
        let (trend, silence) = (start.elapsed(), silence.lock().unwrap().1);
        println!("{name}: rows {line:.0?} ms; the trend's {steps} steps {trend:.0?}; longest silence {silence:.0?}");
    }
}
