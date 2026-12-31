//! The foreign half of C9's renderer bridge (`c600-render-ffi`): the S-A2 core's C functions behind c600-render's
//! [`CoreAbi`]. It lives outside the language workspace (`rust/`), because CT-RPI-01 keeps every member of that
//! workspace free of unsafe code and foreign declarations; c600-render itself forbids unsafe code.
//!
//! The crate never loads a library: whoever loads `sa2_interop.dll` and attaches a context (the product shell, or the
//! platform layer of RPI.52) hands over [`CoreFunctions`], filled with the exports named in [`SYMBOLS`], and the
//! context. Every slice length is checked before a call, because the core reads `SA2_SLOTS`, `SA2_PIECES` and
//! `pose_count` entries through the pointers it receives.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::mem::size_of;

use c600_render::abi::*;
use c600_render::api::{CoreAbi, EngineImage, PreparationInput, StageKind, StagePoll};

/// The exports [`CoreFunctions`] holds, in its field order.
pub const SYMBOLS: [&str; 31] = [
    "sa2_abi_version",
    "sa2_last_error",
    "sa2_describe",
    "sa2_engine_adopt",
    "sa2_prepare",
    "sa2_poll",
    "sa2_activate",
    "sa2_cancel",
    "sa2_retire",
    "sa2_frame_submit",
    "sa2_frame_reports",
    "sa2_presented",
    "sa2_pick_request",
    "sa2_pick_poll",
    "sa2_recover",
    "sa2_counters",
    "sa2_device_status",
    "sa2_view_shape_set",
    "sa2_style_set",
    "sa2_view_style_set",
    "sa2_frame_submit_panes",
    "sa2_frame_panes",
    "sa2_view_focus_set",
    "sa2_view_layout_set",
    "sa2_transform_set",
    "sa2_sticker_colours_set",
    "sa2_scene_look_set",
    "sa2_charts_set",
    "sa2_status_style_set",
    "sa2_status_drawn",
    "sa2_view_pan_set",
];

/// The base product functions of one loaded core, in [`SYMBOLS`] order. `#[repr(C)]` so that a host in another
/// language can fill it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CoreFunctions {
    pub abi_version: unsafe extern "C" fn() -> u32,
    pub last_error: unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32,
    pub describe: unsafe extern "C" fn(*mut c_void, *mut c_char, u32, *mut u32) -> i32,
    pub engine_adopt: unsafe extern "C" fn(*mut c_void, *const Sa2EngineImage, *mut u64) -> i32,
    pub prepare: unsafe extern "C" fn(*mut c_void, *const Sa2Preparation, *mut u64) -> i32,
    pub poll: unsafe extern "C" fn(*mut c_void, u64, *mut Sa2PollRow) -> i32,
    pub activate: unsafe extern "C" fn(*mut c_void, u64, *const u8) -> i32,
    pub cancel: unsafe extern "C" fn(*mut c_void, u64, i32, u64) -> i32,
    pub retire: unsafe extern "C" fn(*mut c_void, u64) -> i32,
    pub frame_submit: unsafe extern "C" fn(*mut c_void, *const Sa2FrameInput, *mut u64) -> i32,
    pub frame_reports: unsafe extern "C" fn(*mut c_void, *mut Sa2FrameReport, u32, *mut u32) -> i32,
    pub presented: unsafe extern "C" fn(*mut c_void, *mut Sa2PresentedRow, u32, *mut u32) -> i32,
    pub pick_request: unsafe extern "C" fn(*mut c_void, u64, u32, u32, *mut u64) -> i32,
    pub pick_poll: unsafe extern "C" fn(*mut c_void, u64, *mut Sa2PickRow) -> i32,
    pub recover: unsafe extern "C" fn(*mut c_void, *mut c_char, u32, *mut u32) -> i32,
    pub counters: unsafe extern "C" fn(*mut c_void, *mut Sa2CounterValues) -> i32,
    pub device_status: unsafe extern "C" fn(*mut c_void, *mut i32) -> i32,
    /// ABI 6: a view's shape.
    pub view_shape_set: unsafe extern "C" fn(*mut c_void, u64, *const Sa2ViewShape) -> i32,
    /// ABI 7: one channel of the adopted revision's piece style.
    pub style_set: unsafe extern "C" fn(*mut c_void, u64, *const u8, u32) -> i32,
    /// ABI 7: a style slot.
    pub view_style_set: unsafe extern "C" fn(*mut c_void, u32, *const Sa2ViewStyle) -> i32,
    /// ABI 8: a composite frame.
    pub frame_submit_panes:
        unsafe extern "C" fn(*mut c_void, *const Sa2FrameInput, *const Sa2Pane, u32, *mut u64) -> i32,
    /// ABI 8: a composite frame's pane rows.
    pub frame_panes: unsafe extern "C" fn(*mut c_void, u64, *mut Sa2PaneRow, u32, *mut u32) -> i32,
    /// ABI 9: a view's focus.
    pub view_focus_set: unsafe extern "C" fn(*mut c_void, u64, *const Sa2ViewFocus) -> i32,
    /// ABI 10: a view's layout.
    pub view_layout_set: unsafe extern "C" fn(*mut c_void, u64, *const Sa2ViewLayout) -> i32,
    /// ADR-D02 B18 (added to ABI 10 before any release): the adopted revision's transform.
    pub transform_set: unsafe extern "C" fn(*mut c_void, u64, *const f32, *const f32, f32, *const u8, f32) -> i32,
    pub sticker_colours_set: unsafe extern "C" fn(*mut c_void, *const f32, u32) -> i32,
    pub scene_look_set: unsafe extern "C" fn(*mut c_void, *const Sa2SceneLook) -> i32,
    /// ADR-D02 B22 item 1 (added to ABI 10 before any release): the adopted revision's chart channel.
    pub charts_set: unsafe extern "C" fn(*mut c_void, u64, *const u32, u32) -> i32,
    pub status_style_set: unsafe extern "C" fn(*mut c_void, *const Sa2StatusStyle) -> i32,
    pub status_drawn: unsafe extern "C" fn(*mut c_void, u32, *mut u32, u32) -> i32,
    /// ABI 11: a view's pan.
    pub view_pan_set: unsafe extern "C" fn(*mut c_void, u64, i32, i32) -> i32,
}

