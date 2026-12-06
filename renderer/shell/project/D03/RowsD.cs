using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json.Nodes;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D03;

/// <summary>Track D's rows (dumps, documents and editor inputs).</summary>
/// <remarks>
/// D1 (D03-T-08): the text dumps of every surface. The screen's words are ScreenText's lines (item lists, trees, the
/// code editor and button tooltips added); this class adds the d03 object's "d" fields: the layout the frame shows
/// (the pressed workspace tab, focus mode and the maximised pair), and (CS M6, section 0.3) d03.d.status: each status
/// pattern on screen with its role, its shape word and its views (WithStatus). A dump holds only what is on screen: never the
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

    /// <summary>
    /// CS M6: one finished dump line with d03.d.status added: the status patterns that the line's own status_patterns
    /// object reports drawn (ScreenWords.Statuses), each as {role, shape, views}; an empty list when none is on screen
    /// or the line has no such object. A line without d03.d (no frame handed over) is returned as it is. Reads only.
    /// </summary>
    internal static byte[] WithStatus(byte[] line)
    {
        if (JsonNode.Parse(line) is not JsonObject root || root["d03"]?["d"] is not JsonObject d) return line;
        d["status"] = new JsonArray(ScreenWords.Statuses(root["status_patterns"]).Select(pattern => (JsonNode?)new JsonObject
        {
            ["role"] = pattern.Role,
            ["shape"] = pattern.Shape,
            ["views"] = new JsonArray(pattern.Views.Select(view => (JsonNode?)JsonValue.Create(view)).ToArray()),
        }).ToArray());
        return Encoding.UTF8.GetBytes(root.ToJsonString());
    }
}
