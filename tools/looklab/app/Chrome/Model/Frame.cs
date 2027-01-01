using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Magic600.Chrome;

public enum DockSide { Left, Right, Bottom }
public enum DropZone { Left, Right, Top, Bottom, Tab }

// One node of the centre pane group: a split of two nodes, or a tab group of panes.
public sealed class PaneNode
{
    public bool IsSplit => A != null;
    public bool Horizontal { get; set; }
    public double Ratio { get; set; } = .5;
    public PaneNode? A { get; set; }
    public PaneNode? B { get; set; }
    public List<string> Tabs { get; } = new();
    public int Active { get; set; }

    public static PaneNode Group(params string[] panes) { var n = new PaneNode(); n.Tabs.AddRange(panes); return n; }
    public static PaneNode Split(bool horizontal, double ratio, PaneNode a, PaneNode b) => new() { Horizontal = horizontal, Ratio = ratio, A = a, B = b };
    // K2: the least width of this part of the centre, for a free pane's and the pair's, with `edge` between two parts side by side.
    public int Least(int pane, int pair, int edge) => !IsSplit ? Tabs.Contains(FrameModel.Pair) ? pair : pane
        : Horizontal ? A!.Least(pane, pair, edge) + edge + B!.Least(pane, pair, edge) : Math.Max(A!.Least(pane, pair, edge), B!.Least(pane, pair, edge));
    public IEnumerable<string> Panes() => IsSplit ? A!.Panes().Concat(B!.Panes()) : Tabs;
    // The part of it that has something to show where some panes are gone: itself, or the one side that is left, or null. What is gone stays stored.
    public PaneNode? Seen(Func<string, bool> gone)
    {
        if (!IsSplit) return Tabs.All(gone) ? null : this;
        PaneNode? a = A!.Seen(gone), b = B!.Seen(gone); return a != null && b != null ? this : a ?? b;
    }
    public PaneNode Clone()
    {
        if (IsSplit) return Split(Horizontal, Ratio, A!.Clone(), B!.Clone());
        PaneNode n = Group(Tabs.ToArray()); n.Active = Active; return n;
    }
}

public sealed class DockState
{
    public List<string> Panels { get; } = new();
    private string? open;
    public string? Open { get => open; set { open = value; if (value != null) Missing = null; } }
    // The panel that a stored arrangement has open here and this window does not hold. It is stored on until another one is opened in its
    // place, so an arrangement that went through this window still opens as it was where the panel is.
    public string? Missing { get; set; }
    // B31: the panel an explicit open showed while the dock was folded to its rail; it shows over the fold until the
    // dock's open panel changes. The fold rule itself is the frame's.
    public string? Revealed { get; set; }
    // Q2.1: the panel that stood there before the first one was opened over the fold.
    public string? Beneath { get; set; }
    // The panel that is on the screen: a folded dock shows only the one that was opened over the fold. Its icon alone is lit.
    public string? Shown(bool folded) => !folded || Revealed == Open ? Open : null;
}

// The app-owned dock model (ADR-D01.33, ADR-D01.36): a fixed frame of three docks around a centre pane group.
// The main pair is one locked pane: it cannot be closed, hidden behind a tab or left out, and a change that
// would do so is refused with a reason the frame shows. A workspace is one stored value of this model; it is
// arrangement only and never changes commands, capabilities or commits (ADR-D01.39).
public sealed class FrameModel
{
    public const string Pair = "pair";
    public static readonly IReadOnlyList<string> PairArrangements = Array.AsReadOnly(new[] { "side", "stacked" });
    public IReadOnlyDictionary<DockSide, DockState> Docks { get; } = new SortedDictionary<DockSide, DockState>
        { [DockSide.Left] = new(), [DockSide.Right] = new(), [DockSide.Bottom] = new() };
    public PaneNode Centre { get; private set; } = PaneNode.Group(Pair);
    // Whether a pane is one that the window had and has no more: an arrangement from before opens without it and keeps its name.
    public Func<string, bool> Gone { get; set; } = _ => false;
    public PaneNode Seen => Centre.Seen(Gone) ?? Centre;
    public string PairArrangement { get; private set; } = "side";
    public double PairRatio { get; private set; } = .5;
    // Where the pair stands in a room that is not made for it: `main`, as it is arranged here, or `corner`, as one live picture (ADR-D01.36).
    public static readonly IReadOnlyList<string> PairPlaces = Array.AsReadOnly(new[] { "main", "corner" });
    public string PairPlace { get; private set; } = "main";
    // Whether an act or an arrangement named the place. An arrangement from before the rooms names none.
    public bool PairPlaced { get; private set; }
    // What stands in the window while the pair is the picture: the work, and the panes on the pair's own side, which go under the picture.
    // Null while the pair is large, or stands alone: then there is no work to give its room to.
    public (PaneNode Work, PaneNode Views, IReadOnlyList<PaneNode> Under)? Corner
    {
        get
        {
            if (PairPlace != "corner" || OnlyPairShown || Seen is not { IsSplit: true } all) return null;
            bool first = all.A!.Panes().Contains(Pair); PaneNode side = first ? all.A! : all.B!;
            return (first ? all.B! : all.A!, Find(side, Pair)!, Groups(side).Where(group => !group.Tabs.Contains(Pair) && group.Seen(Gone) != null).ToArray());
        }
    }
    private static IEnumerable<PaneNode> Groups(PaneNode node) => node.IsSplit ? Groups(node.A!).Concat(Groups(node.B!)) : new[] { node };
    // The panels that the arrangement names and this window does not hold in any dock.
    public IReadOnlyList<string> Missing => Docks.Values.Select(dock => dock.Missing).OfType<string>().Where(id => !Docks.Values.Any(dock => dock.Panels.Contains(id))).ToArray();
    public bool FocusMode { get; private set; }
    public bool PairMaximised { get; private set; }
    // The last refusal, for the frame to show; cleared by the next accepted change.
    public string? Refusal { get; private set; }
    // The side whose panel an act opened last. Where the window has no room for both side panels this one stays and the other gives
    // way (FrameFit.SidePanels). It is the window's own, and no part of an arrangement.
    public DockSide? Asked { get; private set; }
    private void Ask(DockSide side) => Asked = side;
    // Whether a side panel stays open beside the views where the window has no room for it (its pin).
    public Func<string, bool> Pinned { get; set; } = _ => false;
    public event Action? Changed;