/// ABI 12 extension. A separate table keeps the size of the existing host's creation argument unchanged.
pub const REFERENCE_SYMBOLS: [&str; 9] = [
    "sa2_reference_create",
    "sa2_reference_prepare",
    "sa2_reference_retire",
    "sa2_frame_submit_references",
    "sa2_frame_reference",
    "sa2_pick_poll_reference",
    "sa2_reference_render",
    "sa2_reference_read",
    "sa2_reference_stop",
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ReferenceFunctions {
    pub reference_create: unsafe extern "C" fn(*mut c_void, u32, *mut u64) -> i32,
    pub reference_prepare: unsafe extern "C" fn(*mut c_void, u64, *const Sa2EngineImage) -> i32,
    pub reference_retire: unsafe extern "C" fn(*mut c_void, u64) -> i32,
    pub frame_submit_references:
        unsafe extern "C" fn(*mut c_void, *const Sa2FrameInput, *const Sa2Pane, *const u64, u32, *mut u64) -> i32,
    pub frame_reference: unsafe extern "C" fn(*mut c_void, u64, u32, *mut Sa2ReferenceRow) -> i32,
    pub pick_poll_reference: unsafe extern "C" fn(*mut c_void, u64, *mut Sa2PickRow, *mut Sa2ReferenceRow) -> i32,
    pub reference_render: unsafe extern "C" fn(*mut c_void, u64, *const f32, u32, u32, *mut u64) -> i32,
    pub reference_read: unsafe extern "C" fn(*mut c_void, u64, *mut u8, u32) -> i32,
    pub reference_stop: unsafe extern "C" fn(*mut c_void, u64) -> i32,
}

/// ABI 12's calls for a stage of the solver in one view, a table of its own like [`REFERENCE_SYMBOLS`].
pub const STAGE_SYMBOLS: [&str; 5] = [
    "sa2_stage_compile_begin",
    "sa2_stage_compile_poll",
    "sa2_stage_release",
    "sa2_view_stages_set",
    "sa2_view_stage_report",
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StageFunctions {
    pub stage_compile_begin: unsafe extern "C" fn(*mut c_void, u32, *const c_char, u32) -> i32,
    pub stage_compile_poll: unsafe extern "C" fn(*mut c_void, *mut u64, *mut c_char, u32, *mut u32) -> i32,
    pub stage_release: unsafe extern "C" fn(*mut c_void, u64) -> i32,
    pub view_stages_set:
        unsafe extern "C" fn(*mut c_void, u64, u64, u64, u32, *const u32, u32, *const u32, u32) -> i32,
    pub view_stage_report: unsafe extern "C" fn(*mut c_void, u64, *mut Sa2ViewStageFrame) -> i32,
}

pub type RoleStyleSet = unsafe extern "C" fn(*mut c_void, *const Sa2RoleStyle) -> i32;

/// One attached core context. It holds a raw pointer, so it is neither `Send` nor `Sync`: it stays on the thread
/// that created it, as the header's threading rule requires.
pub struct DllCore {
    functions: CoreFunctions,
    references: Option<ReferenceFunctions>,
    stages: Option<StageFunctions>,
    role_style_set: Option<RoleStyleSet>,
    context: *mut c_void,
    /// The stages that each view was given last, and how often it got others.
    given: BTreeMap<u64, ([u64; 2], u64)>,
}

/// The first JSON buffer; a longer report is read again at the size the core names.
const JSON_BUFFER: usize = 4096;
/// The largest JSON report the bridge reads again; a core that names more is answered with the first buffer's text.
pub const JSON_LIMIT: usize = 16 << 20;

impl DllCore {
    /// Binds an attached context. Fails with `SA2_E_INVALID_ARGUMENT` for a null context and `SA2_E_UNSUPPORTED`
    /// when the library does not match [`ABI_VERSION`].
    ///
    /// # Safety
    ///
    /// `functions` are the [`SYMBOLS`] exports of one loaded `sa2_interop.dll`; `context` is a context that DLL
    /// attached; the library stays loaded and the context attached, and is used by nothing else, for the life of the
    /// returned value; and the value is used only on the context's thread.
    pub unsafe fn new(functions: CoreFunctions, context: *mut c_void) -> Result<DllCore, Status> {
        if context.is_null() {
            return Err(Status::INVALID_ARGUMENT);
        }
        if unsafe { (functions.abi_version)() } != ABI_VERSION {
            return Err(Status::UNSUPPORTED);
        }
        let given = BTreeMap::new();
        Ok(DllCore { functions, references: None, stages: None, role_style_set: None, context, given })
    }

    /// # Safety
    /// `role_style_set` is `None` or `sa2_role_style_set` from the same loaded library.
    pub unsafe fn bind_role_style(&mut self, role_style_set: Option<RoleStyleSet>) { self.role_style_set = role_style_set; }

    /// # Safety
    /// These must be the [`REFERENCE_SYMBOLS`] exports of the same library, valid for this context's lifetime.
    pub unsafe fn bind_references(&mut self, functions: ReferenceFunctions) {
        self.references = Some(functions);
    }

    /// # Safety
    /// These must be the [`STAGE_SYMBOLS`] exports of the same library, valid for this context's lifetime.
    pub unsafe fn bind_stages(&mut self, functions: StageFunctions) {
        self.stages = Some(functions);
    }

    fn stages(&self) -> Result<&StageFunctions, Status> {
        self.stages.as_ref().ok_or(Status::UNSUPPORTED)
    }

    fn references(&self) -> Result<&ReferenceFunctions, Status> {
        self.references.as_ref().ok_or(Status::UNSUPPORTED)
    }

    /// A JSON-writing call: `call(context, buffer, size, out_size)`, retried once at the size the core names.
    fn json(&self, call: unsafe extern "C" fn(*mut c_void, *mut c_char, u32, *mut u32) -> i32) -> (Status, String) {
        let mut size = JSON_BUFFER;
        for _ in 0..2 {
            let mut buffer = vec![0u8; size];
            let mut needed = 0u32;
            // SAFETY: the buffer holds `size` bytes and `needed` is a live u32 (DllCore::new's contract).
            let status = Status(unsafe { call(self.context, buffer.as_mut_ptr().cast(), size as u32, &mut needed) });
            if status == Status::INVALID_ARGUMENT && needed as usize > size && needed as usize <= JSON_LIMIT {
                size = needed as usize;
                continue;
            }
            return (status, text(&buffer));
        }
        (Status::INVALID_ARGUMENT, String::new())
    }
}

/// The NUL-terminated text at the start of `buffer`.
fn text(buffer: &[u8]) -> String {
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..end]).into_owned()
}

