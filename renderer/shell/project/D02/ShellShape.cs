using System;
using System.IO;
using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// The view's shape behind M600_D02=1 (ADR-D02, host version 9 over the core's ABI 6): the owner's opening values
/// (26 Nov 2026: "the stickers must be smaller") from Look Lab's opening file, tools/looklab/data/opening.json, staged
/// as look/opening.json. Look Lab's gap is one minus the core's cell shrink; its sticker shrink is the core's. The
/// values live in that file, never in this code, so they stay tunable. Without M600_D02=1 nothing is called and every
/// frame keeps the core's default shape, byte for byte.
/// </summary>
public static class ShellShape
{
    /// <summary>The core's d4 (ABI 5's constant): the opening file has no d4, so the view keeps it.</summary>
    public const float D4 = 1.18f;

    /// <summary>
    /// The core's zoom for the chain projection (ABI 5's constant). The Hopf rings take their zoom from the
    /// opening file's field of view. The ring sheet fits the current pane.
    /// </summary>
    public const float Zoom = 1.15f;

    /// <summary>The opening file: under M600_D02_DATA when it holds one, else the build's staged copy.</summary>
    public static string OpeningPath()
    {
        if (System.Environment.GetEnvironmentVariable("M600_D02_DATA") is { Length: > 0 } data)
        {
            var root = data.EndsWith("samples", StringComparison.Ordinal) ? Path.GetDirectoryName(data)! : data;
            var file = Path.Combine(root, "opening.json");
            if (File.Exists(file))
            {
                return file;
            }
        }
        return ProjectSettings.GlobalizePath("res://look/opening.json");
    }

    /// <summary>The four floats the host takes (cell shrink, sticker shrink, d4, zoom) from an opening file.</summary>
    public static float[] Read(string path)
    {
        using var document = JsonDocument.Parse(File.ReadAllText(path));
        var root = document.RootElement;
        if (root.GetProperty("format").GetString() != "magic600-look-opening")
        {
            throw new InvalidDataException($"{path} is not a Look Lab opening file");
        }
        var values = root.GetProperty("params");
        var gap = values.GetProperty("gap").GetSingle();
        var sticker = values.GetProperty("stickerShrink").GetSingle();
        var zoom = Zoom;
        if (values.TryGetProperty("projection", out var projection)
            && ShellHopf.Opens(ShellHopf.KindOf(projection.GetString())) && values.TryGetProperty("fieldOfView", out var fov))
        {
            zoom = (float)(1 / Math.Tan(fov.GetDouble() / 2));
        }
        return new[] { 1.0f - gap, sticker, D4, zoom };
    }

    /// <summary>
    /// Sets the host's view to the opening shape when D02 is on; answers <see cref="HostLibrary.Ok"/> without a call
    /// when it is off. A value out of the core's range answers the host's refusal.
    /// </summary>
    public static int Apply(HostLibrary library, IntPtr host) =>
        ShellJumble.On ? Set(library, host, HostLibrary.View, Read(OpeningPath())) : HostLibrary.Ok;

    // Each view's opening shape, the one the wheel zoom scales, and the zoom last sent to the core.
    private static readonly System.Collections.Generic.Dictionary<ulong, float[]> Openings = new();
    private static readonly System.Collections.Generic.Dictionary<ulong, float[]> Sent = new();
    private static double? _sheetAspect;

    /// <summary>
    /// Sets a view's opening shape and remembers it as the shape the wheel zoom scales (Local's shape goes through
    /// here too, so its zoom scales Local's own). Answers the host's code.
    /// </summary>
    public static int Set(HostLibrary library, IntPtr host, ulong view, float[] shape)
    {
        var opening = (float[])shape.Clone();
        if (view == HostLibrary.View && _sheetAspect is double aspect)
            shape = new[] { shape[0], shape[1], shape[2], (float)JumbleViews.RingSheetFit(aspect) };
        var code = library.SetViewShape(host, view, shape);
        if (code == HostLibrary.Ok)
        {
            // The owner's pan (1 December 2026) returns to zero when the view's opening is restored: a new opening shape.
            if (!Openings.TryGetValue(view, out var was) || !System.Linq.Enumerable.SequenceEqual(was, opening))
            {
                ShellJumble.Pan.Reset(view);
            }
            Openings[view] = opening;
            Sent[view] = shape;
        }
        return code;
    }

