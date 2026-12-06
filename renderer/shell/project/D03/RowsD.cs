using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D03;

/// <summary>Track D's rows (dumps, documents and editor inputs).</summary>
/// <remarks>
/// D1 (D03-T-08): the text dumps of every surface. The screen's words are ScreenText's lines (item lists, trees, the
/// code editor and button tooltips added); this class adds the d03 object's "d" fields: the layout the frame shows
/// (the pressed workspace tab, focus mode and the maximised pair). A dump holds only what is on screen: never the
/// samples behind a slot, a defect list or source. Handles, Unavailable and Dump change no state.
/// </remarks>
public sealed class RowsD : IShellRows
{
    /// <summary>The frame a scripted run dumps (set by ShellJumble's D02Driver when it starts), or null.</summary>
    internal static ChromeFrame? Frame { get; set; }

    public bool Handles(string command, string? argument) => false;

    public string? Unavailable(string command, string? argument) => null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
    }

    public void Dump(IDictionary<string, object?> line)
    {
        if (Frame is not { } frame || !GodotObject.IsInstanceValid(frame))
        {
            return;
        }
        line["d"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
        {
            ["workspace"] = frame.Workspace,
            ["focus_mode"] = frame.Model.FocusMode,
            ["pair_maximised"] = frame.Model.PairMaximised,
        };
    }
}