    private bool Refuse(string reason) { Refusal = reason; Safe.Raise(Changed); return false; }
    // A change that was made. `byHand` makes the same one in the solver's arrangement; false where it has no place there, since
    // it is of panes that the window brought: these are `touched`.
    private bool Accept(Func<FrameModel, bool> byHand, Func<IEnumerable<string>>? touched = null)
    {
        Refusal = null;
        if (itself == 0 && hand != null && !byHand(hand)) hand = With(touched?.Invoke() ?? Centre.Panes());
        Settle(); Safe.Raise(Changed);
        return true;
    }

    // ----- whose change it is -----

    // A change of the layout is the solver's, unless the window says that it is its own (Itself): it shows a script, a log, a
    // preview or the steps of solving, or takes one away. While that makes the layout shown another than the solver's, `hand` is
    // the solver's: a change by hand goes to both, one of the window's to the shown one alone. A pane that the window brought is
    // the solver's once their hand moves it, or the divider beside it.
    private FrameModel? hand;
    private int itself;
    // The panes of the arrangement that was laid last, a layout's own: one that the window takes away keeps its place in
    // `hand`. Any other pane that goes leaves nothing behind, wherever the solver had put it.
    private HashSet<string> laid = new(StringComparer.Ordinal);

    // What the window does by itself. Nobody is told of it as a rearrangement, and it is no work that could be lost.
    public void Itself(Action change)
    {
        hand ??= Twin(); itself++;
        try { change(); } finally { itself--; Settle(); }
    }

    // Whether the change that is made now is one of the window's own.
    public bool ByItself => itself > 0;

    // The window shows a pane: right of the main views, or where it stands already.
    public void Bring(string pane) => Itself(() => { if (IsOpen(pane)) Activate(pane); else Drop(pane, Pair, DropZone.Right); });

    // The solver takes all that is shown as their own ("Save as").
    public void Take() { hand = null; laid = new(Centre.Panes(), StringComparer.Ordinal); }

    private void Settle() { if (itself == 0 && hand != null && hand.Plain() == Plain()) hand = null; }

    // What is shown as the solver's own arrangement, without the panes that the window brought and the hand did not touch.
    private FrameModel With(IEnumerable<string> touched)
    {
        FrameModel now = Twin();
        foreach (string pane in Centre.Panes().Except(hand!.Centre.Panes()).Except(touched).ToArray()) now.Close(pane);
        return now;
    }

    private FrameModel Twin()
    {
        var twin = new FrameModel { Centre = Centre.Clone(), PairArrangement = PairArrangement, PairRatio = PairRatio, PairPlace = PairPlace, PairPlaced = PairPlaced, FocusMode = FocusMode, PairMaximised = PairMaximised };
        foreach (var (side, dock) in Docks) { twin.Docks[side].Panels.AddRange(dock.Panels); twin.Docks[side].Open = dock.Open; twin.Docks[side].Missing = dock.Missing; }
        return twin;
    }

    public void AddDockPanel(DockSide side, string id)
    {
        if (string.IsNullOrWhiteSpace(id) || Docks.Values.Any(d => d.Panels.Contains(id))) throw J.Error(id, "empty or repeated dock panel");
        Docks[side].Panels.Add(id); hand?.AddDockPanel(side, id);
    }

    // Each dock shows one panel at a time; opening the open panel again collapses the dock.
    public bool ToggleDock(DockSide side, string id)
    {
        DockState dock = Docks[side];
        if (!dock.Panels.Contains(id)) return Refuse($"{id} is not a panel of the {side.ToString().ToLowerInvariant()} dock");
        dock.Open = dock.Open == id ? null : id;
        return Accept(own => own.ShowDock(side, dock.Open));
    }