fn capacity(len: usize) -> u32 {
    len.min(u32::MAX as usize) as u32
}

impl DllCore {
    /// How often the view `view` got other stages, or lost them. An allowance alone is no other stage.
    pub fn stage_changes(&self, view: u64) -> u64 {
        self.given.get(&view).map_or(0, |(_, changes)| *changes)
    }

    fn image_row(image: &EngineImage<'_>) -> Result<Sa2EngineImage, Status> {
        if image.labels.len() != SLOTS {
            return Err(Status::INVALID_ARGUMENT);
        }
        let (pose_count, pose_index, poses, pose_lattice) = match image.pose {
            None => (0, std::ptr::null(), std::ptr::null(), std::ptr::null()),
            Some(pose) => {
                let n = pose.pose_lattice.len();
                if pose.pose_index.len() != PIECES || n == 0 || n > MAX_POSES || pose.poses.len() != n * 16 {
                    return Err(Status::INVALID_ARGUMENT);
                }
                (n as u32, pose.pose_index.as_ptr(), pose.poses.as_ptr(), pose.pose_lattice.as_ptr())
            }
        };
        Ok(Sa2EngineImage {
            struct_size: size_of::<Sa2EngineImage>() as u32,
            pose_count,
            revision: image.revision,
            labels: image.labels.as_ptr(),
            pose_index,
            poses,
            pose_lattice,
            digest: image.digest,
        })
    }
}

