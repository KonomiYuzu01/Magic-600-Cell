using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell;

/// <summary>
/// The window's parts as the shell hands them to its frame (K0, step 4). A panel or a pane of today is a part by its name (Parts.OfStored). A
/// package that builds a part adds its line to <see cref="Brought"/>, and nothing else of the frame or the shell changes: the part takes the
/// place of the panel that stood for it, or stands in the seat that the table of parts gives it.
/// </summary>
internal static class ShellParts
{
    // The docks follow the layouts of workspaces.json: Solve opens Library on the left and History on the right, so
    // each panel sits on the side its layouts name (a dock whose side lacks the named panel stays shut).
    public static readonly (DockSide Side, string Id, string Title, string Glyph)[] Panels =
    {
        (DockSide.Left, "library", "Library", "panel.library"),
        (DockSide.Left, "scripts", "Scripts", "panel.scripts"), (DockSide.Right, "inspector", "Inspector", "panel.inspector"),
        (DockSide.Right, "slot.1", "Script panel 1", "panel.slot1"), (DockSide.Right, "slot.2", "Script panel 2", "panel.slot2"),
        (DockSide.Right, "tune", "Tune", "panel.tune"),
        (DockSide.Bottom, "problems", "Problems", "panel.problems"), (DockSide.Bottom, "console", "Console", "panel.console"),
        (DockSide.Bottom, "tasks", "Tasks", "panel.tasks"),
    };
    public static readonly (string Id, string Title)[] Panes =
    {
        ("editor", "Editor"), ("preview", "Preview"), ("canvas", "Canvas"), ("scriptview", "Script view"), ("greybox", "Greybox"),
        ("orbits", "Orbits"), ("record", "Record"),
    };
    // End of today's lists.

    /// <summary>A part that a package brings: its id, what makes its one control (null where this window has none), and the sign of its button.</summary>
    internal sealed record Brings(string Part, Func<ShellChrome, IPartControl?> Make, string? Glyph = null);
    private static readonly Brings[] Brought =
    {
    };

    /// <summary>The parts of the packages go into the frame, after everything that the shell hands over itself.</summary>
    public static void Bring(ShellChrome chrome)
    {
        foreach (var one in Brought) Safe.Raise(() => { if (one.Make(chrome) is { } part) chrome.Frame.Put(part, one.Glyph); });
        // The rooms have other plans while the Jumble puzzle is on.
        void Follow(JumbleState now) => chrome.Frame.Jumbling = now.Mode;
        ShellJumble.Feed.Changed += Follow; chrome.Frame.TreeExiting += () => ShellJumble.Feed.Changed -= Follow; Follow(ShellJumble.Feed.State);
    }

    /// <summary>The floor plans of a style from its folder in the design data, over those of `plain`, or null for a style that has none.</summary>
    public static Func<IPartStyle, PlanSet?> PlansFrom(string design)
    {
        var read = new Dictionary<string, PlanSet?>(StringComparer.Ordinal);
        PlanSet? Read(string style, PlanSet? behind)
        {
            if (read.TryGetValue(style, out var had)) return had;
            string file = Path.Combine(design, "styles", style, "plans.json");
            PlanSet? set = null;
            if (File.Exists(file)) try { set = PlanSet.Load(file, behind); } catch (Exception error) when (error is FormatException or IOException or System.Text.Json.JsonException) { Safe.Report($"the plans of the style {style} cannot be read: {error.Message}"); }
            foreach (string fault in set?.Faults ?? Array.Empty<string>()) Safe.Report($"the style {style}: {fault}");
            return read[style] = set;
        }
        return style => Read(style.Name, Read(PlainStyle.Id, null));
    }
}