    // An explicit open (a row that opens a panel): when the dock is folded the panel is revealed over the fold.
    public bool RevealDock(DockSide side, string id, bool folded)
    {
        if (!Docks[side].Panels.Contains(id)) return Refuse($"{id} is not a panel of the {side.ToString().ToLowerInvariant()} dock");
        if (folded) Cover(side, id); else Docks[side].Revealed = null;
        Docks[side].Open = id; Ask(side);
        return Accept(own => own.ShowDock(side, id));
    }

    // A press on a rail button: folded, it reveals the panel (the one open in the model included); otherwise, or once
    // revealed, it toggles the panel as before. `away`: the window has no room for this side's open panel beside the other
    // one. It is not on the screen, so a press shows it and closes nothing; the arrangement stays as it is.
    public bool PressRail(DockSide side, string id, bool folded, bool away = false)
    {
        DockState dock = Docks[side];
        if (!dock.Panels.Contains(id)) return Refuse($"{id} is not a panel of the {side.ToString().ToLowerInvariant()} dock");
        // K2: another layout can have opened another panel since: then this one is not shown, and the press shows it.
        if (away && dock.Shown(folded) == id) { Ask(side); Refusal = null; Safe.Raise(Changed); return true; }
        if (folded && dock.Shown(true) != id) { Ask(side); Cover(side, id); dock.Open = id; return Accept(own => own.ShowDock(side, id)); }
        dock.Revealed = null;
        if (dock.Open != id) Ask(side);
        return ToggleDock(side, id);
    }

    // Q2.1: a panel is opened over the views. There is one drawer at a time, so the one of the other side goes and does not come back
    // by itself.
    private void Cover(DockSide side, string id)
    {
        DockState dock = Docks[side];
        // A drawer that was pinned stands beside the views, and what is opened now lies over it.
        if (dock.Revealed == null || dock.Revealed != dock.Open || (dock.Open != id && Pinned(dock.Open))) dock.Beneath = dock.Open;
        foreach (DockSide other in Docks.Keys) if (other != side) Uncover(other);
        dock.Revealed = id;
    }

    // The window has room for one drawer alone, and it is the other side's.
    public void GiveWay(DockSide side) => Uncover(side);

    // It goes. A pinned panel that stood there before stands beside the views again, in the solver's arrangement too.
    private void Uncover(DockSide side)
    {
        DockState dock = Docks[side]; string? over = dock.Revealed, under = dock.Beneath;
        dock.Revealed = dock.Beneath = null;
        if (over == null || over != dock.Open || under == null || under == over || Pinned(over) || !Pinned(under)) return;
        dock.Open = under; if (hand?.Docks[side] is { } own && own.Open == over) own.Open = under;
    }

    // Q2.1: the drawer over the views closes. The arrangement keeps its panel, which a wider window shows beside the views again.
    public bool PutAway(DockSide side)
    {
        DockState dock = Docks[side];
        if (dock.Revealed == null && Asked != side) return false;
        Uncover(side); if (Asked == side) Asked = null;
        Refusal = null; Safe.Raise(Changed);
        return true;
    }

    public bool ShowDock(DockSide side, string? id)
    {
        if (id != null && !Docks[side].Panels.Contains(id)) return Refuse($"{id} is not a panel of the {side.ToString().ToLowerInvariant()} dock");
        Docks[side].Open = id;
        return Accept(own => own.ShowDock(side, id));
    }

    public bool SetPairArrangement(string arrangement, double ratio)
    {
        if (!PairArrangements.Contains(arrangement)) return Refuse("the main pair is shown side by side or stacked");
        if (!(ratio >= .2 && ratio <= .8)) return Refuse("each main view keeps at least a fifth of the pair");
        PairArrangement = arrangement; PairRatio = ratio;
        return Accept(own => own.SetPairArrangement(arrangement, ratio));
    }

    public bool SetPairPlace(string place)
    {
        if (!PairPlaces.Contains(place)) return Refuse("the main pair stands in the main place or in the corner");
        (PairPlace, PairPlaced) = (place, true);
        return Accept(own => own.SetPairPlace(place));
    }

    // Maximising either main view maximises the pair; focus mode keeps only the pair (ADR-D01.36).
    public bool SetPairMaximised(bool on) { PairMaximised = on; return Accept(own => own.SetPairMaximised(on)); }
    public bool SetFocusMode(bool on) { FocusMode = on; return Accept(own => own.SetFocusMode(on)); }
    public bool OnlyPairShown => FocusMode || PairMaximised;
    // The least width of the two main views together, as they are arranged.
    public int PairLeast => PairArrangement == "side" ? 2 * FrameFit.MinViewWidth + FrameFit.Divider : FrameFit.MinViewWidth;
    // The least width of what stands between the side panels, where a free pane has at least `pane`.
    public int CentreLeast(int pane, int pair) => OnlyPairShown ? pair
        : Corner is { } corner ? corner.Work.Least(pane, pair, FrameFit.Divider) + FrameFit.Divider + Math.Max(FrameFit.MinViewWidth, corner.Under.Count > 0 ? pane : 0)
        : Centre.Least(pane, pair, FrameFit.Divider);

    private static PaneNode? Find(PaneNode node, string pane) =>
        node.IsSplit ? Find(node.A!, pane) ?? Find(node.B!, pane) : node.Tabs.Contains(pane) ? node : null;

