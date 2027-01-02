using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Which part stands where, in a style that has floor plans (ADR-D01.85; the arrangement of `plain` is the solver's own, a FrameModel). Every
// part that the window has is in one seat and in one only: where the plan puts it, or, for one that the plan does not name, as a tab in the
// seat that it belongs to, or in the drawer of that seat. Several parts of a seat are tabs, and each seat keeps the one that was last in front.

// One seat with what stands in it. Front is the part on the screen, or null for a seat that is empty. An open drawer has a place; a closed
// one has none, and its parts wait in it.
public sealed record SeatNow(string Key, Place Place, IReadOnlyList<string> Parts, string? Front, bool Drawer, bool Open)
{
    // All that is in front with it: the parts that the plan shows together, where they fit, else the one.
    public IReadOnlyList<string> Fronts { get; init; } = Front == null ? Array.Empty<string>() : new[] { Front };
    // Side by side, or one over the other.
    public bool SideBySide { get; init; }
    public bool Shows(string part) => Open && Fronts.Contains(part);
}

public sealed class Seating
{
    // The parts of the window, with the seat that each belongs to, in the order in which they came.
    private readonly List<(string Part, string Home)> parts = new();
    private readonly Dictionary<string, string> front = new(StringComparer.Ordinal);
    private Places? places;

    // Whether a part has something to show, or null: then each has. One that has nothing is in no seat but in its drawer.
    public Func<string, bool>? Filled { get; set; }
    private bool Full(string part) => Filled?.Invoke(part) != false;
    /// <summary>Whether a part has to be seen for now, whatever tab of its seat the solver has in front: it stands beside that one (SliderPlace). Null: none has.</summary>
    public Func<string, bool>? InSight { get; set; }

    public IReadOnlyList<SeatNow> Now { get; private set; } = Array.Empty<SeatNow>();
    // The seat whose drawer is open, or null. There is one at a time.
    public string? Drawer { get; private set; }

    public bool Has(string part) => parts.Any(one => one.Part == part);
    // Another part, once: one that is there twice would have two carets, and a change in one would not be in the other.
    public void Put(string part, string home)
    {
        if (Has(part)) throw new ArgumentException(part + " is in the window already");
        if (!Seats.All.Contains(home)) throw new ArgumentException($"{part} belongs to no seat: {home}");
        parts.Add((part, home)); Again();
    }
    public bool Remove(string part) { waiting.Remove(part); asked.Remove(part); bool was = parts.RemoveAll(one => one.Part == part) > 0; if (was) Again(); return was; }

    // Another layout: another window size, room or style.
    public IReadOnlyList<SeatNow> Take(Places next) { places = next; Again(); return Now; }

    public SeatNow? Of(string part) => Now.FirstOrDefault(seat => seat.Parts.Contains(part));
    // Whether the part is on the screen.
    public bool Shows(string part) => Of(part)?.Shows(part) == true;

    // The part comes to the front of its seat; where the seat is a drawer, that one opens and any other goes. False where the window has no
    // such part, or it is there already. `act`: the person asked for it; else the window does it by itself.
    public bool Show(string part, bool act = true)
    {
        if (Of(part) is not { } seat || seat.Shows(part)) return false;
        if (act) Acted(part, true);
        front[seat.Key] = part; if (seat.Drawer) Drawer = seat.Key; waiting.Remove(part); asked.Remove(part); asked.Insert(0, part);
        Again(); return true;
    }
    public bool CloseDrawer() { if (Drawer == null) return false; if (Now.FirstOrDefault(seat => seat.Key == Drawer)?.Front is { } part) Acted(part, false); Drawer = null; Again(); return true; }

    // What the person opened and closed since somebody asked, each part once, the last word last. The list of the tools is a way and no part of it.
    private readonly List<(string Part, bool Open)> acts = new();
    private void Acted(string part, bool open) { if (part == Parts.Tools) return; acts.RemoveAll(act => act.Part == part); acts.Add((part, open)); }
    public IReadOnlyList<(string Part, bool Open)> TakeActs() { var done = acts.ToArray(); acts.Clear(); return done; }
    /// <summary>What the person did in the same room under another style. A part comes to the front of its seat here; in a drawer it waits, unless it is
    /// `pulled` out there too.</summary>
    public void Since(IReadOnlyList<(string Part, bool Open)> done, string? pulled)
    {
        foreach (var (part, open) in done)
        {
            if (Of(part) is not { } seat) continue;
            waiting.Remove(part); asked.Remove(part);
            if (!open) { if (seat is { Drawer: true, Open: true } && seat.Front == part) Drawer = null; }
            else if (!seat.Drawer || part == pulled) { asked.Insert(0, part); if (!seat.Shows(part)) front[seat.Key] = part; if (seat.Drawer) Drawer = seat.Key; }
            else { asked.Insert(0, part); if (!seat.Shows(part)) waiting.Add(part); }
            Again();
        }
        waiting.RemoveAll(Shows);
    }
    // A press on the button of a part. Where the tools themselves lie over the window they go again, since the choice is made.
    public bool Pick(string part) => part == Parts.Tools ? Shows(part) ? PutToolsAway() : Show(part) : Show(part) | PutToolsAway();
    public bool PutToolsAway() => Of(Parts.Tools) is { Drawer: true, Open: true } && CloseDrawer();
    /// <summary>The text that is being written in `part` stays in sight, and with it the keyboard. `plan`: another plan stands now, and whatever it puts
    /// over the text goes behind it. Else only a drawer opens that is shut: what lies over the text in its own seat is what the solver asked for.</summary>
    public void Written(string? part, bool plan)
    {
        if (part == null || Of(part) is not { } seat || seat.Shows(part) || !plan && seat is not { Drawer: true, Open: false }) return;
        Show(part, false);
    }

    private static bool Holds(Place place, string part, double text) => Parts.Of(part)?.Least is not { } least || place.At.Width >= Math.Floor(least.Width * text) && place.At.Height >= Math.Floor(least.Height * text);

    // The parts that were open when the style changed and are not on the screen in the plan that came: each waits in its drawer or behind another
    // one's tab, and its sign says that it is open. A style that has the room shows it again. What the solver does since then is the later word.
    private readonly List<string> waiting = new();
    public IReadOnlyList<string> Waiting => waiting;
    // What was asked for, the last one first, and behind it what was open when the style changed: these go before what stands in front since nobody chose.
    private readonly List<string> asked = new();
    // Whether the sign of a part says that it is open.
    public bool IsOpen(string part) => Shows(part) || waiting.Contains(part);

    // Which part is in front where, and the drawer that is open, for a mode that puts everything back as it was (focus mode), and for a room.
    public SeatsKept Keep()
    {
        int Rank(string part) => asked.IndexOf(part) is >= 0 and var at ? at : asked.Count;
        string[] open = Now.Where(seat => seat.Open && !seat.Drawer).SelectMany(seat => seat.Fronts.OrderByDescending(part => part == seat.Front)).Where(part => !FrameOwn.Is(part) || asked.Contains(part)).Concat(waiting).Distinct().OrderBy(Rank).ToArray();
        return new(new Dictionary<string, string>(front, StringComparer.Ordinal), Drawer, open, Now.FirstOrDefault(seat => seat.Drawer && seat.Open)?.Front, waiting.ToArray(), asked.ToArray(), false);
    }
    public void Back(SeatsKept kept)
    {
        front.Clear(); foreach (var (seat, part) in kept.Front) front[seat] = part;
        Drawer = kept.Drawer; asked.Clear(); asked.AddRange(kept.Asked); waiting.Clear(); Again(); IEnumerable<string> waits = kept.Waiting;
        if (kept.ByPart)
        {
            // The first of those that share a seat now is in front of it.
            string[] open = (kept.Pulled is { } pulled ? new[] { pulled } : Array.Empty<string>()).Concat(kept.Open).Distinct().ToArray(); waits = open; asked.Clear(); asked.AddRange(open);
            foreach (string part in open) if (Of(part) is { Drawer: false } seat) front.TryAdd(seat.Key, part);
            if (kept.Pulled is { } last && Of(last) is { Drawer: true } drawer) { front[drawer.Key] = last; Drawer = drawer.Key; }
            Again();
        }
        waiting.AddRange(waits.Where(part => Has(part) && !Shows(part)));
    }

    private void Again()
    {
        if (places is not { } stand) return;
        var left = parts.ToList(); var seats = new List<(string Key, Place Place, List<string> Parts, bool Drawer)>();
        void Seat(Place place, bool drawer)
        {
            // A plan's two views are two places of one seat, each with its own opening.
            string key = Seats.IsView(place.Seat.Id) && place.Parts.Count > 0 ? place.Seat.Id + "." + place.Parts[0] : place.Seat.Id;
            if (drawer && seats.Any(seat => seat.Key == key)) key += ".drawer";
            var own = new List<string>();
            foreach (string part in place.Parts) if ((drawer || Seats.Stays(place.Seat.Id) || Full(part)) && left.RemoveAll(one => one.Part == part) > 0) own.Add(part);
            // A second place of a seat is a box of its own, with its own tabs, and is named after its first part.
            if (seats.Any(seat => seat.Key == key)) key += "." + (place.Parts.Count > 0 && seats.All(seat => seat.Key != key + "." + place.Parts[0]) ? place.Parts[0] : seats.Count);
            seats.Add((key, place, own, drawer));
        }
        foreach (Place place in stand.All) Seat(place, false);
        foreach (Place place in stand.Drawers) Seat(place, true);
        foreach ((string part, string home) in left)
        {
            // Nothing joins an opening of the core as a tab: the view would lie under it. The place of the third view is no opening itself: the
            // panes that draw beside the pair are tabs of it, each with its own.
            // Nor does a part join a seat that is too small for it, or any seat but the third view's in focus mode.
            int at = home == Seats.Third ? seats.FindIndex(seat => !seat.Drawer && seat.Place.Parts.Contains(Parts.Further)) : Seats.IsView(home) || stand.Alone ? -1
                : seats.FindIndex(seat => seat.Place.Seat.Id == home && (seat.Drawer || Holds(seat.Place, part, stand.Text)));
            if (at >= 0 && !seats[at].Drawer && !Full(part)) at = -1;
            if (at < 0)
            {
                at = seats.FindIndex(seat => seat.Drawer && seat.Key == home + ".drawer");
                if (at < 0) { at = seats.Count; seats.Add((home + ".drawer", new Place(new Seat(home, SeatKind.Drawer), PlanSet.Drawer, default, Array.Empty<string>(), 0, null, null), new List<string>(), true)); }
            }
            seats[at].Parts.Add(part);
        }
        if (Drawer != null && !seats.Any(seat => seat.Drawer && seat.Key == Drawer && seat.Parts.Count > 0)) Drawer = null;
        Now = seats.Select(seat =>
        {
            string? shown = seat.Parts.Count == 0 ? null : front.TryGetValue(seat.Key, out string? last) && seat.Parts.Contains(last) ? last : seat.Parts[0];
            bool open = !seat.Drawer || seat.Key == Drawer;
            var now = new SeatNow(seat.Key, seat.Drawer ? seat.Place with { At = open && shown != null ? stand.DrawerAt(seat.Place.Seat.Id, Parts.Of(shown)?.Wants ?? new PartSize(240, 160)) : default, Z = open ? int.MaxValue : 0 } : seat.Place, seat.Parts, shown, seat.Drawer, open);
            string[] together = shown != null && seat.Place.Together.Contains(shown) ? seat.Parts.Where(seat.Place.Together.Contains).ToArray() : Array.Empty<string>();
            bool? beside = together.Length > 1 ? Beside(seat.Place.At, together, stand.Text) : null; if (beside is { } way) now = now with { Fronts = together, SideBySide = way };
            string[] kept = shown == null || seat.Drawer || InSight == null ? Array.Empty<string>() : seat.Parts.Where(part => !now.Fronts.Contains(part) && InSight(part)).ToArray();
            if (kept.Length == 0) return now;
            string[] all = now.Fronts.Concat(kept).ToArray(), few = new[] { shown! }.Concat(kept).ToArray();
            return Beside(seat.Place.At, all, stand.Text) is { } holds ? now with { Fronts = all, SideBySide = holds } : Beside(seat.Place.At, few, stand.Text) is { } two ? now with { Fronts = few, SideBySide = two } : now;
        }).ToArray();
    }

    // Whether they stand side by side there, or one over the other, each at its least size; null where neither fits. The longer side goes first.
    private static bool? Beside(PaneRect at, IReadOnlyList<string> several, double text)
    {
        PartSize[] least = several.Select(part => Parts.Of(part)?.Least ?? default).ToArray();
        bool Fits(bool beside) => beside ? at.Width >= least.Sum(size => size.Width) * text && at.Height >= least.Max(size => size.Height) * text : at.Height >= least.Sum(size => size.Height) * text && at.Width >= least.Max(size => size.Width) * text;
        bool wide = at.Width >= at.Height; return Fits(wide) ? wide : Fits(!wide) ? !wide : null;
    }
}

/// <summary>The parts that the frame itself is handed. They have no id among the parts, and no plan names them.</summary>
public static class FrameOwn
{
    public const string Top = "frame.top", Documents = "frame.documents", Seam = "frame.seam", Local = "frame.local";
    public static readonly IReadOnlyList<(string Id, string Seat, string Title)> All = Array.AsReadOnly(new[] { (Top, Seats.Over, "Puzzle"), (Documents, Seats.Over, "Documents"), (Seam, Seats.Aside, "Relations"), (Local, Seats.Aside, "Local's numbers") });
    public static bool Is(string part) => All.Any(own => own.Id == part);
    // One that is a line: in a seat that is higher it stands at the top, as high as it is.
    public static bool Line(string part) => part is Top or Documents;
}

/// <summary>The ways to a part that is not on the screen: its button among the tools, the one button of the bar where the tools have no room, and a row
/// that the finder lists and a key can have.</summary>
public static class SeatWays
{
    public const string Row = "workspace.set", Argument = "part:", MenuName = "SeatMenu", MenuWord = "Parts", MenuTip = "The parts of the window";
    // All but the views and the lines round them, which no plan puts away.
    public static bool Listed(string part) => part is not (Parts.Global or Parts.Local or Parts.Bar or Parts.Tools or Parts.Keys or Parts.Band or Parts.Further);
    public static bool Menu(Seating seating) => seating.Of(Parts.Tools) is { Drawer: true };
    // The sign of a part among the tools. A panel has its own, with which it was brought.
    private static readonly IReadOnlyDictionary<string, string> Signs = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        [Parts.Rail] = "glyph.orbit", [Parts.Map] = "layer.orbit", [Parts.Gauges] = "readout.queue", [Parts.Steps] = "step.forward", [Parts.Commit] = "preview.commit", [Parts.Stops] = "preview.moves",
        [Parts.Piece] = "library.set.piece", [Parts.Locks] = "lock", [Parts.Shelf] = "panel.library", [Parts.Source] = "glyph.macro", [Parts.Stencil] = "library.template", [Parts.Timeline] = "history.branch",
        [Parts.Notebook] = "workspace.script", [Parts.Box] = "package", [Parts.Claim] = "workspace.analyse", [Parts.Examples] = "mark.practice", [Parts.Dial] = "glyph.turn", [Parts.Repairs] = "library.tool",
        [Parts.CapMap] = "panel.capmap", [Parts.Finish] = "workspace.finish-", [Parts.Day] = "history.replay", [Parts.Handover] = "mark.committed", [Parts.Help] = "workspace.reference", [Parts.KeyMap] = "help.keys",
        [Parts.Console] = "panel.console", [Parts.Settings] = "panel.appearance", [Parts.History] = "panel.history", [Parts.Problems] = "panel.problems", [Parts.Tasks] = "panel.tasks", [Parts.ScriptPanel] = "panel.slot1",
        [Parts.Functions] = "panel.scripts", [FrameOwn.Top] = "glyph.cell", [FrameOwn.Documents] = "kind.read", [FrameOwn.Seam] = "glyph.seam", [FrameOwn.Local] = "readout.position",
        [WorkspaceSet.Parts] = "workspace.gallery", ["preview"] = "glyph.preview", ["history.view"] = "history.partial", ["OwnView"] = "mount.view",
    };
    public static string Sign(string stored) => Signs.TryGetValue(stored, out string? own) || Parts.OfStored(stored) is { } part && Signs.TryGetValue(part, out own) ? own : "tree.leaf";
    // The part that a call of the row names, or null where it asks for something else.
    public static string? Asked(string row, string? argument) => row == Row && argument?.StartsWith(Argument, StringComparison.Ordinal) == true ? argument[Argument.Length..] : null;
}

