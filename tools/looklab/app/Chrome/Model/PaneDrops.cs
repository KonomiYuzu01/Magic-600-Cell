using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.3: the drop zones a pane or tab drag draws over the pane under the pointer. An edge zone is the outer
// quarter on that side, and the middle is the tab zone. A zone draws where the dropped pane would lie.
public static class PaneDrops
{
    // The share of the target's width or height each edge zone takes, and the share a dropped pane gets of the
    // target (FrameModel.Drop's split).
    public const double Edge = .25, Share = .4;
    public static readonly IReadOnlyList<DropZone> Zones = Array.AsReadOnly(new[] { DropZone.Left, DropZone.Right, DropZone.Top, DropZone.Bottom, DropZone.Tab });

    // The zone under a point of a target of this size, or none outside it. The nearest edge wins inside its quarter.
    public static DropZone? ZoneAt(double width, double height, double x, double y)
    {
        if (!(width > 0 && height > 0) || !(x >= 0 && y >= 0 && x <= width && y <= height)) return null;
        double left = x / width, right = 1 - left, top = y / height, bottom = 1 - top, least = Math.Min(Math.Min(left, right), Math.Min(top, bottom));
        return least > Edge ? DropZone.Tab : least == left ? DropZone.Left : least == right ? DropZone.Right : least == top ? DropZone.Top : DropZone.Bottom;
    }

    // Where a zone draws inside its target: the part a pane dropped there would take, and the whole for a tab.
    public static (double X, double Y, double Width, double Height) Rect(DropZone zone, double width, double height) => zone switch
    {
        DropZone.Left => (0, 0, width * Share, height),
        DropZone.Right => (width * (1 - Share), 0, width * Share, height),
        DropZone.Top => (0, 0, width, height * Share),
        DropZone.Bottom => (0, height * (1 - Share), width, height * Share),
        _ => (0, 0, width, height),
    };

    // What the drag says of the zone under the pointer, and of one that would be refused, before the release.
    public static string Words(string pane, DropZone zone, string target) => pane + ": " + zone switch
    {
        DropZone.Left => "left of ", DropZone.Right => "right of ", DropZone.Top => "above ", DropZone.Bottom => "below ", _ => "a tab with ",
    } + target;
    public const string Invalid = "Not here: ";
    public static string Hint(string pane, DropZone zone, string target, string? reason) => reason != null ? Invalid + reason : Words(pane, zone, target);
}

// ADR-D03.3: "Move pane", the keyboard's way to arrange the centre (the draft row pane.move, CR-D03-11). A call
// moves one pane to an edge of the centre. Its argument names the edge, the pane after a colon, both or neither:
// "left", "left:editor", ":editor". With no pane it moves the free pane used last; with no edge it steps that pane
// to the next edge, so the row alone, run again, takes a pane round the centre. The pair is "views".
public static class PaneMoves
{
    public const string Row = "pane.move", PairName = "views";
    // The edges in the order a call with no edge steps through.
    public static readonly IReadOnlyList<(string Word, DropZone Zone, string Says)> Edges = Array.AsReadOnly(new[]
    {
        ("left", DropZone.Left, "the left edge"), ("up", DropZone.Top, "the top edge"), ("right", DropZone.Right, "the right edge"), ("down", DropZone.Bottom, "the bottom edge"),
    });
    public const string ArgumentWords = "it takes left, right, up or down, and a pane's name after a colon";
    public const string NoPane = "no other pane is open: the views fill the centre";
    public const string There = "it lies along that edge already";

    public static (DropZone? Zone, string? Pane, string? Reason) Read(string? argument)
    {
        if (string.IsNullOrWhiteSpace(argument)) return (null, null, null);
        string[] parts = argument.Split(':');
        if (parts.Length > 2) return (null, null, ArgumentWords);
        string edge = parts[0].Trim(), pane = parts.Length == 2 ? parts[1].Trim() : "";
        if (parts.Length == 2 && pane.Length == 0) return (null, null, ArgumentWords);
        DropZone? zone = null;
        if (edge.Length > 0)
        {
            if (Edges.All(e => e.Word != edge)) return (null, null, ArgumentWords);
            zone = Edges.First(e => e.Word == edge).Zone;
        }
        return (zone, pane.Length == 0 ? null : pane == PairName ? FrameModel.Pair : pane, null);
    }

    // The edge of the centre a pane lies along, alone and across its whole side, or none.
    public static DropZone? EdgeOf(FrameModel model, string pane)
    {
        PaneNode centre = model.Centre;
        if (!centre.IsSplit) return null;
        bool first = Only(centre.A!, pane), second = Only(centre.B!, pane);
        if (!first && !second) return null;
        return centre.Horizontal ? first ? DropZone.Left : DropZone.Right : first ? DropZone.Top : DropZone.Bottom;
    }
    private static bool Only(PaneNode node, string pane) => !node.IsSplit && node.Tabs.Count == 1 && node.Tabs[0] == pane;

    // The pane a call moves: the one it names, else the free pane used last, else the last free pane open.
    public static string? Pane(FrameModel model, string? named) =>
        named ?? (model.LastFree is { } last && model.IsOpen(last) ? last : model.Centre.Panes().LastOrDefault(pane => pane != FrameModel.Pair));

    // The edge a call moves to: the one it names, else the one after the pane's own, and the right for a pane at none.
    public static DropZone Edge(FrameModel model, string pane, DropZone? named)
    {
        if (named is { } zone) return zone;
        if (EdgeOf(model, pane) is not { } now) return DropZone.Right;
        int at = 0; while (Edges[at].Zone != now) at++;
        return Edges[(at + 1) % Edges.Count].Zone;
    }

    public static string? Reason(FrameModel model, string? argument)
    {
        (DropZone? zone, string? named, string? why) = Read(argument);
        if (why != null) return why;
        if (Pane(model, named) is not { } pane) return NoPane;
        DropZone edge = Edge(model, pane, zone);
        return model.EdgeReason(pane, edge) ?? (EdgeOf(model, pane) == edge ? There : null);
    }

    // Moves the pane and says where it went; null where the call is refused, and nothing changes.
    public static string? Run(FrameModel model, string? argument, Func<string, string> title)
    {
        if (Reason(model, argument) != null) return null;
        (DropZone? zone, string? named, _) = Read(argument);
        string pane = Pane(model, named)!; DropZone edge = Edge(model, pane, zone);
        return model.MoveToEdge(pane, edge) ? title(pane) + ": moved to " + Edges.First(e => e.Zone == edge).Says : null;
    }

    // The centre's arrangement in one line, for a dump: a split side by side is "[a | b]", stacked "[a / b]", and a
    // group's tabs are joined by "+".
    public static string Describe(PaneNode node) =>
        node.IsSplit ? "[" + Describe(node.A!) + (node.Horizontal ? " | " : " / ") + Describe(node.B!) + "]" : string.Join("+", node.Tabs);
}
