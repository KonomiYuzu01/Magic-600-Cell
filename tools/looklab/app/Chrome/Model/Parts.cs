using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The parts of the window and the seats that they stand in (ADR-D01.85). A part has one control for as long as the window lives: a change
// of room, seat, style or window moves it and never makes it anew, so it keeps its text, its caret, its place in a list and its focus.
// The control itself is Godot's: a part that draws is an IPartControl (Ui/PartControl.cs).

public readonly record struct PartSize(int Width, int Height)
{
    public bool IsNone => Width <= 0 || Height <= 0;
    public bool Holds(PartSize other) => Width >= other.Width && Height >= other.Height;
}

// When a part is there: from the start (First is null), from the first event of a kind on, or from the first call of Needs.Reach on. Why is
// the one line that comes with it.
public sealed record PartNeed(SolveKind? First, string Why)
{
    public static readonly PartNeed FromTheStart = new(null, "");
    // For a fact that has no event of its own, such as the first macro that is saved: who knows of it calls Needs.Reach.
    public static PartNeed UntilReached(string why) => new(null, why) { Asked = true };
    public bool Asked { get; private init; }
    public bool Always => First == null && !Asked;
}

public interface IPart : ISurfaceBody
{
    // Its name among the parts. Its sizes stand there too (Parts.All) and nowhere else: a part draws in the size that it gets.
    string Id { get; }
    // Its words in a tab and over its drawer: its name, or what it holds now.
    string Title { get; }
    // Whether it has something to show now. One that has nothing takes no room and is no tab; it waits in its drawer, where a key or a row
    // still finds it.
    bool Filled { get; }
    PartNeed Need { get; }
    // Whether it may stand in the second window (ADR-D01.86): what Parts.UnitOf says.
    bool MayLeave { get; }
    // It is on the screen from now on, or no more. Between the two it works nothing out for a picture.
    void Shown(bool on);
    // Its words in a tab (Title) or whether it has something to show (Filled) are others now.
    event Action? Changed;
}

public enum SeatKind { Fill, Edge, Drawer, Corner, OnPoint, OtherWindow }

// A seat as it stands now: `views` fills, or stands at a point of another seat; `aside` is an edge, or a drawer in a small window.
public sealed record Seat(string Id, SeatKind Kind);

public static class Seats
{
    public const string Views = "views", Third = "third", Corner = "corner", Over = "over", Under = "under", Aside = "aside", Lookup = "lookup", Page = "page",
        Band = "band", Keys = "keys", Hand = "hand", Bar = "bar", Tools = "tools";
    public static readonly IReadOnlyList<string> All = Array.AsReadOnly(new[] { Views, Third, Corner, Over, Under, Aside, Lookup, Page, Band, Keys, Hand, Bar, Tools });
    // The core draws in these: two of them never overlap, and nothing stands on them for good.
    public static bool IsView(string seat) => seat is Views or Third or Corner;
    public static bool Stays(string seat) => seat is Views or Corner or Band or Keys;
    public static SeatKind Kind(string seat) => seat switch { Views or Page or Third => SeatKind.Fill, Corner => SeatKind.Corner, _ => SeatKind.Edge };
}

// What the program knows of a part before anybody builds it: its name, the seat it stands in where a plan does not say, its sizes at text
// size 1 and compact density, and the points that a style finds it by.
public sealed record PartKind(string Id, string Name, string Seat, PartSize Least, PartSize Wants, params string[] Points);

// Parts that go to the second window as one thing, under the name of the first.
public sealed record PartUnit(string Id, IReadOnlyList<string> Parts);

public static class Parts
{
    public const string Global = "global", Local = "local", Further = "further", Rail = "rail", Map = "map", Gauges = "gauges", Steps = "steps", Commit = "commit", Stops = "stops",
        Piece = "piece", Locks = "locks", Shelf = "shelf", Source = "source", Stencil = "stencil", Timeline = "timeline", Notebook = "notebook", Box = "box", Claim = "claim",
        Examples = "examples", Dial = "dial", Repairs = "repairs", CapMap = "capmap", Finish = "finish", Day = "day", Handover = "handover", Help = "help", KeyMap = "keymap",
        Console = "console", Settings = "settings", Bar = "bar", Tools = "tools", Band = "band", Keys = "keys",
        History = "history", Problems = "problems", Tasks = "tasks", ScriptPanel = "script_panel", Functions = "functions";