impl CoreAbi for DllCore {
    fn describe(&self) -> Result<String, Status> {
        let (status, json) = self.json(self.functions.describe);
        status.check().map(|()| json)
    }

    fn engine_adopt(&mut self, image: &EngineImage<'_>) -> Result<u64, Status> {
        let row = Self::image_row(image)?;
        let mut revision = 0u64;
        // SAFETY: every array the row points to has the length the header requires, checked above.
        Status(unsafe { (self.functions.engine_adopt)(self.context, &row, &mut revision) }).check()?;
        Ok(revision)
    }

    fn prepare(&mut self, input: &PreparationInput<'_>) -> Result<u64, Status> {
        if input.visibility.len() != SLOTS || input.interaction.len() != SLOTS || input.instances.len() != SLOTS {
            return Err(Status::INVALID_ARGUMENT);
        }
        let row = Sa2Preparation {
            struct_size: size_of::<Sa2Preparation>() as u32,
            reserved: 0,
            command: input.command,
            view: input.view,
            view_generation: input.view_generation,
            publication_generation: input.publication_generation,
            device_epoch: input.device_epoch,
            base_revision: input.base_revision,
            visibility: input.visibility.as_ptr(),
            interaction: input.interaction.as_ptr(),
            instances: input.instances.as_ptr(),
            input_digest: input.input_digest,
        };
        let mut ticket = 0u64;
        // SAFETY: the three arrays hold SLOTS entries, checked above.
        Status(unsafe { (self.functions.prepare)(self.context, &row, &mut ticket) }).check()?;
        Ok(ticket)
    }

    fn poll(&mut self, ticket: u64) -> Result<Sa2PollRow, Status> {
        let mut row = Sa2PollRow::new();
        // SAFETY: `row` is a live, sized row.
        Status(unsafe { (self.functions.poll)(self.context, ticket, &mut row) }).check()?;
        Ok(row)
    }

    fn activate(&mut self, resource_set: u64, stamp_digest: &[u8; 32]) -> Result<(), Status> {
        // SAFETY: the digest holds the 32 bytes the core reads.
        Status(unsafe { (self.functions.activate)(self.context, resource_set, stamp_digest.as_ptr()) }).check()
    }

    fn cancel(&mut self, ticket: u64, reason: i32, superseded_by: u64) -> Result<(), Status> {
        // SAFETY: scalar arguments only.
        Status(unsafe { (self.functions.cancel)(self.context, ticket, reason, superseded_by) }).check()
    }