    /// <summary>
    /// SA2_SHAPE_ZOOM_MAX of renderer/core/include/sa2_interop.h: the core refuses a larger zoom. Local's opening zoom
    /// (about 4.5) times <see cref="ShellZoom.MaxFactor"/> (16, the owner's item of 1 December 2026) would pass it, so
    /// the zoom sent stops here.
    /// </summary>
    public const float CoreZoomMax = 64f;

    /// <summary>
    /// Sends a view's opening shape with its zoom scaled by the wheel's factor (<see cref="ShellZoom"/>), at most the
    /// core's <see cref="CoreZoomMax"/>; a view with no opening shape keeps the core's and answers
    /// <see cref="HostLibrary.Ok"/> without a call.
    /// </summary>
    public static int ApplyZoom(HostLibrary library, IntPtr host, ulong view, double factor)
    {
        if (!Openings.TryGetValue(view, out var opening))
        {
            return HostLibrary.Ok;
        }
        var shape = (float[])opening.Clone();
        var zoom = JumbleViews.OpeningZoom(opening[3], view == HostLibrary.View ? _sheetAspect : null);
        shape[3] = (float)Math.Min(zoom * factor, CoreZoomMax);
        var code = library.SetViewShape(host, view, shape);
        if (code == HostLibrary.Ok)
        {
            Sent[view] = shape;
        }
        return code;
    }

    /// <summary>
    /// ADR-D03 C23: the largest wheel factor the core's limit allows a view, which is <see cref="CoreZoomMax"/> over the
    /// view's opening zoom, or null before the view has an opening shape. <see cref="ApplyZoom"/> sends no more.
    /// </summary>
    public static double? ZoomLimit(ulong view) =>
        Openings.TryGetValue(view, out var opening) && JumbleViews.OpeningZoom(opening[3], view == HostLibrary.View ? _sheetAspect : null) is var zoom && zoom > 0
            ? CoreZoomMax / zoom : null;

    /// <summary>The zoom last sent to the core for a view, or null before any.</summary>
    public static float? SentZoom(ulong view) => Sent.TryGetValue(view, out var shape) ? shape[3] : null;

    /// <summary>The shape last sent to the core for a view, or null before any.</summary>
    public static float[]? SentShape(ulong view) => Sent.TryGetValue(view, out var shape) ? shape : null;

    /// <summary>That shape for a view that draws the same solve in the projection chain: the ring sheet's zoom fits the sheet and says
    /// nothing about the chain, so the chain's opening zoom takes its place, with the same wheel factor.</summary>
    public static float[]? ChainShape(ulong view)
    {
        if (view != HostLibrary.View || _sheetAspect is null || SentShape(view) is not { } sent || !Openings.TryGetValue(view, out var opening))
            return SentShape(view);
        return new[] { sent[0], sent[1], sent[2], (float)Math.Min(JumbleViews.ChainZoom(sent[3], opening[3], _sheetAspect), CoreZoomMax) };
    }

    public static (float Cell, float Sticker)? SentShrinks(ulong view) =>
        Sent.TryGetValue(view, out var shape) ? (shape[0], shape[1]) : null;

    public static double? SheetAspect => _sheetAspect;

    public static int RefitGlobal(HostLibrary library, IntPtr host, double aspect, double factor)
    {
        double? sheet = ShellHopf.Drawn == ShellHopf.Sheet ? aspect : null;
        if (sheet == _sheetAspect) return HostLibrary.Ok;
        _sheetAspect = sheet;
        return ApplyZoom(library, host, HostLibrary.View, factor);
    }
}
