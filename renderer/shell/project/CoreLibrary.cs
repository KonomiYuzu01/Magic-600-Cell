using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace Magic600.Shell;

/// <summary>
/// The S-A2 core library (sa2_interop.dll) as the shell loads it. The shell is the only place that loads it: the
/// bridge crates load no library (CT-RPI-20), so the shell resolves the exports named in <see cref="Symbols"/> and
/// hands their addresses, in that order, to the bridge's function table (c600-render-ffi's CoreFunctions).
/// </summary>
public sealed class CoreLibrary : IDisposable
{
    /// <summary>The ABI this shell speaks; the core's sa2_abi_version must answer it.</summary>
    public const uint AbiVersion = 12;

    /// <summary>
    /// The exports of c600-render-ffi's SYMBOLS, in its order. tests/test_renderer_shell.py checks the two lists
    /// against each other.
    /// </summary>
    public static readonly IReadOnlyList<string> Symbols = new[]
    {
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
        // ADR-D02 B22 item 1: the chart channel.
        "sa2_charts_set",
        "sa2_status_style_set",
        "sa2_status_drawn",
        // ABI 11: a view's pan.
        "sa2_view_pan_set",
    };

    // ABI 12 extension in c600-render-ffi's REFERENCE_SYMBOLS order. The host creation table keeps its size.
    public static readonly IReadOnlyList<string> ReferenceSymbols = new[]
    {
        "sa2_reference_create",
        "sa2_reference_prepare",
        "sa2_reference_retire",
        "sa2_frame_submit_references",
        "sa2_frame_reference",
        "sa2_pick_poll_reference",
        "sa2_reference_render",
        "sa2_reference_read",
        "sa2_reference_stop",
    };

    // ABI 12's stage calls in c600-render-ffi's STAGE_SYMBOLS order: a table of its own, handed over once.
    public static readonly IReadOnlyList<string> StageSymbols = new[]
    {
        "sa2_stage_compile_begin",
        "sa2_stage_compile_poll",
        "sa2_stage_release",
        "sa2_view_stages_set",
        "sa2_view_stage_report",
    };

    /// <summary>
    /// The calls the shell makes itself on route B, accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks: it reads Godot's adapter LUID
    /// (sa2_adapter_luid, added to ABI 5 without a version change), creates the context on the core's own device, loads the scene, attaches, moves and resizes the surface beneath its window, drains, and
    /// takes everything down again. They are not in the bridge's table. tests/test_renderer_shell.py checks that the
    /// header declares each one.
    /// </summary>
    public static readonly IReadOnlyList<string> ShellCalls = new[]
    {
        "sa2_adapter_luid",
        "sa2_create",
        "sa2_scene_load",
        "sa2_surface_attach",
        "sa2_surface_move",
        "sa2_resize",
        "sa2_drain",
        "sa2_surface_detach",
        "sa2_scene_unload",
        "sa2_detach",
    };

    /// <summary>
    /// C9's diagnostic call, added to ABI 5 without a version change: the surface's swap-chain address, which the event
    /// log records for the PresentMon cross-check. It is optional, since an ABI 5 core built before it lacks it.
    /// </summary>
    public const string SwapChainCall = "sa2_surface_swap_chain";

    private IntPtr _handle;

    private CoreLibrary(IntPtr handle, IntPtr[] functions, IntPtr[] shellFunctions, IntPtr swapChain)
    {
        _handle = handle;
        Functions = functions;
        ReferenceFunctions = Resolve(handle, ReferenceSymbols);
        ShellFunctions = shellFunctions;
        SwapChainFunction = swapChain;
    }

    /// <summary>The export addresses in <see cref="Symbols"/> order.</summary>
    public IReadOnlyList<IntPtr> Functions { get; }

    public IReadOnlyList<IntPtr> ReferenceFunctions { get; }

    /// <summary>The export addresses in <see cref="ShellCalls"/> order.</summary>
    public IReadOnlyList<IntPtr> ShellFunctions { get; }

    /// <summary>The address of <see cref="SwapChainCall"/>, or zero when the core lacks it.</summary>
    public IntPtr SwapChainFunction { get; }

    /// <summary>
    /// Loads the core from an absolute path, resolves every export and checks the ABI version. A missing export or
    /// another ABI version unloads the library and throws, so a shell never runs over a partial table.
    /// </summary>
    public static unsafe CoreLibrary Load(string path)
    {
        if (!System.IO.Path.IsPathFullyQualified(path))
        {
            throw new ArgumentException("the core library needs an absolute path", nameof(path));
        }
        var handle = NativeLibrary.Load(path);
        try
        {
            var functions = Resolve(handle, Symbols);
            var version = ((delegate* unmanaged[Cdecl]<uint>)functions[0])();
            if (version != AbiVersion)
            {
                throw new NotSupportedException($"the core speaks ABI {version}, the shell ABI {AbiVersion}");
            }
            NativeLibrary.TryGetExport(handle, SwapChainCall, out var swapChain);
            return new CoreLibrary(handle, functions, Resolve(handle, ShellCalls), swapChain);
        }
        catch
        {
            NativeLibrary.Free(handle);
            throw;
        }
    }

    private static IntPtr[] Resolve(IntPtr handle, IReadOnlyList<string> names)
    {
        var functions = new IntPtr[names.Count];
        for (var i = 0; i < names.Count; i++)
        {
            if (!NativeLibrary.TryGetExport(handle, names[i], out functions[i]))
            {
                throw new EntryPointNotFoundException($"the core does not export {names[i]}");
            }
        }
        return functions;
    }

    public void Dispose()
    {
        if (_handle != IntPtr.Zero)
        {
            NativeLibrary.Free(_handle);
            _handle = IntPtr.Zero;
        }
    }
}