    private static PaneNode? Without(PaneNode node, string pane)
    {
        if (!node.IsSplit)
        {
            if (!node.Tabs.Remove(pane)) return node;
            node.Active = Math.Clamp(node.Active, 0, Math.Max(0, node.Tabs.Count - 1));
            return node.Tabs.Count == 0 ? null : node;
        }
        PaneNode? a = Without(node.A!, pane), b = Without(node.B!, pane);
        if (a == null) return b;
        if (b == null) return a;
        node.A = a; node.B = b;
        return node;
    }

    private static bool Replace(PaneNode node, PaneNode target, PaneNode with)
    {
        if (!node.IsSplit) return false;
        if (ReferenceEquals(node.A, target)) { node.A = with; return true; }
        if (ReferenceEquals(node.B, target)) { node.B = with; return true; }
        return Replace(node.A!, target, with) || Replace(node.B!, target, with);
    }

    // ADR-D03.3: why a drop would be refused, or null, without making it: a drag says so before the release.
    public string? DropReason(string pane, string target, DropZone zone) =>
        pane == Pair ? "the main pair stays where the workspace puts it; arrange other panes around it"
        : pane == target ? "a pane cannot be dropped on itself"
        : Find(Centre, target) == null ? $"{target} is not open"
        : zone == DropZone.Tab && target == Pair ? "a tab here would hide the Global and Local views; drop beside the pair instead"
        : CentreReason(Dropped(pane, target, zone), DropGives);

    // ADR-D03.6: the one check of a whole centre, on every route that gives the frame one: a stored arrangement
    // (Apply: a script, a preview, a load, an import, an undo), and a drag or a keyboard move, as the layout it
    // would give (the outside review's A-9: a drop published its centre unchecked). The reason, or null.
    public const string StoredGives = "the stored arrangement", DropGives = "the layout the drop would give", MoveGives = "the layout the move would give";
    private static string? CentreReason(PaneNode centre, string what)
    {
        string[] panes = centre.Panes().ToArray();
        if (panes.Distinct().Count() != panes.Length) return what + " opens a pane twice";
        PaneNode? pairGroup = Find(centre, Pair);
        if (pairGroup == null) return what + " leaves out the Global and Local views";
        if (pairGroup.Tabs.Count != 1) return what + " tabs a pane over the Global and Local views";
        return null;
    }

    // The centre a drop would give; DropReason's own lines hold before it is asked. The frame's centre is not touched.
    private PaneNode Dropped(string pane, string target, DropZone zone)
    {
        PaneNode centre = Centre.Clone();
        centre = Without(centre, pane) ?? PaneNode.Group(Pair);
        PaneNode group = Find(centre, target)!;
        if (zone == DropZone.Tab) { group.Tabs.Add(pane); group.Active = group.Tabs.Count - 1; }
        else
        {
            PaneNode added = PaneNode.Group(pane);
            bool first = zone is DropZone.Left or DropZone.Top;
            PaneNode split = PaneNode.Split(zone is DropZone.Left or DropZone.Right, first ? .4 : .6, first ? added : group, first ? group : added);
            if (ReferenceEquals(centre, group)) centre = split; else Replace(centre, group, split);
        }
        return centre;
    }

    // ADR-D03.3: the free pane the solver opened, activated or moved last. "Move pane" moves it where it names none.
    // It is not part of a stored arrangement.
    public string? LastFree { get; private set; }
    // How often a pane was brought or chosen: the one that is brought again is wanted again.
    public int Brought { get; private set; }

    // Opens a pane, or moves an open one, beside or into the group that holds the target pane.
    public bool Drop(string pane, string target, DropZone zone)
    {
        if (string.IsNullOrWhiteSpace(pane)) throw J.Error("pane", "empty pane id");
        if (DropReason(pane, target, zone) is { } reason) return Refuse(reason);
        LastFree = pane; Brought++;
        Centre = Dropped(pane, target, zone);
        return Accept(own => own.Drop(pane, target, zone), () => new[] { pane, target });
    }

    // ADR-D03.3: "Move pane", the keyboard's move. The pane goes to that edge of the centre, alone and across its
    // whole side. The locked pair moves this way and by a layout value, and by nothing else. The side that holds
    // the pair keeps the larger share.
    public const double MovedShare = .4;
    public string? EdgeReason(string pane, DropZone zone) =>
        zone == DropZone.Tab ? "a pane moves to an edge: left, right, up or down"
        : Find(Centre, pane) == null ? $"{pane} is not open"
        : !Centre.IsSplit && Centre.Tabs.Count == 1 ? "no other pane is open: the views fill the centre"
        : CentreReason(Moved(pane, zone), MoveGives);

    // The centre the keyboard's move would give; EdgeReason's own lines hold before it is asked.
    private PaneNode Moved(string pane, DropZone zone)
    {
        PaneNode rest = Without(Centre.Clone(), pane)!, moved = PaneNode.Group(pane);
        bool first = zone is DropZone.Left or DropZone.Top;
        double share = pane == Pair ? 1 - MovedShare : MovedShare;
        return PaneNode.Split(zone is DropZone.Left or DropZone.Right, first ? share : 1 - share, first ? moved : rest, first ? rest : moved);
    }