    // The sizes and points are those of docs/progress/1.0/k2-style-parts.json; the last four have none there. An id that no control has
    // been built for yet is known and stands nowhere.
    public static readonly IReadOnlyList<PartKind> All = Array.AsReadOnly(new PartKind[]
    {
        new(Global, "Global", Seats.Views, new(200, 128), new(334, 354), "centre", "edge.top", "edge.right", "piece"),
        new(Local, "Local", Seats.Views, new(200, 128), new(334, 354), "centre", "edge.left", "edge.bottom", "piece"),
        new(Further, "Further view", Seats.Third, new(200, 128), new(334, 260), "centre", "edge.left"),
        new(Rail, "Orbits", Seats.Over, new(350, 30), new(668, 52), "cell.0..34"),
        new(Map, "Orbit map", Seats.Page, new(240, 160), new(600, 400), "cell.0..34", "now"),
        new(Gauges, "Gauges", Seats.Over, new(350, 30), new(668, 52), "needle.0..2"),
        new(Steps, "Steps", Seats.Aside, new(200, 122), new(260, 316), "step.0..4", "out"),
        new(Commit, "Commit", Seats.Aside, new(112, 26), new(236, 40), "in", "out"),
        new(Stops, "Preview", Seats.Hand, new(104, 104), new(230, 230), "hub", "grip", "stop.0..n", "out"),
        new(Piece, "Pieces", Seats.Aside, new(200, 140), new(260, 316)),
        new(Locks, "Locks", Seats.Aside, new(200, 120), new(260, 316), "layer.0..n"),
        new(Shelf, "Macros", Seats.Lookup, new(150, 120), new(232, 318), "tile.0..n", "free"),
        new(Source, "Script of the macro", Seats.Page, new(240, 96), new(440, 156), "line.live"),
        new(Stencil, "Macro in hand", Seats.Views, new(200, 128), new(334, 354), "socket.0..n"),
        new(Timeline, "Time line", Seats.Under, new(320, 44), new(1200, 160), "now", "step.0..n", "goal.0..n", "fork.0..n", "handle.0..1"),
        new(Notebook, "Notebook", Seats.Page, new(320, 200), new(760, 600), "cell.0..n"),
        new(Box, "Files", Seats.Page, new(200, 160), new(260, 600)),
        new(Claim, "Research", Seats.Page, new(320, 200), new(700, 600)),
        new(Examples, "Examples", Seats.Lookup, new(180, 140), new(300, 600), "tile.0..5"),
        new(Dial, "Dial of turns", Seats.Hand, new(220, 220), new(330, 330), "cap", "place.0..59", "grip", "out"),
        new(Repairs, "Repairs", Seats.Aside, new(200, 140), new(300, 316), "row.0..n"),
        new(CapMap, "Cap map", Seats.Third, new(200, 160), new(334, 334), "cap"),
        new(Finish, "Finish", Seats.Page, new(320, 200), new(700, 600)),
        new(Day, "Day", Seats.Page, new(240, 160), new(500, 360)),
        new(Handover, "Orbit done", Seats.Page, new(240, 160), new(420, 300)),
        new(Help, "Help", Seats.Page, new(280, 180), new(600, 500)),
        new(KeyMap, "Key map", Seats.Page, new(420, 160), new(900, 300), "key.0..n"),
        new(Console, "Console", Seats.Page, new(180, 80), new(228, 156), "line.last"),
        new(Settings, "Settings", Seats.Page, new(320, 200), new(600, 500)),
        new(Bar, "Top bar", Seats.Bar, new(560, 26), new(1200, 44)),
        new(Tools, "Tools", Seats.Tools, new(30, 180), new(40, 546), "tool.0..10"),
        new(Band, "Special states", Seats.Band, new(400, 20), new(1200, 24)),
        new(Keys, "Keys", Seats.Keys, new(400, 20), new(1200, 24)),
        new(History, "History", Seats.Aside, new(200, 120), new(260, 316)),
        new(Problems, "Problems", Seats.Under, new(180, 80), new(228, 156)),
        new(Tasks, "Tasks", Seats.Under, new(180, 80), new(228, 156)),
        new(ScriptPanel, "Script panel", Seats.Aside, new(200, 120), new(300, 316)),
        new(Functions, "Functions", Seats.Aside, new(200, 140), new(300, 300)),
    });
    private static readonly IReadOnlyDictionary<string, PartKind> ById = All.ToDictionary(part => part.Id, StringComparer.Ordinal);
    public static PartKind? Of(string id) => ById.GetValueOrDefault(id);
    public static bool Knows(string id) => ById.ContainsKey(id);

