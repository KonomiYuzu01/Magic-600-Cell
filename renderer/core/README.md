# Renderer core (S-A2, ABI 12)

`renderer/core/` is the product copy of the selected S-A2 renderer core. It is a native Direct3D 12 producer DLL, `sa2_interop.dll`, that a Godot 4.7.2 .NET host loads. It draws into textures that Godot shares with it, on Godot's device and queue. W-J's per-piece pose path is added as ABI 3, so W-J item 5 (S4, I_a, I_b) and the W3 re-acceptance can run on the S-A2 host with unchanged bars. ABI 4 adds the product API that the Rust display host calls, one C call per RM.14 operation. ABI 5 adds route B: the core's own device presenting in a DirectComposition layer. Route B is accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks. `PROVENANCE.md` lists every file's source under `work/experiments/` and how it changed. The build compiles nothing from there.

## ABI 3

`include/sa2_interop.h` is the contract. `SA2_ABI_VERSION` is 5. The ABI 1 to ABI 3 declarations, layouts and behaviour are kept, and `sizeof(sa2_scene_config)` is still 32. ABI 3 added:

```c
typedef struct sa2_wj_config {   /* 48 bytes on x64 */
    uint32_t struct_size, flags; /* flags: SA2_SCENE_NO_VRAM only */
    const char* menu;            /* "S4", "I_a" or "I_b" */
    const char* data_utf8;       /* the directory prepare_wj.py wrote */
    double turn_ms;              /* 0 < turn_ms <= 10000 */
    const char* inject;          /* NULL or one of W-J's five faults */
    uint32_t trace_ms, reserved; /* 1..3600000 ms; reserved = 0 */
} sa2_wj_config;
SA2_API int32_t sa2_scene_load_wj(sa2_context* ctx, const sa2_wj_config* config);
SA2_API int32_t sa2_scene_lattice_check(sa2_context* ctx, const char* directory_utf8);
```

A W-J scene uses the ABI 2 calls (`sa2_scene_produce`, trace begin and end, `sa2_scene_write_run`, `sa2_scene_geometry_check`, `sa2_identity`, `sa2_scene_unload`) with W-J's revision protocol, its pose check (`pose_check.json`), its geometry references and its output formats. The header comment at the end of `sa2_interop.h` gives the details.

W1..W4 load with `sa2_scene_load` as before. They keep S-B's readers, label protocol, checks and output files. They draw through W-J's pose-path shaders with identity poses and the pose path disabled. The identity lists `lattice_cs.dxil` as well.

## ABI 4

ABI 4 adds one C call per RM.14 operation of the Rust display host (`rust/c600-display/src/host.rs`). Every new struct starts with `struct_size`, every call returns a status and sets the last error, and invalid arguments return `SA2_E_INVALID_ARGUMENT` before any state check. The new status `SA2_E_UNAVAILABLE` (10) means the core cannot perform the operation and did nothing.

| RM.14 operation | C call | Struct (bytes on x64) |
| --- | --- | --- |
| `describe_backend` | `sa2_describe` | SupportReport as JSON |
| `adopt_engine` | `sa2_engine_adopt` | `sa2_engine_image` (80) |
| `prepare` | `sa2_prepare` | `sa2_preparation` (112) |
| `poll` | `sa2_poll` | `sa2_poll_row` (32) |
| `activate` | `sa2_activate` | 32-byte stamp digest |
| `cancel` | `sa2_cancel` | reason and `superseded_by` |
| `retire` | `sa2_retire` | - |
| `submit_frame` | `sa2_frame_submit` | `sa2_frame_input` (264) |
| `read_frame_reports` | `sa2_frame_reports` | `sa2_frame_report` (104) |
| `read_presented` | `sa2_presented` | `sa2_presented_row` (56) |
| `request_pick` | `sa2_pick_request` | - |
| `poll_pick` | `sa2_pick_poll` | `sa2_pick_row` (112) |
| `recover` | `sa2_recover` | JSON refusal |
| host services | `sa2_resize`, `sa2_counters`, `sa2_device_status` | `sa2_counter_values` (64) |

What each call does:

- The product draws the loaded scene's model: every stateful call needs a scene from `sa2_scene_load` or `sa2_scene_load_wj` and refuses inside a trace. Product frames use their own label, pose, constant and query resources, so W1..W4 and W-J outputs are unchanged.
- `sa2_engine_adopt` validates and copies the image on the CPU, with no GPU work or wait, also during device loss (RM.16). The next frame naming that revision uploads it into the oldest of three GPU ring copies; reusing a copy first waits for the frame that last uploaded into it.
- `sa2_prepare` uploads the per-slot visibility and instance IDs on the producer queue with its own command list and signals the product fence; `sa2_poll` reports ready at that fence. A ticket cancelled while pending stays cancelled after its upload completes, and a cancelled or failed ticket keeps answering that state (RM.17). At most 256 tickets hold GPU memory (2 MiB each) until their sets are released.
- `sa2_frame_submit` checks the stamp, draws into the frame target through the same handover as `sa2_scene_produce`, and returns the ready fence value as the frame ID. One `ClearRenderTargetView` without rectangles clears the target.
- `sa2_frame_reports` returns, in frame order, the GPU time from timestamp queries and `view_vertex_evals` from the pipeline-statistics `VSInvocations` of the frame's draw (RM.39).
- On a `sa2_attach` context, `sa2_presented` and `sa2_recover` return `SA2_E_UNAVAILABLE`: the core owns no swap chain and no device there, so it cannot confirm a presentation (RM.26) or recover (RPI.46). `sa2_recover` still writes the refusal with the removal reason. ABI 5's `sa2_create` context has their positive paths (below).
- `sa2_pick_request` draws an ID pass with the frame's camera, engine copy and set into an `R32_UINT` target (the same vertex stage, `id_ps` writes the instance ID), copies one texel to a readback buffer and signals the product fence. A newer surface or view generation, a resize, a retired set or a replaced engine copy makes the reply stale (RPI.23 to RPI.25).
- `sa2_resize` recreates the depth and ID targets after a confirmed drain, once all three slots are registered at the new size.