/// <summary>What a room had open. `Front` and `Drawer` are of the seats of one style; `Open` (in the order in which they go before each other), the part
/// `Pulled` out of a drawer, those that are `Waiting` and those that were `Asked` for are parts, which every style has.</summary>
public sealed record SeatsKept(IReadOnlyDictionary<string, string> Front, string? Drawer, IReadOnlyList<string> Open, string? Pulled, IReadOnlyList<string> Waiting, IReadOnlyList<string> Asked, bool ByPart)
{
    private static readonly IReadOnlyList<string> Nothing = Array.Empty<string>();
    public static readonly SeatsKept None = new(new Dictionary<string, string>(), null, Nothing, null, Nothing, Nothing, false);
    // The same for the seats of another style.
    public SeatsKept Turned() => this with { Front = None.Front, Drawer = null, ByPart = true };
    // These were open before it, in a window that has no seats: they are its first. What the frame is handed stands there always, and nobody opened it.
    public SeatsKept After(IEnumerable<string> open) => Turned() with { Open = open.Where(part => !FrameOwn.Is(part)).Concat(Open).Distinct().ToArray() };
}

// The forms of the parts, each with what it worked out for the size that the part has: made anew when the size or the style is another one,
// and at no other time. A form that bakes a picture does it once for each of these.
public sealed class PartForms
{
    public sealed record Made(IPartForm Form, PartSize Size, PartOutline Outline, IReadOnlyList<PaneRect> Room)
    {
        private IReadOnlyList<PaneRect>? outside;
        public IReadOnlyList<PaneRect> Outside => outside ??= Outline.Outside(Size);
    }
    private readonly Dictionary<string, (IPartStyle Style, Made Made)> made = new(StringComparer.Ordinal);
    // How many were made since the window began.
    public int Count { get; private set; }

    public Made Of(string part, PartSize size)
    {
        IPartStyle style = PartStyles.Now;
        if (made.TryGetValue(part, out var had) && ReferenceEquals(had.Style, style) && had.Made.Size == size) return had.Made;
        IPartForm form = had.Made != null && ReferenceEquals(had.Style, style) ? had.Made.Form : style.Form(part);
        var now = new Made(form, size, form.Outline(size), form.Room(size)); made[part] = (style, now); Count++;
        return now;
    }
}
