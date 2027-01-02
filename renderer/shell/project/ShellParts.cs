using System;
using System.Collections.Generic;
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
        (DockSide.Left, "library", "Shelf", "panel.library"),
        (DockSide.Left, "scripts", "Scripts", "panel.scripts"), (DockSide.Right, "inspector", "Inspector", "panel.inspector"),
        (DockSide.Right, "slot.1", "Script panel 1", "panel.slot1"), (DockSide.Right, "slot.2", "Script panel 2", "panel.slot2"),
        (DockSide.Right, "tune", "Tune", "panel.tune"),
        (DockSide.Bottom, "problems", "Problems", "panel.problems"), (DockSide.Bottom, "console", "Console", "panel.console"),
        (DockSide.Bottom, "tasks", "Tasks", "panel.tasks"),
    };
    public static readonly (string Id, string Title)[] Panes =
    {
        ("editor", "Editor"), ("preview", "Preview"), ("canvas", "Canvas"), ("scriptview", "Script view"), ("greybox", "Greybox"),
        ("map", "Orbit map"), ("record", "Record"),
    };
    // End of today's lists.

    /// <summary>Whether a place of these lists is in this window. The empty ones are the sample's alone, which fills them (Parts.Gone).</summary>
    public static bool Here(string place) => ShellChrome.SampleOn || !Parts.Gone.ContainsKey(place);

    /// <summary>A part that a package brings: its id, what makes its one control (null where this window has none), and the sign of its button.</summary>
    internal sealed record Brings(string Part, Func<ShellChrome, IPartControl?> Make, string? Glyph = null);
    private static readonly Brings[] Brought =
    {
        // The time line first: it makes the tree of the solve, whose open goal the part that commits names.
        new(Parts.Timeline, chrome => ShellAdapters.History.Line(chrome.Frame, chrome.Registry), "panel.history"), new(Parts.History, chrome => ShellAdapters.History.List(chrome.Frame, chrome.Registry), "panel.history"),
        new(Parts.Rail, chrome => ShellAdapters.Rail.Rail(chrome.Frame, chrome.Registry), "glyph.orbit"), new(Parts.Map, chrome => ShellAdapters.Rail.Map, "layer.orbit"),
        new(Parts.Handover, chrome => ShellAdapters.Rail.HandOver, "mark.committed"),
        new(Parts.Piece, chrome => ShellAdapters.Piece.Pages(chrome.Frame), "palette.pin"), new(Parts.Locks, chrome => ShellAdapters.Piece.Locks(chrome.Frame), "lock"),
        new(Parts.Steps, chrome => ShellAdapters.Steps.Part(chrome.Frame, chrome.Registry), "command.bar"),
        new(Parts.Dial, chrome => ShellJumble.Dial(chrome.Frame, chrome.RunAsked), "glyph.turn"),
        new(Parts.Shelf, chrome => ShellAdapters.Macros.Shelf(chrome.Frame, chrome.Registry), "panel.library"), new(Parts.Source, chrome => ShellAdapters.Macros.Source(chrome.Frame), "glyph.macro"),
        new(Parts.Notebook, chrome => ShellAdapters.Notebook.Part(chrome.Frame)),
        new(Parts.Box, chrome => ShellAdapters.Box.Part(chrome.Frame), "workspace.reference"),
        new(Parts.Claim, chrome => ShellAdapters.Research.Part(chrome.Frame), "workspace.analyse"),
        new(Parts.Stops, chrome => ShellPreview.PartsOf(chrome.Frame)?.Stops), new(Parts.Commit, chrome => ShellPreview.PartsOf(chrome.Frame)?.Commit, PreviewWords.CommitRow),
        new(Parts.Further, chrome => ShellAdapters.Third.Part(chrome.Frame, chrome.Registry), "kind.read"),
        new(Parts.Settings, chrome => ShellAdapters.Settings.Part(chrome), "panel.appearance"),
    };

    /// <summary>The parts of the packages go into the frame, after everything that the shell hands over itself.</summary>
    public static void Bring(ShellChrome chrome)
    {
        chrome.Frame.Surfaces = ShellAdapters.Surfaces; chrome.Frame.TreeExiting += () => chrome.Frame.Surfaces = null;
        foreach (var one in Brought)
            Safe.Raise(() =>
            {
                if (one.Make(chrome) is { } part) chrome.Frame.Put(part, one.Glyph);
                else if (ShellJumble.Solving) Safe.Report($"the part {one.Part} was not made, and this window stands without it");
            });
        // P8.6: wire the live OrbitRail to JumbleHost for exact-lattice undefined and live ν band at N = 0.
        if (chrome.Jumble is { Samples: false } && ShellAdapters.Rail.LiveRail is OrbitRail liveRail) chrome.Jumble.Solving(null, liveRail);
        // The rooms have other plans while the Jumble puzzle is on.
        void Follow(JumbleState now) => chrome.Frame.Jumbling = now.Mode;
        ShellJumble.Feed.Changed += Follow; chrome.Frame.TreeExiting += () => ShellJumble.Feed.Changed -= Follow; Follow(ShellJumble.Feed.State);
        // The pace of the window, the plays of a style and the parts that come all hear of the solve here.
        // The program's own settings have brought it where they are kept, with what came before this start (OwnSettings.Parts).
        chrome.Frame.Needs ??= new Needs();
        // S7.12: `-- --play-times <file>` writes when each picture of a play was shown.
        Safe.Raise(() => { if (PlayTimes.Asked(OS.GetCmdlineUserArgs()) is { } file) chrome.Frame.CountPlays(file); });
        // S7.8: a moment has its scene while the switch of its occasion is on, and of the pieces and the blocks the first of the solve alone.
        var firsts = new Firsts();
        static bool Marks(string occasion) => D03.RowsA.Look is not { } look || !GodotObject.IsInstanceValid(look) || look.Look.Marks(occasion);
        chrome.Frame.Plays.Allows = of => Rewards.Occasion(of.Kind) is { } occasion && Marks(occasion) && firsts.Has(of);
        // Another solve begins a stream of its own, and what played in the one before it stands at its end.
        ShellAdapters.Lifecycle.Events.Begins(events =>
        {
            if (GodotObject.IsInstanceValid(chrome.Frame)) chrome.Frame.CutPlays();
            firsts = new Firsts();
            events.Happened += batch => { if (GodotObject.IsInstanceValid(chrome.Frame)) foreach (SolveEvent one in batch) { firsts.Hear(one, events.Facts); chrome.Frame.Happened(one); } };
        });
    }
}