    fn retire(&mut self, resource_set: u64) -> Result<(), Status> {
        // SAFETY: scalar arguments only.
        Status(unsafe { (self.functions.retire)(self.context, resource_set) }).check()
    }

    fn frame_submit(&mut self, input: &Sa2FrameInput) -> Result<u64, Status> {
        let mut row = *input;
        row.struct_size = size_of::<Sa2FrameInput>() as u32;
        let mut frame = 0u64;
        // SAFETY: `row` is a live, sized row.
        Status(unsafe { (self.functions.frame_submit)(self.context, &row, &mut frame) }).check()?;
        Ok(frame)
    }

    fn frame_reports(&mut self, rows: &mut [Sa2FrameReport]) -> Result<usize, Status> {
        rows.iter_mut().for_each(|row| row.struct_size = size_of::<Sa2FrameReport>() as u32);
        let n = capacity(rows.len());
        let mut count = 0u32;
        // SAFETY: `rows` holds `n` sized rows; the core writes at most `n`.
        Status(unsafe { (self.functions.frame_reports)(self.context, rows.as_mut_ptr(), n, &mut count) }).check()?;
        if count > n {
            return Err(Status::INVALID_ARGUMENT);
        }
        Ok(count as usize)
    }

    fn presented(&mut self, rows: &mut [Sa2PresentedRow]) -> Result<usize, Status> {
        rows.iter_mut().for_each(|row| row.struct_size = size_of::<Sa2PresentedRow>() as u32);
        let n = capacity(rows.len());
        let mut count = 0u32;
        // SAFETY: `rows` holds `n` sized rows; the core writes at most `n`.
        Status(unsafe { (self.functions.presented)(self.context, rows.as_mut_ptr(), n, &mut count) }).check()?;
        if count > n {
            return Err(Status::INVALID_ARGUMENT);
        }
        Ok(count as usize)
    }

    fn pick_request(&mut self, frame_id: u64, x: u32, y: u32) -> Result<u64, Status> {
        let mut ticket = 0u64;
        // SAFETY: `ticket` is a live u64.
        Status(unsafe { (self.functions.pick_request)(self.context, frame_id, x, y, &mut ticket) }).check()?;
        Ok(ticket)
    }

    fn pick_poll(&mut self, ticket: u64) -> Result<Sa2PickRow, Status> {
        let mut row = Sa2PickRow::new();
        // SAFETY: `row` is a live, sized row.
        Status(unsafe { (self.functions.pick_poll)(self.context, ticket, &mut row) }).check()?;
        Ok(row)
    }

    fn recover(&mut self) -> (Status, String) {
        self.json(self.functions.recover)
    }

    fn counters(&self) -> Result<Sa2CounterValues, Status> {
        let mut row = Sa2CounterValues::new();
        // SAFETY: `row` is a live, sized row.
        Status(unsafe { (self.functions.counters)(self.context, &mut row) }).check()?;
        Ok(row)
    }

    fn device_status(&self) -> (Status, i32) {
        let mut reason = 0i32;
        // SAFETY: `reason` is a live i32.
        let status = Status(unsafe { (self.functions.device_status)(self.context, &mut reason) });
        (status, reason)
    }

    fn view_focus_set(&mut self, view: u64, focus: Option<&Sa2ViewFocus>) -> Result<(), Status> {
        let row = focus.map(|f| Sa2ViewFocus { struct_size: size_of::<Sa2ViewFocus>() as u32, ..*f });
        let pointer = row.as_ref().map_or(std::ptr::null(), |r| r as *const Sa2ViewFocus);
        // SAFETY: `pointer` is null or a live, sized row.
        Status(unsafe { (self.functions.view_focus_set)(self.context, view, pointer) }).check()
    }

    fn view_layout_set(&mut self, view: u64, layout: Option<&Sa2ViewLayout>) -> Result<(), Status> {
        let row = layout.map(|l| Sa2ViewLayout { struct_size: size_of::<Sa2ViewLayout>() as u32, ..*l });
        let pointer = row.as_ref().map_or(std::ptr::null(), |r| r as *const Sa2ViewLayout);
        // SAFETY: `pointer` is null or a live, sized row.
        Status(unsafe { (self.functions.view_layout_set)(self.context, view, pointer) }).check()
    }