Frame drawing goes through one internal seam, `sa2::FrameTarget` (`src/frame_target.h`). Its implementations are the Godot-texture route (`SlotTarget`, a registered ring slot) and, since ABI 5, route B's surface (`SurfaceTarget`, the composition swap chain's current back buffer). The device-free logic (validation, tickets, stamps, reports, picks, counters, device loss) is in `src/product.cpp` and is covered by the CPU self-test. The GPU side is in `src/scene.cpp` and `shaders/product.hlsl`.

The ABI 1 `clear_code` path still batches up to 32 rectangles per `ClearRenderTargetView`, as measured for S-A2; the ABI 4 passes clear one whole target per call.

## ABI 5 (route B, accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks)

The record is `docs/wiki/decisions/owner-decisions-2026-11-18-route-b.md`. The route B parts are adapted from the C9 present probe `work/experiments/c9-present-probe/` (PR 245); `PROVENANCE.md` names the files and digests. ABI 5 adds no struct. It extends `sa2_presented_row`, which no ABI 4 core wrote, with `display_qpc`, the SyncQPCTime of the statistics row that confirmed the frame. The Godot-texture route (`sa2_attach`, the ring slots, W1..W4 and W-J) is unchanged.

```c
#define SA2_TARGET_SURFACE 0xFFFFFFFFu  /* sa2_frame_input.target */
#define SA2_SURFACE_SYNC_INTERVAL 1u    /* Present sync interval */
#define SA2_SURFACE_BUFFERS 3u          /* FLIP_DISCARD, latency waitable, maximum latency 2 */
#define SA2_SURFACE_MAX_PX 16384u
SA2_API int32_t sa2_create(uint64_t adapter_luid, const sa2_config* config, sa2_context** out);
SA2_API int32_t sa2_surface_attach(sa2_context* ctx, uint64_t hwnd, int32_t x, int32_t y, uint32_t width, uint32_t height);
SA2_API int32_t sa2_surface_move(sa2_context* ctx, int32_t x, int32_t y);
SA2_API int32_t sa2_surface_swap_chain(sa2_context* ctx, uint64_t* out);
SA2_API int32_t sa2_surface_detach(sa2_context* ctx);
SA2_API int32_t sa2_adapter_luid(uint64_t adapter, uint64_t* out_luid);
```

- `sa2_create` makes the core's own device with the D3D12 device factory (not stored as the process singleton, so never Godot's device) on the adapter with that LUID (0: the first hardware adapter), with its own DIRECT queue and the context setup `sa2_attach` makes. An unknown LUID is `SA2_E_INVALID_ARGUMENT`; no hardware adapter or no device factory is `SA2_E_UNSUPPORTED` (there is no `D3D12CreateDevice` fallback).
- `sa2_adapter_luid` (C9 U4, added without an ABI change) writes the LUID of a host's adapter pointer in `sa2_create`'s form, through `QueryInterface` for `IDXGIAdapter` and `IDXGIAdapter::GetDesc`, with no device and no GPU work. The shell and the acceptance host call it with Godot's `PhysicalDevice` driver resource, so neither indexes the adapter's vtable nor reads `DXGI_ADAPTER_DESC` itself.
- `sa2_surface_attach` makes a DirectComposition target for the window, one visual at (x, y), and a composition swap chain (B8G8R8A8_UNORM, three FLIP_DISCARD buffers, the frame-latency waitable, maximum latency 2) on the producer queue. `sa2_surface_move` moves and commits the visual, also during device loss. `sa2_surface_detach` needs the scene unloaded and a drain. `sa2_surface_swap_chain` (C9 diagnostics, added without an ABI change, so a shell treats it as optional) writes the current swap chain's address, which the shell records so that a PresentMon capture can tell the core's presents from Godot's; a resize or recovery makes a new chain. On a `sa2_create` context the ring-slot calls answer `SA2_E_WRONG_STATE`, and the scene loads at the surface's size.
- A frame with target `SA2_TARGET_SURFACE` waits for the back buffer's previous frame, then for the latency waitable, draws through a second product pipeline for the B8G8R8A8 format, presents with sync interval 1 and records `GetLastPresentCount`.
- A product frame on the surface whose frame-latency wait lasts longer than 5 ms reads the statistics once during that wait for `sa2_presented`'s ledger (C9, 26 November 2026; `latency_wait` in `src/product.h`, the CPU check `latency wait`). The shell's frame loop blocks in that wait for most of a refresh and calls `sa2_presented` right after it, within a millisecond of the vblank, when DXGI may or may not have posted that vblank's statistics yet; one sample per frame then passed a present count whenever that race changed sides from one frame to the next (the owner-machine sitting of 25 November 2026). A scene frame's wait is unchanged.
- `sa2_presented` confirms a frame only by the probe's exact rule: a `GetFrameStatistics` row of the frame's swap-chain generation whose `PresentCount` equals the frame's count and is not above `GetLastPresentCount`. A frame whose count a row passed, or whose generation ended, is never reported; a failed statistics call returns `SA2_OK` with no row unless the device is removed. The rule is the pure function `present_match` in `src/product.cpp`, with CPU self-tests.
- A traced scene frame on the surface (`sa2_scene_produce` with `SA2_TARGET_SURFACE`; C9, owner item 9, 20 Nov 2026) records its trace index, swap-chain generation and present count. The core samples the surface's `GetFrameStatistics` after each present and at `sa2_scene_trace_end` and confirms traced frames by the same exact rule (`TracePresents` in `src/product.cpp`). `sa2_scene_write_run` on a `sa2_create` context also writes `presented.jsonl`, one `{"display_qpc", "frame", "present_count"}` row per confirmed traced frame in trace order (`frame` is the trace index, `display_qpc` the confirming row's SyncQPCTime), and refuses an existing one. The acceptance finalizer takes route B's displayed seconds from it, because PresentMon marks every present of the composition chain Dropped.
- `sa2_recover` on a removed device builds a new device and queue on the same adapter, a new swap chain as the same visual's content (or a rebuilt target and visual on the same window and rectangle), and the scene again from its retained config, and only then releases the old objects. The adopted CPU engine image is kept, `device_epoch` increases by one, and it writes `{status: "recovered", reason, device_epoch, device_removed: "0x%08x"}`. Old tickets, sets, frames and picks answer `SA2_E_WRONG_STATE`, unread old reports are dropped, and numbers keep counting. A live device answers `SA2_E_WRONG_STATE` with `status: "not_removed"`.
- `sa2_resize` resizes the swap chain after a drain; `sa2_describe` reports interface version 5 and lists F22 (recover) and F23 (read_presented) as supported only on a `sa2_create` context with a surface; `sa2_remove_device` works on a `sa2_create` context.

