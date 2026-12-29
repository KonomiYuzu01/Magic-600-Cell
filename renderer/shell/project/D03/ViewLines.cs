using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// ADR-D03 C23 (ADR-D01.36, .45; D03-F-02): what each main view's line says of the shell's own gestures and of its
/// zoom. The gestures are the ones the shell takes in a view (the owner's bindings of 1 December 2026 in
/// <see cref="ShellCamera.Binding"/>, the pan of <see cref="ShellPan"/>, the wheel of <see cref="ShellZoom"/> and the
/// pick of <see cref="ShellPick"/>), in the order the row keeps them under its cap. The zoom is a set and an
/// effective value: the factor the wheel asked for, and the factor the core's limit allows the view.
/// </summary>
public static class ViewLines
{
    /// <summary>The pointer's gestures in a view with D02 on.</summary>
    public static readonly string[] Pointer = { "drag: turn view", "right drag: turn in 4D", "wheel: zoom", "Ctrl+drag: pan" };

    /// <summary>The pointer's gestures that need an open session: the pick and the context menu.</summary>
    public static readonly string[] WithSession = { "click: select", "right click: menu", "selection drag: reference" };

    /// <summary>The twist keys of a live session, which Global's line named before C23.</summary>
    public static readonly string[] TwistKeys = { "J K L: twist", "Shift: inverse" };

    /// <summary>Whether a session is open (Shell.cs sets it when the chrome is made; wiring only).</summary>
    internal static Func<bool>? Session { get; set; }

    /// <summary>A drawn view's gestures: the pointer's with D02 on, the session's with a session, then the keys.</summary>
    public static IReadOnlyList<ViewGesture> Gestures(bool pointer, bool session, bool keys) => ViewGestures.Of(
        (pointer ? Pointer : Array.Empty<string>()).Concat(pointer && session ? WithSession : Array.Empty<string>()).Concat(keys ? TwistKeys : Array.Empty<string>()));

    /// <summary>A view's zoom as the wheel asked for it and the largest factor the core's limit allows it.</summary>
    public static (double Asked, double? Limit) ZoomOf(ulong view) => ShellJumble.On ? (ShellJumble.Zoom.Target(view), ShellShape.ZoomLimit(view)) : (1, null);

    /// <summary>The words of a view's zoom, or null at its opening zoom.</summary>
    public static string? Zoom(ulong view) { var (asked, limit) = ZoomOf(view); return ViewValues.Zoom(asked, limit); }
}