    fn view_shape_set(&mut self, view: u64, shape: Option<&Sa2ViewShape>) -> Result<(), Status> {
        let row = shape.map(|s| Sa2ViewShape { struct_size: size_of::<Sa2ViewShape>() as u32, ..*s });
        let pointer = row.as_ref().map_or(std::ptr::null(), |r| r as *const Sa2ViewShape);
        // SAFETY: `pointer` is null or a live, sized row.
        Status(unsafe { (self.functions.view_shape_set)(self.context, view, pointer) }).check()
    }

    fn transform_set(
        &mut self,
        revision: u64,
        plane: &[[f32; 4]; 2],
        angle: f32,
        moving: Option<&[u8]>,
        phase: f32,
    ) -> Result<(), Status> {
        if moving.is_some_and(|bytes| bytes.len() != PIECES) {
            return Err(Status::INVALID_ARGUMENT);
        }
        let pointer = moving.map_or(std::ptr::null(), <[u8]>::as_ptr);
        let (u, v) = (plane[0].as_ptr(), plane[1].as_ptr());
        // SAFETY: `pointer` is null or PIECES readable bytes; `u` and `v` are four readable floats each.
        Status(unsafe { (self.functions.transform_set)(self.context, revision, u, v, angle, pointer, phase) }).check()
    }

    fn sticker_colours_set(&mut self, rgb: Option<&StickerColours>) -> Result<(), Status> {
        let (pointer, count) = rgb.map_or((std::ptr::null(), 0), |table| (table.as_ptr().cast(), STICKER_CLASSES as u32));
        // SAFETY: a null pointer with count zero, or exactly STICKER_CLASSES readable RGB triples.
        Status(unsafe { (self.functions.sticker_colours_set)(self.context, pointer, count) }).check()
    }

    fn scene_look_set(&mut self, look: Option<&Sa2SceneLook>) -> Result<(), Status> {
        let pointer = look.map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: the pointer is null or points to a readable row.
        Status(unsafe { (self.functions.scene_look_set)(self.context, pointer) }).check()
    }

    fn charts_set(&mut self, revision: u64, charts: Option<&[u32]>) -> Result<(), Status> {
        if charts.is_some_and(|charts| charts.len() != SLOTS) {
            return Err(Status::INVALID_ARGUMENT);
        }
        let (pointer, count) = charts.map_or((std::ptr::null(), 0), |charts| (charts.as_ptr(), SLOTS as u32));
        // SAFETY: a null pointer with count zero, or exactly SLOTS readable cell ids.
        Status(unsafe { (self.functions.charts_set)(self.context, revision, pointer, count) }).check()
    }

    fn status_style_set(&mut self, style: Option<&Sa2StatusStyle>) -> Result<(), Status> {
        Status(unsafe { (self.functions.status_style_set)(self.context, style.map_or(std::ptr::null(), |s| s)) }).check()
    }

    fn role_style_set(&mut self, style: Option<&Sa2RoleStyle>) -> Result<(), Status> {
        let f = self.role_style_set.ok_or(Status::UNSUPPORTED)?;
        Status(unsafe { f(self.context, style.map_or(std::ptr::null(), |s| s)) }).check()
    }

    fn status_drawn(&mut self, pane: u32, words: &mut [u32]) -> Result<(), Status> {
        if words.len() != STATUS_WORDS {
            return Err(Status::INVALID_ARGUMENT);
        }
        Status(unsafe { (self.functions.status_drawn)(self.context, pane, words.as_mut_ptr(), words.len() as u32) }).check()
    }

    fn view_pan_set(&mut self, view: u64, dx: i32, dy: i32) -> Result<(), Status> {
        // SAFETY: the call takes only values; the core checks the range.
        Status(unsafe { (self.functions.view_pan_set)(self.context, view, dx, dy) }).check()
    }