    // Whether a style may look for this point of the part: "step.3" is one of "step.0..4", and "tile.200" one of "tile.0..n".
    public static bool HasPoint(string id, string point) => Of(id)?.Points.Any(known => Covers(known, point)) == true;
    internal static bool Covers(string known, string point)
    {
        int range = known.IndexOf(".0..", StringComparison.Ordinal);
        if (range < 0) return known == point;
        if (!point.StartsWith(known.Substring(0, range + 1), StringComparison.Ordinal)) return false;
        string last = known.Substring(range + 4);
        return int.TryParse(point.AsSpan(range + 1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int at)
            && (last == "n" || at <= int.Parse(last, System.Globalization.CultureInfo.InvariantCulture));
    }

    // ----- the second window (ADR-D01.86) -----

    public static readonly IReadOnlyList<PartUnit> Units = Array.AsReadOnly(new PartUnit[]
        { new(Notebook, new[] { Notebook, Box }), new(Claim, new[] { Claim }), new(History, new[] { History }), new(Help, new[] { Help }) });
    // The unit that a part leaves with, or null for a part that stays in the main window.
    public static PartUnit? UnitOf(string part) => Units.FirstOrDefault(unit => unit.Parts.Contains(part));

    // ----- arrangements from before revision 7 -----

    // The names that panels and panes had, which is how every stored arrangement names them.
    private static readonly IReadOnlyDictionary<string, string> Before = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["library"] = Shelf, ["history"] = History, ["history.sample"] = History, ["slot.1"] = ScriptPanel, ["appearance"] = Settings, ["tuning"] = Settings, ["tokens"] = Settings,
        ["cards"] = Piece, ["problems"] = Problems, ["console"] = Console, ["tasks"] = Tasks, ["jumble.cap_map"] = CapMap,
        ["editor"] = Notebook, ["research"] = Claim, ["reference"] = Help, ["orbits"] = Map, ["record"] = Finish, ["steps"] = Steps,
        ["history.view"] = Further, ["OwnView"] = Further,
    };
    // Places that were empty, with what the window called them. No part takes them over. A preview stands in the two views now (ADR-D01.10), and its pane is
    // the sample's alone.
    public static readonly IReadOnlyDictionary<string, string> Gone = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["scripts"] = "Scripts", ["inspector"] = "Inspector", ["slot.2"] = "Script panel 2", ["tune"] = "Tune", ["canvas"] = "Canvas", ["scriptview"] = "Script view", ["greybox"] = "Greybox",
        ["preview"] = "Preview",
    };
    // The part of an old name, or of a part's own id; null for a place that is gone, for a document and for a program's own panel.
    public static string? OfStored(string name) => Before.TryGetValue(name, out string? part) ? part : Knows(name) ? name : null;

    // What a stored arrangement names and this window has no place for: a name that is no part's and that the window does not hold either.
    public static IReadOnlyList<string> Homeless(IEnumerable<string> names, Func<string, bool> holds) =>
        names.Where(name => name != FrameModel.Pair && OfStored(name) == null && !holds(name)).Distinct(StringComparer.Ordinal).ToArray();
    // The line that the window says when an arrangement of the solver's names places that it has no more, or null for none. What is named here
    // stays in what is stored.
    public static string? GoneLine(string layout, IReadOnlyList<string> homeless)
    {
        if (homeless.Count == 0) return null;
        string[] names = homeless.Select(NameOf).Distinct(StringComparer.Ordinal).ToArray();
        return $"{layout} also had {(names.Length == 1 ? names[0] : string.Join(", ", names[..^1]) + " and " + names[^1])}, for which this window has no place. The layout keeps {(names.Length == 1 ? "it" : "them")}";
    }

    // How the window says it: the name that the place had, never an id.
    public static string NameOf(string stored) => Gone.TryGetValue(stored, out string? gone) ? gone : OfStored(stored) is { } part ? Of(part)!.Name : stored;
}

// Several parts that go to the second window and come back as one (Surfaces has the way there and back). No part is ever nowhere: when one
// of them cannot leave, those that left go home and the caller hears of it; when one cannot come home, the others wait with it.
public sealed class PartsTogether : ISurfaceBody
{
    public IReadOnlyList<ISurfaceBody> Parts { get; }
    // Those that left where they stood and are not home yet.
    private readonly List<ISurfaceBody> left = new();
    public PartsTogether(IEnumerable<ISurfaceBody> parts)
    {
        Parts = parts.ToArray();
        if (Parts.Count == 0) throw new ArgumentException("a unit without a part");
    }

    // Each tells of its text, also after one that cannot; the first reason stands for the unit.
    public string? Settle() { string? no = null; foreach (ISurfaceBody part in Parts) { string? its = Surfaces.Told(part); no ??= its; } return no; }

    public void Leave()
    {
        Exception? stuck = null;
        left.Clear();
        foreach (ISurfaceBody part in Parts)
            try { part.Leave(); left.Add(part); } catch (Exception error) { stuck ??= error; }
        if (stuck == null) return;
        Home();
        throw new InvalidOperationException("a part of the unit cannot leave", stuck);
    }

    public bool Home()
    {
        var came = new List<ISurfaceBody>();
        foreach (ISurfaceBody part in left)
        {
            bool home = false;
            try { home = part.Home(); } catch (Exception error) { Safe.Report(error); }
            if (home) { came.Add(part); continue; }
            foreach (ISurfaceBody one in came) Safe.Raise(one.Leave);
            return false;
        }
        left.Clear();
        return true;
    }
}
