using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The frame by a style's floor plans (K0, steps 4 and 5; ADR-D01.85). In the style `plain`, which is also the look of safe mode, the parts stand
// as the solver arranged them (Arranged, in ChromeFrame.cs). In a style with plans of its own the plan of the room says where each part stands:
// one seat has one control for as long as the style is on, and a part changes its parent only when it changes its seat.
public sealed partial class ChromeFrame
{
    // The plans and the layers of a style that is on, from the host. Null plans: the frame stands as it is arranged.
    public Func<IPartStyle, PlanSet?>? PlansOf { get; set; }
    public Func<IPartStyle, StyleLayers?>? LayersOf { get; set; }
    // Safe mode: `plain`, whatever style is chosen, and no layer.
    private bool safeLook;
    public bool SafeLook { get => safeLook; set { if (safeLook == value) return; safeLook = value; StyleChanged(); } }
    // Whether the Jumble puzzle is open, which has plans of its own.
    private bool jumbling;
    public bool Jumbling { get => jumbling; set { if (jumbling == value) return; jumbling = value; if (plans != null) dirty = true; } }
    // Which parts have come (the pace of ADR-D01.87). Null: every part is there from the start.
    private Needs? needs;
    public Needs? Needs { get => needs; set { if (needs != null) needs.Changed -= NeedsChanged; needs = value; if (needs != null) { foreach (IPartControl part in brought.Values) needs.Put(part); needs.Changed += NeedsChanged; } NeedsChanged(); } }
    private void NeedsChanged() { if (plans != null) dirty = true; }

    public Room Room => Rooms.Of(Workspace) ?? Room.Solve;
    public Seating Seating { get; } = new();
    public PartForms Forms { get; } = new();
    // Where everything stands in a style with plans, or null in `plain`.
    public Places? Places { get; private set; }

    private PlanSet? plans;
    private readonly PlanChoice planChoice = new();
    private readonly Dictionary<string, SeatBox> boxes = new(StringComparer.Ordinal);
    private Control? seats;
    private readonly LayerPlace below = new("StyleBelow", false), above = new("StyleAbove", true);
    // Until when a window whose edge is dragged keeps its arrangement: a moment after its size was another one last.
    private double settles;

    // The frame puts `plain` where no style stands, and follows its own tokens with it.
    private void Dress() { if (!PartStyles.Stands || PartStyles.Now is PlainStyle) PartStyles.Put(new PlainStyle(Tokens, Motions)); }

    private void StyleChanged()
    {
        PlanSet? next = safeLook || !PartStyles.Stands || PartStyles.Now is PlainStyle ? null : PlansOf?.Invoke(PartStyles.Now);
        if (next == null && plans == null) return;
        plans = next; StyleLayers layers = (next == null ? null : LayersOf?.Invoke(PartStyles.Now)) ?? StyleLayers.None;
        below.Take(layers.Below); above.Take(layers.Above); dirty = true;
    }

    // Something happened in the solve: the style says what plays, and its layers play it.
    public void Happened(in SolveEvent of)
    {
        if (plans == null) return;
        Play play = PartStyles.Now.Play(of); SolveEvent told = of;
        foreach (LayerPlace place in new[] { below, above }) if (place.Layer is { } layer) Safe.Raise(() => layer.Happened(told, play));
    }

    // ----- parts -----

    // The parts that packages brought (Put), by the name that the frame holds them under.
    private readonly Dictionary<string, IPartControl> brought = new(StringComparer.Ordinal);
    private readonly HashSet<string> shown = new(StringComparer.Ordinal);

    // A part of the window. Where today's window has a panel or a pane for it already, it takes that one's place; else it stands where its seat
    // is in a frame that is arranged: beside, under, or as a pane. Its name in a stored arrangement is that of the panel, or its own id.
    public void Put(IPartControl part, string? glyph = null)
    {
        PartKind kind = Parts.Of(part.Id) ?? throw new ArgumentException("no part is named " + part.Id);
        string? name = dockPanels.Select(panel => panel.Id).Concat(panes.Keys).FirstOrDefault(id => Parts.OfStored(id) == part.Id);
        if (name != null && brought.ContainsKey(name)) throw new ArgumentException(part.Id + " is in the window already");
        if (name != null) SetContent(name, part.Body);
        else if (SideOf(kind.Seat) is { } side) AddDockPanel(side, name = part.Id, kind.Name, glyph ?? "panel." + part.Id, part.Body);
        else AddPane(name = part.Id, kind.Name, part.Body);
        brought[name] = part; needs?.Put(part); part.Changed += () => { if (plans != null) dirty = true; };
    }