    fn style_set(&mut self, revision: u64, piece_style: Option<&[u8]>, channel: u32) -> Result<(), Status> {
        if piece_style.is_some_and(|bytes| bytes.len() != PIECES) {
            return Err(Status::INVALID_ARGUMENT);
        }
        let pointer = piece_style.map_or(std::ptr::null(), <[u8]>::as_ptr);
        // SAFETY: `pointer` is null or PIECES readable bytes.
        Status(unsafe { (self.functions.style_set)(self.context, revision, pointer, channel) }).check()
    }

    fn view_style_set(&mut self, slot: u32, style: Option<&Sa2ViewStyle>) -> Result<(), Status> {
        let row = style.map(|s| Sa2ViewStyle { struct_size: size_of::<Sa2ViewStyle>() as u32, ..*s });
        let pointer = row.as_ref().map_or(std::ptr::null(), |r| r as *const Sa2ViewStyle);
        // SAFETY: `pointer` is null or a live, sized row.
        Status(unsafe { (self.functions.view_style_set)(self.context, slot, pointer) }).check()
    }

    fn frame_submit_panes(&mut self, input: &Sa2FrameInput, panes: &[Sa2Pane]) -> Result<u64, Status> {
        if panes.is_empty() || panes.len() > PANES_MAX as usize {
            return Err(Status::INVALID_ARGUMENT);
        }
        let mut row = *input;
        row.struct_size = size_of::<Sa2FrameInput>() as u32;
        let mut frame = 0u64;
        // SAFETY: `row` is a live, sized row and `panes` holds the 1 to SA2_PANES_MAX panes the count names.
        Status(unsafe {
            (self.functions.frame_submit_panes)(self.context, &row, panes.as_ptr(), panes.len() as u32, &mut frame)
        })
        .check()?;
        Ok(frame)
    }

    fn frame_panes(&mut self, frame_id: u64, rows: &mut [Sa2PaneRow]) -> Result<usize, Status> {
        rows.iter_mut().for_each(|row| row.struct_size = size_of::<Sa2PaneRow>() as u32);
        let n = capacity(rows.len());
        let mut count = 0u32;
        // SAFETY: `rows` holds `n` sized rows; the core writes at most `n` and names the frame's pane count.
        Status(unsafe { (self.functions.frame_panes)(self.context, frame_id, rows.as_mut_ptr(), n, &mut count) })
            .check()?;
        Ok(count as usize)
    }

    fn reference_create(&mut self, pose_count: u32) -> Result<u64, Status> {
        let mut slot = 0;
        // SAFETY: the bound extension accepts this context and a writable handle.
        Status(unsafe { (self.references()?.reference_create)(self.context, pose_count, &mut slot) }).check()?;
        Ok(slot)
    }

    fn reference_prepare(&mut self, slot: u64, image: &EngineImage<'_>) -> Result<(), Status> {
        let row = Self::image_row(image)?;
        // SAFETY: image_row checked the array lengths and image lives through the copy.
        Status(unsafe { (self.references()?.reference_prepare)(self.context, slot, &row) }).check()
    }

    fn reference_retire(&mut self, slot: u64) -> Result<(), Status> {
        // SAFETY: a context-local integer handle, validated by the core.
        Status(unsafe { (self.references()?.reference_retire)(self.context, slot) }).check()
    }

    fn frame_submit_references(
        &mut self, input: &Sa2FrameInput, panes: &[Sa2Pane], slots: &[u64],
    ) -> Result<u64, Status> {
        if panes.is_empty() || panes.len() > PANES_MAX as usize || panes.len() != slots.len() {
            return Err(Status::INVALID_ARGUMENT);
        }
        let row = Sa2FrameInput { struct_size: size_of::<Sa2FrameInput>() as u32, ..*input };
        let mut frame = 0;
        // SAFETY: both arrays have count elements and the input and output are live for this call.
        Status(unsafe {
            (self.references()?.frame_submit_references)(
                self.context, &row, panes.as_ptr(), slots.as_ptr(), panes.len() as u32, &mut frame,
            )
        }).check()?;
        Ok(frame)
    }

    fn stage_begin(&mut self, kind: StageKind, hlsl: &str) -> Result<(), Status> {
        let size = u32::try_from(hlsl.len()).map_err(|_| Status::INVALID_ARGUMENT)?;
        // SAFETY: the text is live for the call, which copies it.
        Status(unsafe {
            (self.stages()?.stage_compile_begin)(self.context, kind as u32, hlsl.as_ptr().cast(), size)
        }).check()
    }

