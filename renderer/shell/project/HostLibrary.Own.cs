using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>The solver's own 3D view and its stages (renderer/bridge/host/src/own_stage.rs, K2 step 5).</summary>
public sealed unsafe partial class HostLibrary
{
    /// <summary>The own view's number, for <see cref="SetPane"/>, its camera and its shape.</summary>
    public const ulong Own = 3;

    private static readonly IReadOnlyList<string> OwnExports = new string[]
        { "m6h_bind_stages", "m6h_open_own_view", "m6h_close_own_view", "m6h_own_stage_check", "m6h_own_stage_clear", "m6h_own_stage" };

    /// <summary>Hands the core's <see cref="CoreLibrary.StageSymbols"/> to the host, in their order.</summary>
    public int BindStages(IntPtr host, IntPtr[] functions)
    {
        fixed (IntPtr* p = functions)
            return ((delegate* unmanaged[Cdecl]<IntPtr, IntPtr*, nuint, int>)_exports["m6h_bind_stages"])(host, p, (nuint)(functions.Length * sizeof(IntPtr)));
    }

    public int OpenOwnView(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_open_own_view"])(host);
    public int CloseOwnView(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_close_own_view"])(host);

    /// <summary>Asks for the <c>.6cs</c> stage <paramref name="text"/> in the own view; it returns at once.</summary>
    public int CheckOwnStage(IntPtr host, string name, string text)
    {
        byte[] called = Encoding.UTF8.GetBytes(name), bytes = Encoding.UTF8.GetBytes(text);
        // An empty array gives a null pointer, which the host does not take: an empty text points at the name.
        fixed (byte* n = called, t = bytes.Length > 0 ? bytes : called)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)_exports["m6h_own_stage_check"])(host, n, (nuint)called.Length, t, (nuint)bytes.Length);
    }

    /// <summary>Takes the map (1) or the colour (2) out of the own view.</summary>
    public int ClearOwnStage(IntPtr host, uint kind) => ((delegate* unmanaged[Cdecl]<IntPtr, uint, int>)_exports["m6h_own_stage_clear"])(host, kind);

    /// <summary>How the own view stands; <see cref="Answer"/> gives the JSON that <see cref="Magic600.Chrome.OwnStageView.Parse"/> reads.</summary>
    public int OwnStage(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_own_stage"])(host);
}