    public bool MoveToEdge(string pane, DropZone zone)
    {
        if (string.IsNullOrWhiteSpace(pane)) throw J.Error("pane", "empty pane id");
        if (EdgeReason(pane, zone) is { } reason) return Refuse(reason);
        Centre = Moved(pane, zone);
        if (pane != Pair) LastFree = pane;
        return Accept(own => own.MoveToEdge(pane, zone), () => pane == Pair ? Centre.Panes() : new[] { pane });
    }

    public bool Close(string pane)
    {
        if (pane == Pair) return Refuse("the Global and Local views cannot be closed");
        if (Find(Centre, pane) == null) return Refuse($"{pane} is not open");
        Centre = Without(Centre.Clone(), pane) ?? PaneNode.Group(Pair);
        if (LastFree == pane) LastFree = null;
        bool Goes(FrameModel own) => !own.IsOpen(pane) || own.Close(pane);
        if (itself > 0 && !laid.Contains(pane)) Goes(hand!);
        return Accept(Goes);
    }

    public bool Activate(string pane)
    {
        PaneNode? group = Find(Centre, pane);
        if (group == null) return Refuse($"{pane} is not open");
        int at = group.Tabs.IndexOf(pane); bool shown = group.Active == at;
        group.Active = at;
        if (pane != Pair) { LastFree = pane; Brought++; }
        return Accept(own => shown || !own.IsOpen(pane) || own.Activate(pane));
    }

    // Dragging a splitter: the ratio is kept inside the range a stored arrangement accepts.
    public bool Resize(PaneNode split, double ratio)
    {
        if (!split.IsSplit || !Contains(Centre, split)) return Refuse("that splitter is not part of the arrangement");
        split.Ratio = Math.Clamp(ratio, .1, .9);
        return Accept(own => Between(own.Centre, split) is { } its && own.Resize(its, ratio),
            () => new[] { split.A!, split.B! }.Where(side => !side.Panes().Any(hand!.IsOpen)).SelectMany(side => side.Panes()));
    }

    // The split of another centre that stands between the same panes, of those that it has. Null where a side has none of them.
    private static PaneNode? Between(PaneNode centre, PaneNode split)
    {
        string[] a = centre.Panes().Intersect(split.A!.Panes()).ToArray(), b = centre.Panes().Intersect(split.B!.Panes()).ToArray();
        if (a.Length == 0 || b.Length == 0) return null;
        for (PaneNode at = centre; at.IsSplit;)
        {
            string[] first = at.A!.Panes().ToArray();
            if (a.All(first.Contains) && !b.Any(first.Contains)) return at.Horizontal == split.Horizontal ? at : null;
            bool within = a.Concat(b).All(first.Contains);
            if (!within && a.Concat(b).Any(first.Contains)) return null;
            at = within ? at.A! : at.B!;
        }
        return null;
    }

    private static bool Contains(PaneNode node, PaneNode target) =>
        ReferenceEquals(node, target) || node.IsSplit && (Contains(node.A!, target) || Contains(node.B!, target));

    public bool IsOpen(string pane) => Find(Centre, pane) != null;

    // ----- stored form: a workspace, the session's layout and each layout-history step -----

    // The arrangement that is shown, with the solver's beside it where the window's own changes made the two differ: what comes
    // back from it is the same in both. Everything in this window keeps a layout in this form.
    // While the window makes a change that turns out to be none, the two are the same, and it stays the arrangement that it was.
    public string Store() => Text(hand is { } own && own.Plain() != Plain() ? own : null);
    // The solver's part of an arrangement in this form.
    public static string ArrangedIn(string stored)
    {
        using JsonDocument d = J.Parse(stored);
        return d.RootElement.TryGetProperty(ByHand, out JsonElement own) ? own.GetRawText() : stored;
    }
    // Whether two stored arrangements say the same, however they are written.
    public static bool Same(string a, string b)
    {
        if (a == b) return true;
        try { using JsonDocument one = J.Parse(a), two = J.Parse(b); return Same(one.RootElement, two.RootElement); } catch (JsonException) { return false; }
    }
    // .NET has this from version 9 on; the product is built for 8.
    private static bool Same(JsonElement a, JsonElement b) => a.ValueKind == b.ValueKind && a.ValueKind switch
    {
        JsonValueKind.Object => a.EnumerateObject().Count() == b.EnumerateObject().Count() && a.EnumerateObject().All(one => b.TryGetProperty(one.Name, out JsonElement other) && Same(one.Value, other)),
        JsonValueKind.Array => a.GetArrayLength() == b.GetArrayLength() && a.EnumerateArray().Zip(b.EnumerateArray()).All(pair => Same(pair.First, pair.Second)),
        JsonValueKind.Number => a.GetDouble().Equals(b.GetDouble()),
        JsonValueKind.String => a.GetString() == b.GetString(),
        _ => true,
    };
    // The arrangement that is shown, whoever made it.
    public string Plain() => Text(null);
    // The arrangement as the solver's hand left it: what is told as rearranged, and what is written to a file.
    public string Arranged() => (hand ?? this).Plain();
    public const string ByHand = "hand";