## C9 U5: user shader stages (additive in ABI 5)

The U5 design names ABI 6; these calls are added to ABI 5 instead, `SA2_ABI_VERSION` stayed 5 and no earlier call changes. (ABI 6 is ADR-D02's view shape, below.) The header comment before the declarations gives the contract.

```c
#define SA2_STAGE_VERTEX 1u
#define SA2_STAGE_FRAGMENT 2u
#define SA2_STAGE_RECORD_BYTES 65536u
#define SA2_STAGE_HLSL_MAX_BYTES 1048576u
#define SA2_STAGE_ARRAY_MAX 1048576u
SA2_API int32_t sa2_stage_compile(sa2_context* ctx, uint32_t kind, const char* hlsl_utf8, uint32_t hlsl_size, uint64_t* out_handle, char* record, uint32_t record_size, uint32_t* out_record_size);
SA2_API int32_t sa2_scene_stages(sa2_context* ctx, uint64_t vertex_stage, uint64_t fragment_stage, uint32_t overdraw, const uint32_t* vertex_arrays, uint32_t vertex_count, const uint32_t* fragment_arrays, uint32_t fragment_count);
SA2_API int32_t sa2_stage_report(sa2_context* ctx, sa2_stage_frame* out); /* sa2_stage_frame: 64 bytes on x64 */
SA2_API int32_t sa2_stage_release(sa2_context* ctx, uint64_t handle);
```

- A stage is HLSL text with one fixed entry: `uint m600_vertex(float x, float y, float z, float w, float t, out float3 position)` (x, y, z, w: Q*world; the result is the coverage code, 0 a point, 1 singular_neighbourhood, 2 nonfinite) or `float3 m600_fragment(float class_, float shade, float x, float y, float z, float t)` (x, y, z: the projected 3D position). Its arrays are `StructuredBuffer<float> m600_vertex_arrays : register(t20)` and `m600_fragment_arrays : register(t21)`; the core declares a buffer behind a `#define` guard only when the stage text does not name it.
- `sa2_stage_compile` composes the stage text with the core's `geometry.hlsl`, `draw.hlsl` and `shaders/stages.hlsl`, embedded in the DLL at build time by `embed.cmake`, and compiles every pass with DXC at run time with exactly `-T <vs|ps|cs>_6_2 -E <entry> -HV 2021 -Gis -denorm preserve -O3 -Ges -WX`. `dxcompiler.dll` and `dxil.dll` load from the DLL's own folder by absolute path, never the search path; the build does not copy them. The compile record holds the compiler and validator versions, the arguments, and the SHA-256 of the composed source and of each pass's DXIL. A failure records `EV3:input.stage_compile_failed` with DXC's error text and keeps the built-in chain usable.
- `sa2_scene_stages` attaches a chain to the loaded W1..W4 scene outside a trace. Every later `sa2_scene_produce` frame, traced or not, on a ring slot or route B's surface, runs RPI.72: eval (compute, the chain up to Q*world with a traced frame's W3 turn, the vertex stage, camera and clip), bound (compute, `rust/c600-display/src/raster.rs`'s raster bound with an exact 64-bit sum), decide (stopped when U exceeds width * height * overdraw), then the user draw under `D3D12_PREDICATION_OP_EQUAL_ZERO` and the built-in draw under `NOT_EQUAL_ZERO`. This attachment has no effect on product frames, W-J or frames without a chain. C9 U5c changed U5b's rule, under which traced frames drew without the chain: the renderer gate measures traced frames, so they must run the stages.
- `sa2_stage_report` returns the oldest completed chain frame not yet returned (U, the allowance, the stop decision and the pixel-shader invocations of both draws), so a caller that reports after each frame and again while the frame number rises sees every chain frame once, in order; with none waiting it returns the last row again. At most 4096 rows wait (C9 U5c; U5b returned only the newest).
- A stage compile that cannot load DXC, compose a pass or build a pipeline returns its status with the compile record; no exception crosses the ABI (C9 U5c).
- Composition refuses, before DXC runs, stage text that could change the core code it is composed with instead of only adding declarations (C9, 1 December 2026; `isolation_refusal` in `src/stage_rules.cpp`): anywhere in the text, a line splice (a backslash that ends a line) or the trigraph `??=` or `??/`; a `/*` comment that does not end; and outside comments (a line comment ends at `\n` or `\r`), `#` or `%:` (a preprocessor directive), a string or character literal, a backslash, `_Pragma` or `__pragma`, a writable resource type (`RW...`, `AppendStructuredBuffer`, `ConsumeStructuredBuffer`, `RasterizerOrdered...`), which could alias the frame row that RPI.72's decision reads (u3), and a name the core's sources contain that begins `m600` or `M600`, such as `m600FrameOut`, other than the two entries and the two array buffers (a stage's own `m600_` names, as the language's generated stages use, stay allowed). Such a stage answers `SA2_E_CHECK_FAILED` with `EV3:input.stage_compile_failed` and the reason in its record, as any pass source that cannot be composed. The array guards read the text without its comments. The CPU check `stage arguments` covers the rule.

## ABI 6: a view's shape (ADR-D02, a candidate behind --d02)

On 26 November 2026 the owner asked for smaller stickers at Look Lab's opening values. ABI 6 adds one call; every ABI 5 call, struct and behaviour is unchanged, and a view whose shape was never set draws byte-identically to ABI 5. The header comment before the declaration gives the contract.

```c
#define SA2_SHAPE_DEFAULT_CELL_SHRINK 0.76f /* ABI 5's constants */
#define SA2_SHAPE_DEFAULT_STICKER_SHRINK 0.82f
#define SA2_SHAPE_DEFAULT_D4 1.18f
#define SA2_SHAPE_DEFAULT_ZOOM 1.15f
SA2_API int32_t sa2_view_shape_set(sa2_context* ctx, uint64_t view, const sa2_view_shape* shape); /* sa2_view_shape: 24 bytes on x64 */
```

- The shape is the cell shrink (Look Lab's 1 - gap), the sticker shrink, d4 and the zoom (Look Lab's 1 / tan(fov / 2)), per view. A NULL shape restores the defaults; a value that is not finite or lies outside its range is refused and changes nothing.
- The shape is device-free product state: it is set outside a trace with a scene loaded, kept by `sa2_recover`, forgotten by `sa2_scene_unload`. A frame keeps its shape, so a pick on it draws its ID pass with that shape. The shaders do not change: the values go into the constants that `geometry.hlsl` already reads.
- `python renderer/core/check_core.py --shape` runs `sa2_selftest.exe --warp --shape --debug` on WARP only: the default shape draws byte-identically to no call, a smaller sticker shrink and the opening values cover fewer pixels, another view keeps its shape, every non-finite or out-of-range value is refused without changing a frame, NULL restores the defaults and an unloaded scene refuses the call.

## ABI 7: per-piece style (ADR-D02 B14, a candidate behind --d02)

ABI 7 adds the piece style and four style slots; every ABI 6 call, struct and behaviour is unchanged. The header comment before the declarations gives the contract.

```c
SA2_API int32_t sa2_style_set(sa2_context* ctx, uint64_t revision, const uint8_t* piece_style, uint32_t channel);
SA2_API int32_t sa2_view_style_set(sa2_context* ctx, uint32_t slot, const sa2_view_style* style); /* sa2_view_style: 316 bytes on x64 */
```

- A piece style is one byte per piece and channel (fill: a palette entry and the dim-set bit; outline: a palette entry), bound to the adopted revision; an adoption drops it. A style slot holds the tint and dim modes, the dim amount, the outline width, 16 RGBA palette entries and a 3x3 output colour matrix. A one-view frame uses slot 1; a composite frame's pane names its slot.
- A frame draws styled only when its slot changes something (a drawn non-zero piece byte, a dim that applies, a matrix other than the identity); otherwise it draws through the unchanged product pipeline. The styled pass (`shaders/styled.hlsl`) reuses `product.hlsl`'s vertex stage and `draw.hlsl`'s colour, and runs under its own root signature (the product's twenty parameters, then t17 and b1). Its DXIL is embedded in the DLL (`embed_dxil.cmake`), so the build identity's eight shader files and the acceptance harness's copied set are unchanged. The piece style is uploaded with the engine ring copy, whose key includes the style's version.
- `python renderer/core/check_core.py --style` runs `sa2_selftest.exe --warp --style --debug` on WARP only: a slot that changes nothing and an empty mask draw byte-identically to no style; a fill tint and an outline on a quarter of the pieces change only pixels those pieces cover; a style for another or a replaced revision is refused; a focus dim and a colour matrix change the frame without a piece style; clearing the slot restores the unstyled frame.

## ABI 8: the composite frame (ADR-D02 B18a, a candidate behind --d02)

ABI 8 draws up to four panes of one engine revision into one target as one frame, so Global and Local are drawn at once with one present and one `presented` row. Every ABI 7 call, struct and behaviour is unchanged.

```c
#define SA2_PANES_MAX 4u
SA2_API int32_t sa2_frame_submit_panes(sa2_context* ctx, const sa2_frame_input* frame, const sa2_pane* panes, uint32_t count, uint64_t* out_frame_id); /* sa2_pane: 112 bytes */
SA2_API int32_t sa2_frame_panes(sa2_context* ctx, uint64_t frame_id, sa2_pane_row* rows, uint32_t capacity, uint32_t* out_count); /* sa2_pane_row: 32 bytes */
```

- One clear of the whole target, one draw per pane with viewport and scissor at its rectangle, each with its own constants (its camera, its view's shape), resource set and style slot, then one present and one frame ID. The frame input names the first pane. Rectangles lie inside the target and do not overlap; 0 or more than four panes, a pane's set prepared at another engine revision, and the other checks refuse the whole frame.
- Each pane draws inside its own pipeline-statistics query; `sa2_frame_panes` answers each pane's vertex evaluations and the report's `view_vertex_evals` is their sum. A pick on a composite frame draws the ID pass with the pane that holds the point (its camera, set, shape and viewport), and its reply names that pane's view, view generation and publication generation. Each view keeps its own publication generation: only the first pane's set must carry the frame input's.
- `python renderer/core/check_core.py --panes` runs `sa2_selftest.exe --warp --panes --debug` on WARP only: one pane covering the target is byte-identical to `sa2_frame_submit`; each of two 300 x 300 panes matches its one-view frame drawn at 300 x 300 (at most 1% of covered pixels differ by more than 2); pixels outside every pane hold the clear colour; overlap, a fifth pane and a mixed revision are refused; a pick in each pane names its view and the one-view pick's instance; the composite frame's vertex evaluations equal the two one-view frames' sum.

## ABI 9: a view's focus (ADR-D02 B18c, a candidate behind --d02)

ABI 9 gives a view a focus: Local's own projection, the cap it draws and the spread that pulls its cells apart. Every ABI 8 call, struct and behaviour is unchanged, and the default focus draws byte-identically to ABI 8.

```c
#define SA2_PROJECTION_PERSPECTIVE 0u
#define SA2_PROJECTION_ORTHOGRAPHIC 1u
#define SA2_FOCUS_NONE 0xFFFFFFFFu
SA2_API int32_t sa2_view_focus_set(sa2_context* ctx, uint64_t view, const sa2_view_focus* focus); /* sa2_view_focus: 24 bytes */
```

- A focus is a projection (perspective or orthographic), a focus cell (0 to 599, or `SA2_FOCUS_NONE`), a threshold `focus_cos` (-1 to 1) and a spread (1 to 3). NULL restores the default (perspective, none, -1, 1). A shape set later keeps the focus, and a frame keeps the focus it was drawn with, so a pick on it uses the same one.
- With a focus cell the core turns the cell's unit centre (the pole) to +w before the view's camera, as Look Lab's `LocalShape.Frame` does, so the cap faces the viewer. A sticker whose posed, unshrunk centre has a dot product with the pole below `focus_cos` is placed outside the clip volume. The spread moves each drawn sticker by (spread - 1) times its posed cell centre's projection. The orthographic projection drops d4's divide.
- `python renderer/core/check_core.py --focus` runs `sa2_selftest.exe --warp --focus --debug` on WARP only: the default focus draws byte-identically to no call; with cell 150's pole turned to +w and orthographic, the whole view changes the picture; the cap test (121/125) draws fewer pixels, around the target's centre; the spread changes the picture; another view keeps its frames; a later shape keeps the focus; a refused focus changes nothing, and NULL restores the default. It writes three pictures beside its report.

## ABI 10: a view's layout (ADR-D02 B23, bare; a candidate behind --d02)

ABI 10 lets a view draw as Look Lab's Hopf rings instead of the projection chain. Every ABI 9 call, struct and behaviour is unchanged, and a view whose layout was never set draws byte-identically to ABI 9.

```c
#define SA2_LAYOUT_CHAIN 0u
#define SA2_LAYOUT_HOPF_RINGS 1u
#define SA2_HOPF_RINGS 20u
SA2_API int32_t sa2_view_layout_set(sa2_context* ctx, uint64_t view, const sa2_view_layout* layout); /* sa2_view_layout: 1560 bytes */
```

- The row carries Look Lab's `tools/looklab/fixtures/hopf-rings.json`: J, K, the 20 rings' origins and each cell's ring and half-step. The core checks them against its own cells: each centre must project onto its ring's plane at the phase of its half-step. It then builds Look Lab's `GlobalLayout` ring charts (RingRadius 2.62, BaseRadius 8.063, RingScale 0.28) into one table that the product passes read at t18. Every view that names the rings shares the table; a different set is refused.
- `SA2_LAYOUT_RING_SHEET` (2u, ADR-D02 B22, added before any release) lays the same charts flat as Look Lab's ring sheet: 20 rows of 30 cell charts, each cell's centre at (0.408 (h/2 - 14.75), -0.342 (r - 9.5)). The camera does not turn the sheet. A view takes either Hopf layout only once the Hopf table exists, and both kinds build it. (The table was first built for the rings alone, so a sheet named first drew from an empty root SRV and hung the owner's GPU, DXGI_ERROR_DEVICE_HUNG. The shader now also clamps the chart index it reads.)
- A sticker is placed by the chart of the cell nearest the posed centre of its own cell, in Hopf coordinates: the ring of the nearest base point, then the place of the nearest phase along it. So a sticker whose piece is not posed uses its own cell's chart. The placed point turns by the camera's upper 3 x 3 (the shell sends the linked 3D spin) and is drawn at the view's zoom; d4 and the focus are unused.
- Under a Hopf layout a view draws no turn (ADR-D02 B22 rest, ADR-D02.10): `sa2_transform_set` turns the moving pieces of chain views only, so under a chart Global draws no sweep while Local sweeps.
- `python renderer/core/check_core.py --hopf` runs `sa2_selftest.exe --warp --hopf <hopf-rings.json> --debug` on WARP only. It checks that:
  - on the CPU, the table built from the rings' own centres puts the 20 ring centres at a dodecahedron's vertices;
  - the chain layout and NULL draw byte-identically to no call;
  - malformed or unfitting rings are refused and change nothing;
  - the rings change the picture around its centre, and the camera turns them;
  - each cell's centre lies at its own place on the ring sheet, and the sheet draws another picture around the centre, which the camera does not turn;
  - the ring sheet named on a fresh context, before any rings, draws the same picture;
  - another view keeps the chain, and the same rings on a third view draw the same picture.

### Focus layers in the core (ADR-D02 B17, ADR-D01.46; added to ABI 10 before any release)

```c
#define SA2_STYLE_HIDE_MARKED 3u
#define SA2_STYLE_HIDE_UNMARKED 4u
```

- A style slot's `dim_mode` may hide the pieces that the dim modes would dim: their stickers are not drawn, so what lies behind them shows. ADR-D01.46's focus layer marks the pieces its focused predicate leaves out (`SA2_STYLE_DIM` in the fill byte) and chooses dimmed or hidden per slot.
- Picking follows visibility: the ID pass of a frame, or of the pane under the point, draws with the style that frame or pane drew with (the embedded `styledVs` and `styledIdPs`), and a piece the slot hides or dims answers no instance. A tint, an outline or the matrix leaves the answer unchanged; a frame drawn without a style picks as before. A pick on a styled frame whose engine copy has since taken another piece style is `SA2_PICK_STALE_ENGINE`.
- `python renderer/core/check_core.py --style` also runs the WARP focus-layer check: hiding the marked pieces draws what a set without them draws (at most 1% of covered pixels differ by more than 2 in a channel); at sample points the hiding frame's picks never name a hidden piece and name the piece behind where there is one, the dimming frame's never name a dimmed one, and an outline alone changes no pick; one styled pane covering the target picks as the one-view frame; the stale rule holds.

## ABI 11: a view's pan (the owner's item of 1 December 2026; a candidate behind --d02)

ABI 11 moves a view's picture inside its pane (or a one-view frame's whole target) by a number of pixels. Every ABI 10 call, struct and behaviour is unchanged, and a view whose pan is (0, 0), as every view's is until one is set, draws byte-identically to ABI 10.

```c
#define SA2_VIEW_PAN_MAX 8191
SA2_API int32_t sa2_view_pan_set(sa2_context* ctx, uint64_t view, int32_t dx, int32_t dy);
```

- The pan is (dx, dy) pixels, x right and y down, at most `SA2_VIEW_PAN_MAX` on each axis (a value outside is `SA2_E_INVALID_ARGUMENT` and changes nothing). It applies to every product frame and pane that draws the view, a preview pane of it included, and to their ID passes. The scissor stays at the pane, so nothing is drawn outside it and a neighbouring pane is untouched.
- D3D12 clips every primitive to the viewport, so a viewport that was only moved would cut the picture at the moved edge. The core therefore centres the viewport on the pane's centre moved by the pan, grows it by |dx| on the left and the right and by |dy| at the top and the bottom, and scales the view's zoom by h / (h + 2 |dy|) for a pane h pixels high (`product.cpp`'s `placement`). The projection's pixel scale (zoom × h / 2 on both axes, `geometry.hlsl`) is kept, so the picture keeps its size and the parts the pan brings in are drawn. No shader changes. With a zero pan, the viewport and the zoom are the pane's and the shape's, bit for bit. `SA2_VIEW_PAN_MAX` keeps the grown viewport of a 16384-pixel target inside D3D12's viewport bounds.
- A pick follows the pan: a frame and each pane record the shape they drew with (the pan included), and the ID pass draws with that pan, not the view's current one, through the same placement. Which pane holds a point is unchanged. The status table's patterns (ADR-D01.65) are laid out in target pixels and do not move with the picture.
- Like the shape, the pan is device-free product state kept with the view's shape: it needs a loaded scene outside a trace, works during device loss, is kept by `sa2_recover` and forgotten by `sa2_scene_unload`. `sa2_view_shape_set`, `sa2_view_focus_set` and `sa2_view_layout_set` keep it.
- The CPU self-test's check view pan covers the range, the placement (a zero pan, the grown viewport's centre and cover, the pixel scale, the viewport bounds), the pan per view in frames and panes, a pick's frame pan, and device loss.
- `python renderer/core/check_core.py --pan` runs `sa2_selftest.exe --warp --pan --debug` on WARP only. It checks that:
  - a zero pan draws byte-identically to no call, in a one-view frame and in a composite frame;
  - a panned pane is the window of an unpanned pane larger by the pan's reach at the same pixel scale (at most 1% of covered pixels differ by more than 2 in a channel), and the strip the pan brings in is drawn;
  - the other pane and every pixel outside the panned pane are unchanged, and a one-view frame moves the same way;
  - a pick at the moved point names the unpanned pick's instance after the view's pan has changed again, and the other view's pick is unchanged;
  - a refused pan and the shape, focus and layout setters change nothing, (0, 0) restores the unpanned frames, and an unloaded scene refuses a pan.

## ABI 12 reference images

A composite can show one adopted head and independent fixed states. An image belongs to the loaded scene.
The frame stamp still describes the adopted head. A reference needs no publication or activation at that head.
No shader, model identity, frame basis or ABI 1?11 layout changes.

1. Call `sa2_reference_create(ctx, pose_count, &slot)` to reserve space. A slot holds one committed upload buffer.
   Its charge is 259,800 ? 4 bytes, plus 177,120 ? 4 and 68 per pose when posed, rounded up to 65,536 bytes.
   A lattice image costs 1,048,576 bytes and a two-pose image costs 1,769,472. Reservations and still-busy retired
   images count toward 12,800,000 bytes. `SA2_E_REFERENCE_BUDGET` refuses even a single image above that limit.
2. Call `sa2_reference_prepare(ctx, slot, &image)` with the same count. The core validates the ABI 4 arrays and
   copies labels, piece indices, matrices and lattice entries directly into that buffer. It keeps the caller's
   revision and 32 digest bytes verbatim. Equal digests never alias two uploads. A second prepare is refused.
3. Bind for one frame with `sa2_frame_submit_references(ctx, &input, panes, slots, count, &frame)`.
   Each zero in the parallel array uses the ABI 8 live path. Every nonzero entry uses its immutable image
   and draws all 259,800 stickers. The view supplies its camera, shape, layout and pan. Reference panes require
   zero resource set and style and reject preview flags. Revision-bound transforms, chart overrides, piece styles,
   status and error hatching belong to the live state. The shared sticker palette and scene look apply to both.
   The host can identify a history pane by its slot. ADR-D03.16's moved-piece outline belongs on the live pair,
   where the pieces are now. That separate style change remains outside this ABI.
4. After production, call `sa2_frame_reference(ctx, frame, pane, &source)` for each pane while its frame is
   retained. It returns a 56-byte `sa2_reference_row` even if that slot has retired. Start picks through
   `sa2_pick_request`, then use `sa2_pick_poll_reference(ctx, ticket, &row, &source)`. Initialise each output
   row's `struct_size`. A reference hit returns the one-based sticker slot, zero for a miss. The legacy poll
   refuses to consume such a ticket. A pick requested after retirement is stale. Moving the live head alone
   leaves the reference pick valid.
5. For a picture without a frame, call `sa2_reference_render(ctx, slot, camera, width, height, &ticket)`.
   It queues a full default-shape draw with the given column-major camera. A single job owns its own target,
   depth, constants and readback, each side at most 4096 pixels. Its staging is bounded separately at 64 MiB.
   `sa2_reference_read(ctx, ticket, rgba, bytes)` copies exactly width ? height ? 4 RGBA8 bytes in top-down
   rows once ready. `SA2_E_UNAVAILABLE` means retry later. `sa2_reference_stop(ctx, ticket)` discards a job.
   A stale or already consumed ticket returns `SA2_E_WRONG_STATE`. No GPU wait is issued on these calls.
   Work shares the producer queue, so the extra draw can still affect frame times.
6. Call `sa2_reference_retire(ctx, slot)` to end new uses. Frame and product fences separately protect pending
   reads. A capture can still be read after retirement or resize. On device loss old slots answer
   `SA2_E_REFERENCE_LOST`. Create fresh slots and upload the caller's saved states after recovery.

### Checks and gate

`python renderer/core/check_core.py --reference --panes --style` runs CPU and WARP checks. The first reference
case compares each half against a separate live draw at the same origin, holds the producer queue during a head
change and reads back the earlier image. It also checks a synthetic off-lattice pose, four panes, equal digests,
retirement, stop, resize and pick identity. The next case forces WARP device removal. The CPU check covers
recovery bookkeeping and the two completion timelines. The panes check prints the live 640 ? 360 RGBA SHA-256
and checks byte equality through the legacy and zero-binding paths. Compare digests on the same WARP and SDK build.

The default driver requires the D3D12 debug layer. On a machine without Graphics Tools, explicitly adding
`--no-debug-layer` marks the run and its JSON reports as incomplete and allows 60 seconds for a software fence
wait on a shared machine. Repeat with the layer enabled for acceptance.
The Rust fake provides synthetic pixels for ticket tests only. The shell resolves the nine ABI 12 exports in
`REFERENCE_SYMBOLS` order. The bridge binds them through a separate `ReferenceFunctions` table so the base creation
table keeps its size. The host submits live panes first and reports only those panes to the preview and view jobs.
The product window has no reference controls. See [the acceptance scene](../acceptance/README.md#abi-12-reference-panes)
for the surface build and `-ReferencePanes` option.

For the owner-machine gate use the product W3 scene at native resolution, all stickers, the most demanding live
animation and enabled cues. Compare equal pane layouts with zero, one, two and three reference panes, including
a jumbled capture during live motion. Measure peak VRAM and incremental slot and staging bytes, average FPS and
p99 frame time in PresentMon, frame cost relative to live-only panes, and selection through first presented frame
carrying the chosen digest. Record the adapter and build. Keep the 30 fps average and 33.3 ms p99 bars and the
existing memory gate. WARP elapsed times include software rendering and consumer readback.

## Product view stages (additive in ABI 12)

A trusted host admits a solver's `.6cs` through the stage checker, display sink and generator. It passes the exact generated bytes to `sa2_stage_compile` outside frame submission, checks the compile record, and keeps the mapping from handle to digest. The product passes are in `view_core_passes` and `view_passes`. The core checks the generator header, vocabulary, array binding and loop forms as composition safeguards. The header is no proof of admission. The host must never accept HLSL from a solver.

- `sa2_stage_compile_begin` and `sa2_stage_compile_poll` are the same compile on a thread of the core, so no frame waits for it. One runs at a time: a second begin and a `sa2_stage_compile` meanwhile answer `SA2_E_WRONG_STATE`. A poll with an empty record means that it still runs; its result is given once. A recovery and a detach end it: a job for a lost device leaves no handle, and a detach waits for the thread. Later compiles of the same text answer from the registry as before.
- Call `sa2_view_stages_set` with one solver view ID, handles (0 chooses a built-in stage), the admitted overdraw and the arrays as binary32 words. Both handles zero detach. Global and Local are forbidden. The caller owns that distinction. If the view occurs twice or more, all its panes draw built-in and the report names the first with `SA2_VIEW_STAGE_REPEATED`. A hidden view costs no evaluation. A failed replacement leaves the previous attachment intact. To show built-in output while compiling, detach first. Show loading, compile errors and stopped status in the host.
- For both product and loaded-scene stages the core folds the exact `m600-stage-hlsl/1` array scan at composition. Attachment checks all words, including unused elements, and appends one private nonfinite flag per array buffer. The entry reads that flag before user operations. Generated bytes, declared counts, offsets and stage digests stay the same. The composed pass and DXIL digests must be recorded for the new build. Earlier measurements apply only to their recorded builds.
- A vertex receives the shrunk, posed point after any running turn and the focus and camera rotations. Its position replaces perspective or orthographic projection. The view's d4 still governs built-in spread of cell centres in perspective mode. Supply any stage d4 explicitly. Focus clipping, slice layers, camera3, zoom, aspect, pan and scissor still apply. Raw stereographic and Hopf layouts already place points and conflict with a vertex stage. A fragment alone works on the existing layouts.
- Prepared visibility and interaction, hide, dim and pick rules follow the product passes. A fragment replaces the sticker's base RGB (including a sticker override) before tint, outline, error hatch, preview, roles, locks, status marks and the output matrix. Vertex-only views keep the sticker colours. References use the frozen labels and poses without live styling. Preview panes keep their pose, turn, outline and no-pick rule. A frame containing the staged view retains its preview identity only if another view shows the uploaded preview. A before pane shows the adopted state and cannot establish that identity.
- Before rasterizing this pane, compute evaluates each vertex once into the shared C9 buffer. The bound clips to the pane, aligns to target quads and counts both colour and ID when pickable. Opposite predicates select the user or built-in draws. Both passes share the decision. The next staged submission waits for the previous decision to enforce quarantine, then reuses the constants, readback and ID buffers. A pick reads one texel on the producer queue. A request for replaced staged IDs returns `SA2_E_UNAVAILABLE`. Retained reports hold no GPU resources. Ordinary submissions keep their existing passes.
- Query `sa2_view_stage_report` by retained frame ID after production. A stopped report names the handles even after release. An overrun or device loss quarantines the digests in this context across release, recompile and unload. Device recovery reports built-in fallback until the host detaches or replaces the binding. If the frame's optional GPU resources cannot be prepared, the pane draws the built-in picture and reports `SA2_VIEW_STAGE_UNAVAILABLE` for that frame. No operation or overdraw limit is advertised before the combined hardware gate.

`check_core.py --view-stages DXC_DIR` runs the offline generator on both acceptance stages and two test modules. It uses only WARP, including an unseen native target for the owned-device recovery check. It measures the raster bound with the ID pass and times compilation of the 256-operation nested repeat. The equivalent projection uses the pose fixture's tolerance of at most 1% of covered pixels differing by more than two levels in a channel. Binary32 evaluation order and reconstructing the interpolated point from clip coordinates can change edge coverage and derivative shading. WARP timings give no hardware performance evidence.

The recovery check loses the device at three places: before a staged frame's submission, between its submission and its end, and after its end. After each one `sa2_recover` must work and leave no object of the lost device. For the middle place the test holds the submitted frame on the queue. `RemoveDevice` completes every fence of the device, the hold's too, so WARP then runs the frame on the lost device, and the test recovers when the frame has ended. A recovery while the frame still runs is not checked, and the test prints this. WARP (`d3d10warp.dll` 10.0.26100.10248) reads and writes memory that was released after the removal and ends the process with `0xC0000005`. A program with D3D12 alone faults in the same way when it releases a predicate buffer at that time.

## Build and CPU check

These need Windows, MSVC x64, the Windows SDK's `dxc` and the pinned `renderer-spike` CMake and Ninja. A worktree without `tools/.venv/renderer-spike` can set `M600_RENDERER_SPIKE_SCRIPTS` to another checkout's `Scripts` folder.

```bat
renderer\core\build.cmd [build-directory]
```

The default build directory is `work\build\renderer-core`. Build only under the repository's ignored `work/` folder: Application Control refuses fresh unsigned binaries in `%TEMP%`.

```sh
python renderer/core/check_core.py
```

This builds Release in a fresh `work/build/rc-<pid>` folder. It checks that no generated build file names `work/experiments` and requires all 44 checks in `sa2_selftest.exe --cpu` to pass, including ABI 12 reservation, lifetime and recovery checks. It then recomputes the DLL and the eight shader SHA-256 values in the identity and removes the folder. It starts no D3D12 device by default.

`tests/test_renderer_core.py` checks the provenance digests, the file list, the CMake sources and the ABI pins. It needs only the Python standard library and runs on Linux.

`python renderer/core/check_core.py --style --colours` also runs the WARP style and appearance checks. The colour check compares default frame bytes, class-local recolouring, the clear colour in frames and panes, tint mixing, picks and refusals.

```sh
python renderer/core/check_core.py --stages <folder with dxcompiler.dll and dxil.dll>
python renderer/core/check_core.py --view-stages <folder with dxcompiler.dll and dxil.dll>
```

This also copies the two DXC libraries beside the built DLL and runs `sa2_selftest.exe --warp --stages --debug`, C9 U5's user-stage check, on WARP only (the self-test refuses `--stages` with any other mode). At 640 x 360 it compiles hand-written fixture stages through DXC at run time, checks their compile records and a broken stage's refusal, draws W3 frames with the user chain, compares each frame's device U with the C++ bound over the dumped eval buffer, forces a stop with overdraw 0 and checks with pipeline statistics that the user draw ran no pixel shader and the built-in draw did, and checks the releases, the trace rule (traced frames draw with the chain) and that the report returns every chain frame once in order. It does not cover route B's surface, which needs a window.

`python renderer/core/check_core.py --poses` also runs `sa2_selftest.exe --warp --poses --debug`, C9's product pose check, on WARP only (the self-test refuses `--poses` with any other mode or with `--stages`). At 640 x 360 it loads W1 without VRAM residency, adopts engine images over the home labels with a two-pose table (a double rotation R off the lattice for even pieces, the identity for odd ones) and then with the identity table alone, and draws the even and the odd pieces through three activated sets under a camera Q. It checks that every frame covers at least 5% of the target, that the even pieces posed by R under Q match the unposed even pieces under Q R (at most 1% of the covered pixels differ by more than 2 in a channel), that the odd pieces at pose 0 draw the same under both tables, that posing moves at least 20% of the even pieces' pixels, and that a set with no visible slot draws only the clear colour. It does not cover the bridge or the shell.

`sa2_selftest.exe --warp --measure-stages <folder> --size WxH --frames N --traced M --out <file>.jsonl` (C9 U5c, WARP only) measures U for a generated stage pair (`c600-stage-hlsl` output with an `arrays.json` beside it): it loads W3 at that size, attaches the pair with an unlimited allowance, produces N untraced frames (the camera turns 0.002 rad per frame, one period is 3142 frames) and M traced frames with W3's turns, and writes one JSON line per frame with U. It is a measurement, never a check; the acceptance harness's README gives the overdraw it sized.

## GPU checks (owner runs)

The following checks require a D3D12 device.

- `python renderer/core/check_core.py --gpu` runs the self-test's WARP and hardware modes with the debug layer. These are ABI 2's ring, produce, verify, drain and device-loss checks, and its W1..W4 scene device, geometry and injected-W3 checks, now drawn through the pose-path shaders. They do not cover a W-J scene.
- The W3 re-acceptance of W1..W4 on the S-A2 Godot host, with the ABI 2 bars unchanged. Their output through the pose-path shaders has not been compared with ABI 2's on a GPU.
- W-J item 5 on the S-A2 Godot host:
  - S4, I_a and I_b runs (`sa2_scene_load_wj`, produce, `sa2_scene_write_run`) with the label and pose checks;
  - `sa2_scene_geometry_check` against `work/experiments/renderer-wj/ref_<menu>_*`;
  - `sa2_scene_lattice_check` on the `lattice-start` and `lattice-retained` controls;
  - the five injections, each of which must fail its check.

  The data directory comes from W-J's owner-run `work/experiments/renderer-wj/prepare_wj.py --out <dir>`.
- The ABI 4 GPU paths: the engine and preparation uploads, a product frame with its timestamp and pipeline-statistics queries, the ID pass and its readback, `sa2_resize`, and device loss during product work. The WARP checks cover the product draws and picks. The reference check also covers slot resize and forced removal.
- The ABI 5 route B paths: `sa2_create`, the surface calls in a real window, surface frames and their presentation, `sa2_presented` and a traced run's `presented.jsonl` against real frame statistics, `sa2_resize` of the swap chain, and `sa2_recover` after `sa2_remove_device`. They compile, but no self-test mode exercises them; route B's three owner-machine checks are still open.

The S-A2 host project under `work/experiments/renderer-sa2/project/` pins ABI 2 in `Native.cs`. A host that loads this DLL must expect ABI 12 and bind the new functions; the acceptance harness `renderer/acceptance/` pins ABI 11 and uses only ABI 1 to 3 calls.