    fn stage_poll(&mut self) -> Result<StagePoll, Status> {
        let mut record = vec![0u8; STAGE_RECORD_BYTES];
        let (mut handle, mut size) = (0, 0);
        // SAFETY: the buffer holds the size that is named and both outputs are live.
        let status = Status(unsafe {
            (self.stages()?.stage_compile_poll)(
                self.context, &mut handle, record.as_mut_ptr().cast(), record.len() as u32, &mut size,
            )
        });
        if status != Status::OK && size == 0 {
            return Err(status);
        }
        Ok(match size {
            0 => StagePoll::Running,
            _ => StagePoll::Ended { handle: (status == Status::OK && handle != 0).then_some(handle), record: text(&record) },
        })
    }

    fn stage_release(&mut self, handle: u64) -> Result<(), Status> {
        // SAFETY: a call without pointers.
        Status(unsafe { (self.stages()?.stage_release)(self.context, handle) }).check()
    }

    fn view_stages_set(&mut self, view: u64, vertex: u64, fragment: u64, overdraw: u32) -> Result<(), Status> {
        // SAFETY: null arrays of length 0, which the header allows for stages that declare none.
        Status(unsafe {
            (self.stages()?.view_stages_set)(
                self.context, view, vertex, fragment, overdraw, std::ptr::null(), 0, std::ptr::null(), 0,
            )
        }).check()?;
        let (given, changes) = self.given.entry(view).or_default();
        *changes += u64::from(std::mem::replace(given, [vertex, fragment]) != [vertex, fragment]);
        Ok(())
    }

    fn view_stage_report(&mut self, frame: u64) -> Result<Sa2ViewStageFrame, Status> {
        let mut row = Sa2ViewStageFrame::new();
        // SAFETY: a writable sized row.
        Status(unsafe { (self.stages()?.view_stage_report)(self.context, frame, &mut row) }).check()?;
        Ok(row)
    }

    fn frame_reference(&mut self, frame: u64, pane: u32) -> Result<Sa2ReferenceRow, Status> {
        let mut row = Sa2ReferenceRow::new();
        // SAFETY: a writable sized row.
        Status(unsafe { (self.references()?.frame_reference)(self.context, frame, pane, &mut row) }).check()?;
        Ok(row)
    }

    fn pick_poll_reference(&mut self, ticket: u64) -> Result<(Sa2PickRow, Sa2ReferenceRow), Status> {
        let (mut row, mut source) = (Sa2PickRow::new(), Sa2ReferenceRow::new());
        // SAFETY: two disjoint writable sized rows.
        Status(unsafe { (self.references()?.pick_poll_reference)(self.context, ticket, &mut row, &mut source) }).check()?;
        Ok((row, source))
    }

    fn reference_render(&mut self, slot: u64, camera: &[f32; 16], width: u32, height: u32) -> Result<u64, Status> {
        let mut ticket = 0;
        // SAFETY: the camera has 16 floats and the ticket is writable.
        Status(unsafe {
            (self.references()?.reference_render)(self.context, slot, camera.as_ptr(), width, height, &mut ticket)
        }).check()?;
        Ok(ticket)
    }

    fn reference_read(&mut self, ticket: u64, rgba: &mut [u8]) -> Result<(), Status> {
        let bytes = u32::try_from(rgba.len()).map_err(|_| Status::INVALID_ARGUMENT)?;
        // SAFETY: the destination holds exactly the byte count passed.
        Status(unsafe { (self.references()?.reference_read)(self.context, ticket, rgba.as_mut_ptr(), bytes) }).check()
    }

    fn reference_stop(&mut self, ticket: u64) -> Result<(), Status> {
        // SAFETY: a context-local integer ticket, validated by the core.
        Status(unsafe { (self.references()?.reference_stop)(self.context, ticket) }).check()
    }

    fn last_error(&self) -> String {
        let mut buffer = vec![0u8; 1024];
        // SAFETY: the buffer holds 1024 bytes.
        unsafe { (self.functions.last_error)(self.context, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        text(&buffer)
    }
}