    private string Text(FrameModel? beside)
    {
        using var memory = new MemoryStream();
        using (var w = new Utf8JsonWriter(memory, new JsonWriterOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping }))
        {
            w.WriteStartObject();
            w.WriteStartObject("docks");
            foreach (var dock in Docks) { if ((dock.Value.Open ?? dock.Value.Missing) is not { } panel) w.WriteNull(Name(dock.Key)); else w.WriteString(Name(dock.Key), panel); }
            w.WriteEndObject();
            w.WriteStartObject("pair"); w.WriteString("arrangement", PairArrangement); w.WriteNumber("ratio", PairRatio);
            // Only where it is said: every arrangement from before has no such key, and a build that knows none of it still reads the others.
            if (PairPlaced) w.WriteString("place", PairPlace);
            w.WriteEndObject();
            w.WriteBoolean("focus", FocusMode);
            w.WritePropertyName("centre"); Write(w, Centre);
            if (beside != null) { w.WritePropertyName(ByHand); w.WriteRawValue(beside.Plain()); }
            w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(memory.ToArray());
    }

    private static string Name(DockSide side) => side.ToString().ToLowerInvariant();

    private static void Write(Utf8JsonWriter w, PaneNode node)
    {
        w.WriteStartObject();
        if (node.IsSplit)
        {
            w.WriteString("split", node.Horizontal ? "horizontal" : "vertical"); w.WriteNumber("ratio", node.Ratio);
            w.WritePropertyName("a"); Write(w, node.A!); w.WritePropertyName("b"); Write(w, node.B!);
        }
        else
        {
            w.WriteStartArray("tabs"); foreach (string tab in node.Tabs) w.WriteStringValue(tab); w.WriteEndArray();
            w.WriteNumber("active", node.Active);
        }
        w.WriteEndObject();
    }

    // Applies a stored arrangement. A dock panel this build does not have is left closed; a centre that breaks
    // the locked-pair rule is refused whole and the current arrangement stays.
    public bool Apply(string stored) => Put(stored, false, true);

    // The same, with the maximised pair as a step of the layout history had it (LayoutTracker.ApplyPanes): no stored
    // arrangement holds it, so every other caller leaves the pair unmaximised. A step is no layout that is laid.
    public bool Apply(string stored, bool maximised) => Put(stored, maximised, false);

    private bool Put(string stored, bool maximised, bool lays)
    {
        string? byHand = null;
        PaneNode centre; string arrangement; string? place = null; double ratio; bool focus;
        var open = new Dictionary<DockSide, string?>();
        try
        {
            using JsonDocument d = J.Parse(stored);
            JsonElement root = d.RootElement;
            if (root.ValueKind == JsonValueKind.Object && root.TryGetProperty(ByHand, out JsonElement beside))
            {
                J.Keys(root, "arrangement", "docks", "pair", "focus", "centre", ByHand);
                byHand = beside.GetRawText();
            }
            else J.Keys(root, "arrangement", "docks", "pair", "focus", "centre");
            JsonElement docks = root.GetProperty("docks"); J.Keys(docks, "docks", "left", "right", "bottom");
            foreach (DockSide side in Docks.Keys)
            {
                JsonElement value = docks.GetProperty(Name(side));
                open[side] = value.ValueKind == JsonValueKind.Null ? null : J.String(value, Name(side));
            }
            JsonElement pair = root.GetProperty("pair"); if (pair.ValueKind == JsonValueKind.Object && pair.TryGetProperty("place", out JsonElement stands)) { J.Keys(pair, "pair", "arrangement", "ratio", "place"); place = J.String(stands, "place"); }
            else J.Keys(pair, "pair", "arrangement", "ratio");
            arrangement = J.Text(pair, "arrangement"); ratio = J.Number(pair.GetProperty("ratio"), "ratio");
            JsonElement f = root.GetProperty("focus");
            if (f.ValueKind is not (JsonValueKind.True or JsonValueKind.False)) throw J.Error("focus", "expected true or false");
            focus = f.GetBoolean();
            centre = Read(root.GetProperty("centre"));
        }
        catch (Exception ex) when (ex is FormatException or JsonException or KeyNotFoundException) { return Refuse("the stored arrangement cannot be read: " + ex.Message); }
        if (CentreReason(centre, StoredGives) is { } broken) return Refuse(broken);
        if (!PairArrangements.Contains(arrangement) || !(ratio >= .2 && ratio <= .8)) return Refuse("the stored arrangement gives a main view less than a fifth of the pair");
        if (place != null && !PairPlaces.Contains(place)) return Refuse("the stored arrangement puts the main pair where it cannot stand");
        foreach (DockSide side in Docks.Keys)
        {
            bool held = open[side] is not { } id || Docks[side].Panels.Contains(id);
            Docks[side].Open = held ? open[side] : null; Docks[side].Missing = held ? null : open[side];
        }
        Centre = centre; PairArrangement = arrangement; PairRatio = ratio; (PairPlace, PairPlaced) = (place ?? PairPlaces[0], place != null); FocusMode = focus; PairMaximised = maximised;
        FrameModel? own = null;
        if (itself == 0 && byHand != null) { own = Twin(); if (!own.Put(byHand, maximised, false)) own = null; }
        if (itself == 0) hand = own;
        if (lays) laid = new((hand ?? this).Centre.Panes(), StringComparer.Ordinal);
        return Accept(_ => true);
    }