    internal static DockSide? SideOf(string seat) => seat switch { Seats.Lookup => DockSide.Left, Seats.Aside or Seats.Hand => DockSide.Right, Seats.Under => DockSide.Bottom, _ => null };
    private static string SeatOf(DockSide side) => side switch { DockSide.Left => Seats.Lookup, DockSide.Right => Seats.Aside, _ => Seats.Under };

    // What the frame itself is handed and has no id among the parts.
    private const string TopPart = "frame.top", DocumentsPart = "frame.documents", SeamPart = "frame.seam", LocalPart = "frame.local";

    // Every part that the window has now: its id, the seat that it belongs to, its name and its control. Of several panels of one part the first
    // has the part's id, and the others their own names.
    private List<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)> Standing()
    {
        var all = new List<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)>();
        void Own(string id, string home, string title, Control? body) { if (body != null) all.Add((id, home, title, null, () => body)); }
        Own(Parts.Global, Seats.Views, "Global", Global); Own(Parts.Local, Seats.Views, "Local", Local); Own(Parts.Bar, Seats.Bar, "Top bar", topBar); Own(Parts.Keys, Seats.Keys, "Keys", KeyCaps);
        Own(Parts.Commit, Seats.Aside, "Commit", strip); Own(Parts.Rail, Seats.Over, "Orbits", pairHead); Own(TopPart, Seats.Over, "Puzzle", topStrip); Own(DocumentsPart, Seats.Over, "Documents", documentRow);
        Own(SeamPart, Seats.Aside, "Relations", seam); Own(LocalPart, Seats.Aside, "Local's numbers", LocalApart ? localContent : null); Own(Parts.Tools, Seats.Tools, "Tools", tools);
        void Held(string stored, string home, string title, Func<Control?> body)
        {
            string id = Parts.OfStored(stored) is { } part && all.All(one => one.Id != part) ? part : stored;
            all.Add((id, id != stored || Parts.Knows(id) ? Parts.Of(id)!.Seat : home, title, stored, body));
        }
        foreach (DockPanel panel in dockPanels) Held(panel.Id, SeatOf(panel.Side), panel.Title, () => panel.Content);
        foreach (Pane pane in panes.Values) Held(pane.Id, Seats.Page, pane.Title, () => pane.Content);
        return all;
    }

    // The control that a rebuild may take out of its place, and whether whatever has the keyboard in it keeps it (PartKeep).
    private IEnumerable<(Control Body, bool All)> Bodies() =>
        dockPanels.Select(panel => ((Control)panel.Content, true)).Concat(panes.Values.Select(pane => (pane.Content, false)))
            .Concat(new[] { strip, topStrip, seam, pairHead, documentRow, localContent, globalContent }.OfType<Control>().Select(body => (body, false)));

    private bool LocalApart => OpenGround && LocalDrawn;

    // The way to a part that is not on the screen, until the tools are a part of their own: a button for each panel and pane.
    private readonly HFlowContainer tools = new() { Name = "SeatTools" };
    private string listed = "";
    private void ListTools()
    {
        var all = dockPanels.Select(panel => (panel.Id, panel.Title)).Concat(panes.Values.Select(pane => (pane.Id, pane.Title))).ToArray();
        string now = Tokens.Density + "|" + string.Join("|", all.Select(one => one.Id + "=" + one.Title)); if (now == listed) return;
        listed = now; foreach (Node old in tools.GetChildren()) { tools.RemoveChild(old); old.QueueFree(); }
        foreach (var (id, title) in all) { Button open = ChromeWidgets.Tool(title, title); open.Name = "SeatTool_" + id.Replace('.', '_'); open.Pressed += () => ShowStored(id); tools.AddChild(open); }
    }

    /// <summary>Whether a point of the window is on an open drawer of a seat, whatever view lies beneath it.</summary>
    private bool OnSeatDrawer(Vector2 window) => plans != null && Seating.Drawer != null && Seating.Now.FirstOrDefault(seat => seat.Drawer && seat.Open) is { } open && boxes.TryGetValue(open.Key, out SeatBox? box) && box.IsVisibleInTree() && box.GetGlobalRect().HasPoint(Inside(window));

    // ----- the plan -----

    private void Planned(PlanSet set)
    {
        Vector2 size = Window is { X: > 0, Y: > 0 } real ? real : new Vector2(1280, 720);
        var window = root as Container;
        if (seats == null || window == null)
        {
            window = new PanelContainer { Name = "PlannedWindow", ThemeTypeVariation = OpenGround ? "FrameOpen" : "FrameGround" }; root = window; AddChild(window); MoveChild(window, 0); window.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
            if (OpenGround) window.AddChild(new GroundMask(this));
            seats = new Control { Name = "Seats", MouseFilter = MouseFilterEnum.Ignore }; window.AddChild(below); window.AddChild(seats); window.AddChild(above);
        }
        // The ground of a window that shows no picture of the core has a margin for what is arranged in it; a plan has the whole window.
        if (!OpenGround) { var whole = (StyleBox)Theme.GetStylebox("panel", "FrameGround").Duplicate(); whole.ContentMarginLeft = whole.ContentMarginRight = whole.ContentMarginTop = whole.ContentMarginBottom = 0; window.AddThemeStyleboxOverride("panel", whole); }
        ViewFrame wasGlobal = Global, wasLocal = Local; Control? wasBar = boxes.Values.FirstOrDefault(box => box.Part == Parts.Bar)?.Held; paneScrolls.Clear(); localLayout = null; pairWant = () => 0;
        // What lies in Local's slot under a picture of the core is a part of its own here (LocalPart); else the content is the picture itself.
        TopBar(); Global = View("Global", globalContent); Local = View("Local", LocalApart ? new Control { MouseFilter = MouseFilterEnum.Pass } : localContent); Global.Bare = Local.Bare = true; WireViews(OpenGround, LocalApart); ListTools();
        if (window.GetNodeOrNull("BandPlace") is { } bandWas) { ChromeWidgets.Detach(band); ChromeWidgets.Detach(bandWas); bandWas.QueueFree(); }

        var standing = Standing().Where(one => needs?.Waits(one.Id) != true).ToList(); var ids = standing.ToDictionary(one => one.Id, StringComparer.Ordinal);
        foreach (string gone in Seating.Now.SelectMany(seat => seat.Parts).Where(part => !ids.ContainsKey(part)).ToArray()) Seating.Remove(gone);
        foreach (var one in standing) if (!Seating.Has(one.Id)) Seating.Put(one.Id, one.Home);
        FloorPlan plan = set.Of(Room, jumbling); var space = new PlanWindow((int)size.X, (int)size.Y, Tokens.DisplayScale);
        planChoice.Take(set, plan, space, settles > 0, null, Seating.Has); Places = set.Lay(planChoice.Stands!, space, PartStyles.Now, Seating.Has); Seating.Take(Places); FollowModel(standing);

        // First each seat that is gone gives its part back, then each part that has another seat goes there; the others are not touched.
        foreach (string key in boxes.Keys.Where(key => Seating.Now.All(seat => seat.Key != key)).ToArray()) { boxes[key].Hold(null, null); boxes[key].QueueFree(); seats.RemoveChild(boxes[key]); boxes.Remove(key); }
        int order = 0;
        foreach (SeatNow seat in Seating.Now.OrderBy(seat => seat.Place.Z))
        {
            if (!boxes.TryGetValue(seat.Key, out SeatBox? box))
                seats.AddChild(boxes[seat.Key] = box = new SeatBox(seat.Key, Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer && seat.Place.Seat.Id != Seats.Third, ShowPart, CloseSeat));
            Pane? pane = seat.Front != null && ids[seat.Front].Stored is { } stored && panes.TryGetValue(stored, out Pane? found) ? found : null;
            box.Hold(seat.Front, seat.Front == null || !seat.Open ? null : ids[seat.Front].Body()); box.Lay(seat, seat.Place.At, part => ids[part].Title, OpenGround && (pane?.Openings != null || !seat.Drawer && Places.Views.Any(view => view.At.Overlaps(seat.Place.At))));
            if (pane != null && seat.Open) paneScrolls[pane.Id] = box.Scroll;
            seats.MoveChild(box, order++);
        }
        foreach (Control? old in new Control?[] { wasGlobal, wasLocal, wasBar }) if (old != null && IsInstanceValid(old) && !old.IsInsideTree()) old.QueueFree();
        AddBand(window, Global, Tokens.Px("status.height")); window.MoveChild(above, -1); KeyCaps?.Dress();
        BesideViews = Places.Views.SelectMany(view => FormOf(view).Outside.Select(piece => piece.Offset(view.At.X, view.At.Y))).ToArray();
        IReadOnlyList<PaneRect> ground = ViewPanes.Ground(Places.Window, Places.Views.Select(view => view.At).ToArray()).Concat(BesideViews).ToArray();
        below.Laid(Places, ground); above.Laid(Places, ground);
    }

    // The plans go: every part leaves its seat, and the arrangement takes them.
    private void LeaveSeats()
    {
        if (seats == null) return;
        foreach (SeatBox box in boxes.Values) box.Hold(null, null);
        ChromeWidgets.Detach(below); ChromeWidgets.Detach(above); boxes.Clear(); seats = null; Places = null; BesideViews = Array.Empty<PaneRect>(); opened.Clear(); settles = 0;
        foreach (string part in Seating.Now.SelectMany(seat => seat.Parts).ToArray()) Seating.Remove(part);
    }

    // What the frame made for a style and stands nowhere goes with it.
    private void FreeAside() { foreach (Control one in new Control[] { below, above, tools }) if (IsInstanceValid(one) && one.GetParent() == null) one.Free(); }

    // A part hears when it comes on the screen and when it leaves it: what stands nowhere is out of the frame's tree.
    private void TellShown()
    {
        foreach (var (name, part) in brought)
        {
            bool now = IsInstanceValid(part.Body) && IsAncestorOf(part.Body);
            if (now ? shown.Add(name) : shown.Remove(name)) Safe.Raise(() => part.Shown(now));
        }
    }

    // The rows of the window open a panel or bring a pane in the arrangement; here the same act brings its part to the front.
    private readonly Dictionary<string, string?> opened = new(StringComparer.Ordinal);
    private void FollowModel(IReadOnlyList<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)> standing)
    {
        void See(string of, string? now)
        {
            bool first = !opened.TryGetValue(of, out string? was); opened[of] = now;
            if (!first && now != null && now != was && standing.FirstOrDefault(one => one.Stored == now).Id is { } part) Seating.Show(part);
        }
        foreach (var (side, dock) in Model.Docks) See(side.ToString(), dock.Open);
        See("pane", Model.LastFree);
    }

    // The part comes to the front of its seat, over the views where its seat is a drawer now.
    public void ShowPart(string part) { if (Seating.Show(part)) dirty = true; }
    private void CloseSeat() { if (Seating.CloseDrawer()) dirty = true; }
    // The part of a panel or a pane by its stored name, in a style with plans. False: it is there already, or there are no plans.
    private bool ShowStored(string stored) { if (plans == null || Standing().FirstOrDefault(one => one.Stored == stored).Id is not { } part || !Seating.Show(part)) return false; dirty = true; return true; }

    // ----- the outline of a view -----

    // The ground that lies inside the box of an opening and outside its outline, in the frame's own pixels. In `plain` a view is a box and there is
    // none. The frame covers it, and a press there is no press on the view.
    internal IReadOnlyList<PaneRect> BesideViews { get; private set; } = Array.Empty<PaneRect>();
    private PartForms.Made FormOf(Place view) => Forms.Of(view.Parts.Count > 0 ? view.Parts[0] : Parts.Further, new PartSize(view.At.Width, view.At.Height));
    public bool OnGround(Vector2 window)
    {
        if (plans == null || Places == null) return false;
        Vector2 at = Inside(window);
        return Places.Views.Any(view => view.At.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y)) && !FormOf(view).Outline.Contains(at.X - view.At.X, at.Y - view.At.Y));
    }
}
