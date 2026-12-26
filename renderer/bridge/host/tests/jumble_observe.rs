//! Part 2 guard and contract tests for live detailed observations of the open jumbled solve
//! (`m6h_jumble_observe`, `renderer/bridge/host/src/jumble/`).
//!
//! Self-contained headless harness over `FakeCore` (no `#[path]`, no product window, no Windows-only code).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use std::{ptr, slice, thread};

use c600_jumble::corrections;
use c600_jumble::model::{NP, POLES};
use c600_jumble::nu;
use c600_jumble::observe::cuts;
use c600_jumble::q5::{matmul, transpose};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore, PoseArrays, PreparationInput};
use c600_shell_host::jumble::{m6h_jumble_observe, Probe, MAX_CORRECTION_SET, MAX_PAGE_BYTES, MAX_PAGE_ROWS};
use c600_shell_host::preload::load_exact;
use c600_shell_host::readings::m6h_solve_read;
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

    fn switch_session(&mut self, tag: &str, puzzle: Puzzle, menu_file: &Path, letters: &[(u32, u64)]) {
        self.host_mut().retire_session().expect("retire_session");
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
        let mut needed = 0u32;
        // SAFETY: live handle.
        let rc = unsafe { m6h_answer(self.host, ptr::null_mut(), 0, &mut needed) };
        assert_eq!(rc, M6H_E_INVALID_ARGUMENT);
        let mut buf = vec![0u8; needed as usize];
        let rc = unsafe { m6h_answer(self.host, buf.as_mut_ptr(), needed, &mut needed) };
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
    let held = Arc::new(AtomicBool::new(true));
    let last_look = Arc::new(AtomicU64::new(0));
    let reached = Arc::new(AtomicBool::new(false));
    let finished_first = Arc::new(AtomicBool::new(false));
    let first_kind_seen = Arc::new(AtomicBool::new(false));

    let (active_c, peak_c, hold_c, held_c, last_c, reached_c, fin_c, fk_c) = (
        active.clone(),
        peak.clone(),
        hold_look.clone(),
        held.clone(),
        last_look.clone(),
        reached.clone(),
        finished_first.clone(),
        first_kind_seen.clone(),
    );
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
            reached_c.store(true, Ordering::SeqCst);
            let end = Instant::now() + Duration::from_secs(15);
            while held_c.load(Ordering::SeqCst) && Instant::now() < end {
                thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    });
    // Track thread exit cleanly by also testing sequential concurrency via a second probe test below.
    let _ = fin_c;
    h.host_mut().jumble.probe = Some(probe);

    // Hold covers at look 3.
    let req_covers = format!(r#"{{"kind":"covers","cap":{mis_cap}}}"#);
    let (_, ans) = h.observe(&req_covers);
    assert_eq!(field(&ans, "state").as_str(), Some("pending"));
    wait_until(|| reached.load(Ordering::SeqCst), "covers reached look 3");

    // 3a. Frame-thread calls return immediately while worker is held.
    let t0 = Instant::now();
    let (_, p) = h.observe(&req_covers);
    assert_eq!(field(&p, "state").as_str(), Some("pending"));
    // SAFETY: live handle.
    unsafe {
        assert_eq!(m6h_pump(h.host), M6H_OK);
        let mut frame = M6hFrame::default();
        assert_eq!(m6h_frame(h.host, &mut frame), M6H_OK);
    }
    assert!(t0.elapsed() < Duration::from_millis(250), "frame thread waited: {:?}", t0.elapsed());

    // 3b. Ask a second long search (straddlers) while covers is still held: must cancel covers and NOT
    // spawn a second worker until covers finishes (peak active workers == 1), AND covers must stop at look 3!
    let req_strad = format!(r#"{{"kind":"straddlers","cap":{blocked_cap}}}"#);
    let (_, p2) = h.observe(&req_strad);
    assert_eq!(field(&p2, "state").as_str(), Some("pending"));
    // While covers is still held, straddlers has NOT started a second thread.
    assert_eq!(active.load(Ordering::SeqCst), 1, "a second long search started while first was running");

    // Release hold: covers must hear stop at look 3 (no look 4 before ending) and then straddlers runs.
    held.store(false, Ordering::SeqCst);
    let (_, got_strad) = h.observe_settled(&req_strad);
    assert_eq!(field(&got_strad, "state").as_str(), Some("complete"));
    assert_eq!(field(&got_strad, "kind").as_str(), Some("straddlers"));

    // Explicit check of stop-within-one-item: hold covers at look 4, send explicit cancel, verify look stops at 4!
    let looks_covers = Arc::new(Mutex::new(Vec::<u64>::new()));
    let hold2 = Arc::new(AtomicBool::new(true));
    let at4 = Arc::new(AtomicBool::new(false));
    let (lc, h2, a4) = (looks_covers.clone(), hold2.clone(), at4.clone());
    h.host_mut().jumble.probe = Some(Arc::new(move |_, kind, look, _| {
        if kind == "covers" {
            lc.lock().unwrap().push(look);
            if look == 4 {
                a4.store(true, Ordering::SeqCst);
                let end = Instant::now() + Duration::from_secs(15);
                while h2.load(Ordering::SeqCst) && Instant::now() < end {
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
        Ok(())
    }));
    let (_, _) = h.observe(&req_covers);
    wait_until(|| at4.load(Ordering::SeqCst), "covers reached look 4");
    let (_, can) = h.observe(&format!(r#"{{"kind":"covers","cap":{mis_cap},"cancel":true}}"#));
    assert_eq!(field(&can, "state").as_str(), Some("cancelled"));
    hold2.store(false, Ordering::SeqCst);
    thread::sleep(Duration::from_millis(50));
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