    private static PaneNode Read(JsonElement value)
    {
        if (value.ValueKind == JsonValueKind.Object && value.TryGetProperty("split", out _))
        {
            J.Keys(value, "split", "split", "ratio", "a", "b");
            string kind = J.Text(value, "split");
            double ratio = J.Number(value.GetProperty("ratio"), "ratio");
            if ((kind != "horizontal" && kind != "vertical") || !(ratio >= .1 && ratio <= .9)) throw J.Error("split", "expected horizontal or vertical and a ratio in 0.1..0.9");
            return PaneNode.Split(kind == "horizontal", ratio, Read(value.GetProperty("a")), Read(value.GetProperty("b")));
        }
        J.Keys(value, "tabs", "tabs", "active");
        PaneNode node = PaneNode.Group(J.Strings(value.GetProperty("tabs"), "tabs"));
        if (!value.GetProperty("active").TryGetInt32(out int active) || active < 0 || active >= node.Tabs.Count) throw J.Error("active", "not a tab of its group");
        node.Active = active;
        return node;
    }
}

// A main view's status line (ADR-D01.45): the hovered element, its gestures and the set and effective values,
// under a capped length. The hovered element is kept longest; gestures are dropped from the end first.
public static class StatusLine
{
    public const int Cap = 96;
    public const string Separator = "  ·  ";
    // ADR-D03 C5 (D03-F-02 part): the hovered sticker's name, in the inspector's own words (PieceInspection.Line on the
    // base terms): its piece, its sticker and its cell, or off the lattice.
    public static string PickName(uint piece, uint sticker, int? cell) => new PieceInspection(piece, sticker, cell, false, null).Line;

    // What the head of a view's status line names: the host's own word for the view when it gives one (a view not
    // drawn), else the element under the pointer, else nothing (Compose then says "nothing hovered").
    public static string? Hovered(string? host, string? picked) => !string.IsNullOrWhiteSpace(host) ? host : picked;

    public static string Compose(string? hovered, IReadOnlyList<string> gestures, string? values, int cap = Cap)
    {
        if (cap < 8) throw J.Error("cap", "a status line needs at least 8 characters");
        string head = string.IsNullOrWhiteSpace(hovered) ? "nothing hovered" : hovered!;
        for (int kept = gestures.Count; kept >= 0; kept--)
        {
            var parts = new List<string> { head }; parts.AddRange(gestures.Take(kept));
            if (!string.IsNullOrWhiteSpace(values)) parts.Add(values!);
            string line = string.Join(Separator, parts);
            if (line.Length <= cap) return line;
        }
        return head.Length <= cap ? head : head.Substring(0, cap - 1) + "…";
    }
}

public sealed record IconEntry(string Glyph, string Fallback);

// The icons the chrome uses, by meaning (ADR-D01.52): each names a glyph of the installed icon font and the
// short text shown when that font is missing.
public sealed class IconSet
{
    public string Font { get; }
    public string Codepoints { get; }
    public IReadOnlyDictionary<string, IconEntry> Icons { get; }

    public static IconSet Load(string path) => Parse(File.ReadAllText(path));
    public static IconSet Parse(string text)
    {
        using JsonDocument d = J.Parse(text);
        JsonElement root = J.Root(d, "magic600-design-icons", "font", "codepoints", "icons");
        string font = J.Text(root, "font"), codepoints = J.Text(root, "codepoints");
        foreach (string path in new[] { font, codepoints })
            if (path.Contains("..", StringComparison.Ordinal) || path.Contains('\\') || path.StartsWith('/') || path.Contains(':')) throw J.Error("icons", "relative paths with forward slashes required");
        if (!font.EndsWith(".woff2", StringComparison.Ordinal) || !codepoints.EndsWith(".json", StringComparison.Ordinal)) throw J.Error("icons", "a .woff2 font and a .json codepoint table required");
        var icons = new SortedDictionary<string, IconEntry>(StringComparer.Ordinal);
        foreach (JsonProperty p in J.Map(root.GetProperty("icons"), "icons"))
        {
            J.Keys(p.Value, p.Name, "glyph", "fallback");
            string glyph = J.Text(p.Value, "glyph"), fallback = J.Text(p.Value, "fallback");
            if (fallback.Length is 0 or > 2 || fallback.Any(c => c > 126 || c < 33)) throw J.Error(p.Name, "a fallback of one or two ASCII characters required");
            icons.Add(p.Name, new IconEntry(glyph, fallback));
        }
        if (icons.Count == 0) throw J.Error("icons", "at least one icon required");
        return new IconSet(font, codepoints, icons);
    }

    private IconSet(string font, string codepoints, IReadOnlyDictionary<string, IconEntry> icons) { Font = font; Codepoints = codepoints; Icons = icons; }
}

