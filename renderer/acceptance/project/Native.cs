using System;
using System.Runtime.InteropServices;

[StructLayout(LayoutKind.Sequential)]
public struct Sa2DeviceInfo
{
    public uint struct_size;
    public int queue_type, queue_device_matches, adapter_matches_device;
    public int enhanced_barriers, debug_layer, max_feature_level;
    public uint node_count, vendor_id, device_id;
    public ulong umd_version;
}

[StructLayout(LayoutKind.Sequential)]
public struct Sa2Config
{
    public uint struct_size;
    public int queue_mode, barrier_api, state_before_write, state_after_write;
    public uint wait_timeout_ms;
    public int debug_callback;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2DebugCounts
{
    public uint struct_size, distinct_id_count;
    public ulong corruption, error, warning, info, message;
    public ulong mismatching_clear_value, mentioning_sa2;
    public fixed int Ids[16];
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2SceneConfig
{
    public uint struct_size, scene;
    public double turn_ms;
    public byte* inject;
    public uint flags, trace_ms;
}

// ABI 3 (renderer/core/include/sa2_interop.h): the W-J scene configuration, 48 bytes on x64.
[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2WjConfig
{
    public uint struct_size, flags;
    public byte* menu;
    public byte* data_utf8;
    public double turn_ms;
    public byte* inject;
    public uint trace_ms, reserved;
}

// ABI 5, user stages (C9 U5c: --sa2-stages): one sa2_stage_report row, 64 bytes on x64.
[StructLayout(LayoutKind.Sequential)]
public struct Sa2StageFrame
{
    public uint struct_size, stopped;
    public ulong frame, bound, allowance, vertex_stage, fragment_stage;
    public ulong user_pixel_invocations, builtin_pixel_invocations;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2EngineImage
{
    public uint struct_size, pose_count;
    public ulong revision;
    public uint* labels;
    public int* pose_index;
    public float* poses;
    public int* pose_lattice;
    public fixed byte digest[32];
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2FrameInput
{
    public uint struct_size, target, flags, reserved;
    public ulong device_epoch, surface, surface_generation, sequence, engine_revision, view, view_generation, publication_generation, camera;
    public uint viewport_width, viewport_height;
    public ulong visibility, interaction, resource_set, preview, preview_base;
    public fixed byte subjects_digest[32];
    public fixed byte preview_literal_digest[32];
    public fixed float camera_matrix[16];
}

[StructLayout(LayoutKind.Sequential)]
public struct Sa2FrameReport
{
    public uint struct_size;
    public int error;
    public uint fallback, reserved;
    public ulong frame_id, device_epoch, surface, surface_generation, sequence, engine_revision, view, view_generation, publication_generation, gpu_time_ns, view_vertex_evals;
}

[StructLayout(LayoutKind.Sequential)]
public struct Sa2PresentedRow
{
    public uint struct_size, previews;
    public ulong frame_id, device_epoch, surface, sequence, preview, display_qpc;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2Pane
{
    public ulong view, view_generation, resource_set;
    public int x, y;
    public uint width, height;
    public fixed float camera_matrix[16];
    public uint style, flags;
}

[StructLayout(LayoutKind.Sequential)]
public struct Sa2PaneRow
{
    public uint struct_size, pane;
    public ulong view, view_generation, vertex_evals;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2ReferenceRow
{
    public uint struct_size, pose_count;
    public ulong slot, revision;
    public fixed byte digest[32];
}

[StructLayout(LayoutKind.Sequential)]
public struct Sa2PickRow
{
    public uint struct_size;
    public int state;
    public uint stale, instance;
    public ulong frame_id, device_epoch, surface, surface_generation, view, view_generation, publication_generation, camera, visibility, interaction;
    public uint viewport_width, viewport_height, x, y;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct Sa2ViewStyle
{
    public uint struct_size, tint_mode, dim_mode;
    public float dim_amount, outline_width;
    public fixed float palette[64];
    public fixed float matrix[9];
    public uint slice_mode;
    public float slice_shrink, shell_min, shell_max;
    public fixed float ghost[4];
    public uint reserved;
}

public unsafe sealed class Native : IDisposable
{
    public const uint SA2_ABI_VERSION = 12;
    public const int SA2_OK = 0;
    public const int SA2_E_INVALID_ARGUMENT = 1;
    public const int SA2_E_WRONG_STATE = 2;
    public const int SA2_E_D3D12 = 3;
    public const int SA2_E_TIMEOUT = 4;
    public const int SA2_E_DEVICE_REMOVED = 5;
    public const int SA2_E_VERIFY = 6;
    public const int SA2_E_UNSUPPORTED = 7;
    public const int SA2_E_CHECK_FAILED = 8;
    public const int SA2_E_IO = 9;
    public const int SA2_E_UNAVAILABLE = 10;
    public const int SA2_E_REFERENCE_BUDGET = 11;
    public const int SA2_E_REFERENCE_LOST = 12;
    public const uint SA2_SCENE_NO_VRAM = 1;
    public const uint SA2_TARGET_SURFACE = 4294967295;
    public const uint SA2_SURFACE_SYNC_INTERVAL = 1;
    public const int SA2_QUEUE_SAME = 0;
    public const int SA2_QUEUE_OWN = 1;
    public const int SA2_BARRIERS_MATCH_GODOT = 0;
    public const int SA2_BARRIERS_LEGACY = 1;
    public const int SA2_BARRIERS_ENHANCED = 2;
    public const int SA2_STATE_COMMON = 0;
    public const int SA2_STATE_RENDER_TARGET = 1;
    public const int SA2_STATE_PIXEL_SHADER_RESOURCE = 2;
    public const int SA2_STATE_ALL_SHADER_RESOURCE = 3;
    public const int SA2_STATE_COPY_SOURCE = 4;
    public const uint SA2_STAGE_VERTEX = 1;
    public const uint SA2_STAGE_FRAGMENT = 2;
    public const uint SA2_STAGE_RECORD_BYTES = 65536;
    public const uint SA2_STAGE_HLSL_MAX_BYTES = 1048576;
    public const int DeviceInfoSize = 48;
    public const int ConfigSize = 28;
    public const int DebugCountsSize = 128;
    public const int SceneConfigSize = 32;
    public const int WjConfigSize = 48;
    public const int EngineImageSize = 80;
    public const int ViewStyleSize = 348;
    public const int FrameInputSize = 264;
    public const int FrameReportSize = 104;
    public const int PresentedRowSize = 56;
    public const int PaneSize = 112;
    public const int PaneRowSize = 32;
    public const int ReferenceRowSize = 56;
    public const int PickRowSize = 112;
    public const int StageFrameSize = 64;

    public readonly delegate* unmanaged[Cdecl]<uint> sa2_abi_version;
    public readonly delegate* unmanaged[Cdecl]<nint, byte*, uint, int> sa2_last_error;
    public readonly delegate* unmanaged[Cdecl]<ulong, ulong, ulong, Sa2DeviceInfo*, int> sa2_probe;
    public readonly delegate* unmanaged[Cdecl]<ulong, ulong, Sa2Config*, nint*, int> sa2_attach;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, uint, int, ulong*, int> sa2_create_texture;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, uint*, int> sa2_release_texture;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, ulong, uint, uint, int, int> sa2_register_slot;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, int> sa2_unregister_slot;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int> sa2_signal_godot_free;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, ulong, uint, uint, int> sa2_produce;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int> sa2_godot_wait_ready;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, ulong, int> sa2_mark_shown;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, uint, uint, ulong*, int> sa2_verify_slot;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, int> sa2_drain;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2DebugCounts*, int> sa2_debug_counts;
    public readonly delegate* unmanaged[Cdecl]<nint, byte*, uint, int> sa2_debug_messages;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_remove_device;
    public readonly delegate* unmanaged[Cdecl]<nint, int*, int> sa2_device_removed_reason;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_detach;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2SceneConfig*, int> sa2_scene_load;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, ulong, int> sa2_scene_produce;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_scene_trace_begin;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_scene_trace_end;
    public readonly delegate* unmanaged[Cdecl]<nint, byte*, int> sa2_scene_write_run;
    public readonly delegate* unmanaged[Cdecl]<nint, byte*, int> sa2_scene_geometry_check;
    public readonly delegate* unmanaged[Cdecl]<byte*, uint, int> sa2_identity;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_scene_unload;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2WjConfig*, int> sa2_scene_load_wj;
    public readonly delegate* unmanaged[Cdecl]<nint, byte*, int> sa2_scene_lattice_check;
    // ABI 5, route B (C9 U4: --sa2-route surface).
    public readonly delegate* unmanaged[Cdecl]<ulong, Sa2Config*, nint*, int> sa2_create;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int, int, uint, uint, int> sa2_surface_attach;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong*, int> sa2_surface_swap_chain;
    public readonly delegate* unmanaged[Cdecl]<nint, int> sa2_surface_detach;
    // ABI 5, user stages (C9 U5c: --sa2-stages).
    public readonly delegate* unmanaged[Cdecl]<nint, uint, byte*, uint, ulong*, byte*, uint, uint*, int> sa2_stage_compile;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, ulong, uint, uint*, uint, uint*, uint, int> sa2_scene_stages;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2StageFrame*, int> sa2_stage_report;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int> sa2_stage_release;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2EngineImage*, ulong*, int> sa2_engine_adopt;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, byte*, uint, int> sa2_style_set;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, Sa2ViewStyle*, int> sa2_view_style_set;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, float*, float*, float, byte*, float, int> sa2_transform_set;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2FrameInput*, Sa2Pane*, uint, ulong*, int> sa2_frame_submit_panes;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2FrameReport*, uint, uint*, int> sa2_frame_reports;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2PresentedRow*, uint, uint*, int> sa2_presented;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, Sa2PaneRow*, uint, uint*, int> sa2_frame_panes;
    public readonly delegate* unmanaged[Cdecl]<nint, uint, ulong*, int> sa2_reference_create;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, Sa2EngineImage*, int> sa2_reference_prepare;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int> sa2_reference_retire;
    public readonly delegate* unmanaged[Cdecl]<nint, Sa2FrameInput*, Sa2Pane*, ulong*, uint, ulong*, int> sa2_frame_submit_references;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, uint, Sa2ReferenceRow*, int> sa2_frame_reference;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, Sa2PickRow*, Sa2ReferenceRow*, int> sa2_pick_poll_reference;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, float*, uint, uint, ulong*, int> sa2_reference_render;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, byte*, uint, int> sa2_reference_read;
    public readonly delegate* unmanaged[Cdecl]<nint, ulong, int> sa2_reference_stop;
    // C9 U4, added without an ABI change: the adapter's LUID through QueryInterface and IDXGIAdapter::GetDesc.
    public readonly delegate* unmanaged[Cdecl]<ulong, ulong*, int> sa2_adapter_luid;
    private readonly nint _library;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern uint GetModuleFileNameW(nint module, char* path, uint size);

    public string ModulePath
    {
        get
        {
            const int capacity = 32768;
            char* path = stackalloc char[capacity];
            uint length = GetModuleFileNameW(_library, path, capacity);
            if (length == 0 || length >= capacity)
                throw new InvalidOperationException("framework-modules");
            return new string(path, 0, (int)length);
        }
    }

    public Native(string absolutePath)
    {
        if (sizeof(Sa2DeviceInfo) != DeviceInfoSize || sizeof(Sa2Config) != ConfigSize
            || sizeof(Sa2DebugCounts) != DebugCountsSize || sizeof(Sa2SceneConfig) != SceneConfigSize
            || sizeof(Sa2WjConfig) != WjConfigSize || sizeof(Sa2StageFrame) != StageFrameSize
            || sizeof(Sa2EngineImage) != EngineImageSize
            || sizeof(Sa2ViewStyle) != ViewStyleSize
            || sizeof(Sa2FrameInput) != FrameInputSize
            || sizeof(Sa2FrameReport) != FrameReportSize
            || sizeof(Sa2PresentedRow) != PresentedRowSize
            || sizeof(Sa2Pane) != PaneSize
            || sizeof(Sa2PaneRow) != PaneRowSize
            || sizeof(Sa2ReferenceRow) != ReferenceRowSize
            || sizeof(Sa2PickRow) != PickRowSize)
            throw new InvalidOperationException("ABI struct size mismatch");
        _library = NativeLibrary.Load(absolutePath);
        try
        {
            sa2_abi_version = (delegate* unmanaged[Cdecl]<uint>)Export("sa2_abi_version");
            if (sa2_abi_version() != SA2_ABI_VERSION)
                throw new InvalidOperationException("ABI version mismatch");
            sa2_last_error = (delegate* unmanaged[Cdecl]<nint, byte*, uint, int>)Export("sa2_last_error");
            sa2_probe = (delegate* unmanaged[Cdecl]<ulong, ulong, ulong, Sa2DeviceInfo*, int>)Export("sa2_probe");
            sa2_attach = (delegate* unmanaged[Cdecl]<ulong, ulong, Sa2Config*, nint*, int>)Export("sa2_attach");
            sa2_create_texture = (delegate* unmanaged[Cdecl]<nint, uint, uint, int, ulong*, int>)Export("sa2_create_texture");
            sa2_release_texture = (delegate* unmanaged[Cdecl]<nint, ulong, uint*, int>)Export("sa2_release_texture");
            sa2_register_slot = (delegate* unmanaged[Cdecl]<nint, uint, ulong, uint, uint, int, int>)Export("sa2_register_slot");
            sa2_unregister_slot = (delegate* unmanaged[Cdecl]<nint, uint, int>)Export("sa2_unregister_slot");
            sa2_signal_godot_free = (delegate* unmanaged[Cdecl]<nint, ulong, int>)Export("sa2_signal_godot_free");
            sa2_produce = (delegate* unmanaged[Cdecl]<nint, uint, ulong, uint, uint, int>)Export("sa2_produce");
            sa2_godot_wait_ready = (delegate* unmanaged[Cdecl]<nint, ulong, int>)Export("sa2_godot_wait_ready");
            sa2_mark_shown = (delegate* unmanaged[Cdecl]<nint, uint, ulong, int>)Export("sa2_mark_shown");
            sa2_verify_slot = (delegate* unmanaged[Cdecl]<nint, uint, uint, uint, ulong*, int>)Export("sa2_verify_slot");
            sa2_drain = (delegate* unmanaged[Cdecl]<nint, uint, int>)Export("sa2_drain");
            sa2_debug_counts = (delegate* unmanaged[Cdecl]<nint, Sa2DebugCounts*, int>)Export("sa2_debug_counts");
            sa2_debug_messages = (delegate* unmanaged[Cdecl]<nint, byte*, uint, int>)Export("sa2_debug_messages");
            sa2_remove_device = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_remove_device");
            sa2_device_removed_reason = (delegate* unmanaged[Cdecl]<nint, int*, int>)Export("sa2_device_removed_reason");
            sa2_detach = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_detach");
            sa2_scene_load = (delegate* unmanaged[Cdecl]<nint, Sa2SceneConfig*, int>)Export("sa2_scene_load");
            sa2_scene_produce = (delegate* unmanaged[Cdecl]<nint, uint, ulong, int>)Export("sa2_scene_produce");
            sa2_scene_trace_begin = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_scene_trace_begin");
            sa2_scene_trace_end = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_scene_trace_end");
            sa2_scene_write_run = (delegate* unmanaged[Cdecl]<nint, byte*, int>)Export("sa2_scene_write_run");
            sa2_scene_geometry_check = (delegate* unmanaged[Cdecl]<nint, byte*, int>)Export("sa2_scene_geometry_check");
            sa2_identity = (delegate* unmanaged[Cdecl]<byte*, uint, int>)Export("sa2_identity");
            sa2_scene_unload = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_scene_unload");
            sa2_scene_load_wj = (delegate* unmanaged[Cdecl]<nint, Sa2WjConfig*, int>)Export("sa2_scene_load_wj");
            sa2_scene_lattice_check = (delegate* unmanaged[Cdecl]<nint, byte*, int>)Export("sa2_scene_lattice_check");
            sa2_create = (delegate* unmanaged[Cdecl]<ulong, Sa2Config*, nint*, int>)Export("sa2_create");
            sa2_surface_attach = (delegate* unmanaged[Cdecl]<nint, ulong, int, int, uint, uint, int>)Export("sa2_surface_attach");
            sa2_surface_swap_chain = (delegate* unmanaged[Cdecl]<nint, ulong*, int>)Export("sa2_surface_swap_chain");
            sa2_surface_detach = (delegate* unmanaged[Cdecl]<nint, int>)Export("sa2_surface_detach");
            sa2_stage_compile = (delegate* unmanaged[Cdecl]<nint, uint, byte*, uint, ulong*, byte*, uint, uint*, int>)Export("sa2_stage_compile");
            sa2_scene_stages = (delegate* unmanaged[Cdecl]<nint, ulong, ulong, uint, uint*, uint, uint*, uint, int>)Export("sa2_scene_stages");
            sa2_stage_report = (delegate* unmanaged[Cdecl]<nint, Sa2StageFrame*, int>)Export("sa2_stage_report");
            sa2_stage_release = (delegate* unmanaged[Cdecl]<nint, ulong, int>)Export("sa2_stage_release");
            sa2_engine_adopt = (delegate* unmanaged[Cdecl]<nint, Sa2EngineImage*, ulong*, int>)Export("sa2_engine_adopt");
            sa2_style_set = (delegate* unmanaged[Cdecl]<nint, ulong, byte*, uint, int>)Export("sa2_style_set");
            sa2_view_style_set = (delegate* unmanaged[Cdecl]<nint, uint, Sa2ViewStyle*, int>)Export("sa2_view_style_set");
            sa2_transform_set = (delegate* unmanaged[Cdecl]<nint, ulong, float*, float*, float, byte*, float, int>)Export("sa2_transform_set");
            sa2_frame_submit_panes = (delegate* unmanaged[Cdecl]<nint, Sa2FrameInput*, Sa2Pane*, uint, ulong*, int>)Export("sa2_frame_submit_panes");
            sa2_frame_reports = (delegate* unmanaged[Cdecl]<nint, Sa2FrameReport*, uint, uint*, int>)Export("sa2_frame_reports");
            sa2_presented = (delegate* unmanaged[Cdecl]<nint, Sa2PresentedRow*, uint, uint*, int>)Export("sa2_presented");
            sa2_frame_panes = (delegate* unmanaged[Cdecl]<nint, ulong, Sa2PaneRow*, uint, uint*, int>)Export("sa2_frame_panes");
            sa2_reference_create = (delegate* unmanaged[Cdecl]<nint, uint, ulong*, int>)Export("sa2_reference_create");
            sa2_reference_prepare = (delegate* unmanaged[Cdecl]<nint, ulong, Sa2EngineImage*, int>)Export("sa2_reference_prepare");
            sa2_reference_retire = (delegate* unmanaged[Cdecl]<nint, ulong, int>)Export("sa2_reference_retire");
            sa2_frame_submit_references = (delegate* unmanaged[Cdecl]<nint, Sa2FrameInput*, Sa2Pane*, ulong*, uint, ulong*, int>)Export("sa2_frame_submit_references");
            sa2_frame_reference = (delegate* unmanaged[Cdecl]<nint, ulong, uint, Sa2ReferenceRow*, int>)Export("sa2_frame_reference");
            sa2_pick_poll_reference = (delegate* unmanaged[Cdecl]<nint, ulong, Sa2PickRow*, Sa2ReferenceRow*, int>)Export("sa2_pick_poll_reference");
            sa2_reference_render = (delegate* unmanaged[Cdecl]<nint, ulong, float*, uint, uint, ulong*, int>)Export("sa2_reference_render");
            sa2_reference_read = (delegate* unmanaged[Cdecl]<nint, ulong, byte*, uint, int>)Export("sa2_reference_read");
            sa2_reference_stop = (delegate* unmanaged[Cdecl]<nint, ulong, int>)Export("sa2_reference_stop");
            sa2_adapter_luid = (delegate* unmanaged[Cdecl]<ulong, ulong*, int>)Export("sa2_adapter_luid");
        }
        catch { NativeLibrary.Free(_library); throw; }
    }

    private nint Export(string name) => NativeLibrary.GetExport(_library, name);

    // C9 U4: the LUID of the adapter Godot renders on, from Godot's IDXGIAdapter (its PhysicalDevice driver resource).
    // The core reads it through QueryInterface and IDXGIAdapter::GetDesc (sa2_adapter_luid), so this host never indexes
    // the adapter's vtable or DXGI_ADAPTER_DESC itself. sa2_create opens that adapter, so route B draws on Godot's GPU
    // even where DXGI lists another hardware adapter first. The value is never recorded.
    public ulong AdapterLuid(ulong adapter)
    {
        if (adapter == 0) throw new InvalidOperationException("adapter-unavailable");
        ulong luid = 0;
        if (sa2_adapter_luid(adapter, &luid) != SA2_OK) throw new InvalidOperationException("adapter-description");
        if (luid == 0) throw new InvalidOperationException("adapter-luid");
        return luid;
    }
    public void Dispose() => NativeLibrary.Free(_library);
}