// The shipped workspace presets (ADR-D01.38): the four rooms, Solve, Write, Research and Review, and the lessons. The id of Review ends
// in a hyphen, which no layout that a solver saved has (LayoutKeeps.FileId): theirs may have its name, and neither hides the other.
public sealed class WorkspaceSet
{
    public IReadOnlyList<string> Order { get; }
    public IReadOnlyDictionary<string, string> Stored { get; }
    public IReadOnlyDictionary<string, string> Names { get; }
    // K2 gap package 8a: a layout with "bar": false has no tab in the bar while another one is shown: the Gallery, a page of the
    // program's own parts. Only the program's file says it, so the frame asks the set that the program ships.
    public bool InBar(string id) => !unlisted.Contains(id);
    private readonly IReadOnlySet<string> unlisted;
    // K2: the page of the program's own parts (Gallery.cs), which Look Lab and the sample have and a solver's start does not.
    public const string Parts = "gallery";
    // The same layouts without this one.
    public WorkspaceSet Without(string id) => new(Order.Where(one => one != id).ToList(), Stored.Where(one => one.Key != id).ToDictionary(one => one.Key, one => one.Value, StringComparer.Ordinal),
        Names.Where(one => one.Key != id).ToDictionary(one => one.Key, one => one.Value, StringComparer.Ordinal), unlisted.Where(one => one != id).ToHashSet(StringComparer.Ordinal));
    // Whether a stored arrangement has this pane. It holds no text but the names of panes and panels.
    public static bool Holds(string? arrangement, string pane) => arrangement?.Contains('"' + pane + '"', StringComparison.Ordinal) == true;

    public static WorkspaceSet Load(string path) => Parse(File.ReadAllText(path));
    public static WorkspaceSet Parse(string text)
    {
        using JsonDocument d = J.Parse(text);
        JsonElement root = J.Root(d, "magic600-design-workspaces", "workspaces");
        var order = new List<string>(); var stored = new Dictionary<string, string>(StringComparer.Ordinal); var names = new Dictionary<string, string>(StringComparer.Ordinal); var unlisted = new HashSet<string>(StringComparer.Ordinal);
        if (root.GetProperty("workspaces").ValueKind != JsonValueKind.Array) throw J.Error("workspaces", "expected a list");
        foreach (JsonElement w in root.GetProperty("workspaces").EnumerateArray())
        {
            JsonElement bar = default; bool says = w.ValueKind == JsonValueKind.Object && w.TryGetProperty("bar", out bar);
            J.Keys(w, "workspace", says ? new[] { "id", "name", "arrangement", "bar" } : new[] { "id", "name", "arrangement" });
            string id = J.Text(w, "id");
            if (says && bar.ValueKind is not (JsonValueKind.True or JsonValueKind.False)) throw J.Error(id, "bar is true or false");
            if (bar.ValueKind == JsonValueKind.False) unlisted.Add(id);
            if (!stored.TryAdd(id, w.GetProperty("arrangement").GetRawText())) throw J.Error(id, "repeated workspace");
            names.Add(id, J.Text(w, "name")); order.Add(id);
            var probe = new FrameModel();
            foreach (DockSide side in probe.Docks.Keys) probe.AddDockPanel(side, "probe." + side);
            // A preset must be a legal arrangement whatever panels the host adds.
            if (!probe.Apply(stored[id])) throw J.Error(id, probe.Refusal!);
        }
        if (order.Count == 0) throw J.Error("workspaces", "at least one workspace required");
        return new WorkspaceSet(order, stored, names, unlisted);
    }

    private WorkspaceSet(List<string> order, Dictionary<string, string> stored, Dictionary<string, string> names, HashSet<string> unlisted)
    {
        Order = order.AsReadOnly(); Stored = stored; Names = names; this.unlisted = unlisted;
    }
}

// ADR-D03 C6 (D03-P-11, ADR-D01.5): the shell's input echo (route B check B1) names its two colours. The echo shows
// with D02 off and in a bare window with no chrome and no theme, and measured runs and their screenshots depend on its
// look, so its values are fixed here, exactly the values it has always drawn: a black backdrop at 0.75 and white text.
public static class EchoColours
{
    public const string Backdrop = "echo.backdrop", Text = "echo.text";

    public static (Rgb Colour, float Alpha) Of(string name) => name switch
    {
        Backdrop => (new Rgb(0, 0, 0), 0.75f),
        Text => (new Rgb(1, 1, 1), 1f),
        _ => throw new ArgumentOutOfRangeException(nameof(name), name, "the echo has no colour of this name"),
    };
}

// ADR-D03 fix (the LV3 card's view.residuals; reduced run's finding): the orbit whose residuals the row shows by
// opening its rail cell in place: the working orbit with no argument, else the orbit named (O07 or 7). An orbit outside
// the atlas is refused with the words the strip's orbit switch already uses (SolvingDemo.SwitchOrbit).
public static class ResidualsView
{
    public const string Row = "view.residuals";
    public const string NoOrbit = "it needs an orbit from O00 to O34";

    public static int? Orbit(int working, string? argument)
    {
        if (argument == null) return working;
        string named = argument.Trim();
        if (named.StartsWith('O')) named = named.Substring(1);
        return int.TryParse(named, System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int orbit)
            && orbit >= 0 && orbit < OrbitAtlas.Count ? orbit : null;
    }

    public static string? ArgumentReason(string? argument) => Orbit(0, argument) == null ? NoOrbit : null;
}
