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
    public Func<IPartStyle, StyleLayers?> LayersOf { get; set; } = style => (style as ILayeredStyle)?.Layers;
    // Safe mode: `plain`, whatever style is chosen, and no layer. Every part asks PartStyles for its look, so it is `plain` there too.
    private bool safeLook;
    public bool SafeLook { get => safeLook; set { if (safeLook == value) return; safeLook = value; PartStyles.Guard(value ? new PlainStyle(Tokens, Motions) : null); StyleChanged(); } }
    // Whether the Jumble puzzle is open, which has plans of its own.
    private bool jumbling;
    public bool Jumbling { get => jumbling; set { if (jumbling == value) return; jumbling = value; if (plans != null) dirty = true; } }
    // Which parts have come (the pace of ADR-D01.87). Null: every part is there from the start.
    private Needs? needs;
    public Needs? Needs
    {
        get => needs;
        set
        {
            if (needs != null) { needs.Changed -= NeedsChanged; needs.Came -= PartCame; }
            needs = value; if (needs != null) { foreach (IPartControl part in brought.Values) needs.Put(part); needs.Changed += NeedsChanged; needs.Came += PartCame; }
            NeedsChanged();
        }
    }
    private void NeedsChanged() { if (plans != null) dirty = true; }
    // A part comes with one line that says why. In `plain` every part was there before.
    private void PartCame(string part, string why) { if (plans != null) Say(why.Length > 0 ? why : (Parts.Of(part)?.Name ?? part) + " is in the window from now on"); }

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
    private void Dress()
    {
        if (safeLook) PartStyles.Guard(new PlainStyle(Tokens, Motions));
        if (PartStyles.Chosen is null or PlainStyle) PartStyles.Put(new PlainStyle(Tokens, Motions));
    }

    private void StyleChanged()
    {
        IPartStyle? now = safeLook || !PartStyles.Stands || PartStyles.Now is PlainStyle || ReferenceEquals(PartStyles.Now, unlaid) ? null : PartStyles.Now;
        PlanSet? next = null; if (now != null) Safe.Raise(() => next = PlansOf?.Invoke(now));
        if (next == null && plans == null) return;
        StyleLayers layers = StyleLayers.None; if (next != null) Safe.Raise(() => layers = LayersOf(now!) ?? layers);
        plans = next; below.Take(layers.Below); above.Take(layers.Above); dirty = true;
    }

    // A style whose plans could not be laid out. It is said once, and the window stands as the solver arranged it until another style is chosen.
    private IPartStyle? unlaid;
    private void PutPlansAway(Exception error)
    {
        unlaid = PartStyles.Now; plans = null; below.Take(null); above.Take(null);
        Safe.Report($"the style {unlaid.Name} cannot be laid out: {error.Message}"); Say($"The style {unlaid.Name} cannot be laid out here. The window stands as you arranged it", true);
    }

    // Something happened in the solve: the style says what plays, and its layers play it.
    public void Happened(in SolveEvent of)
    {
        needs?.Happened(of);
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
        if (part.Id is Parts.Global or Parts.Local or Parts.Band) throw new ArgumentException(part.Id + " is the frame's own part, and nobody else brings it");
        if (Framed.Contains(part.Id))
        {
            // The frame has one of its own: the part stands in its place, in every style, and the frame's own stands nowhere.
            if (brought.ContainsKey(part.Id)) throw new ArgumentException(part.Id + " is in the window already");
            Keep(part.Id, part); return;
        }
        string? name = dockPanels.Select(panel => panel.Id).Concat(panes.Keys).FirstOrDefault(id => Parts.OfStored(id) == part.Id);
        if (name != null && brought.ContainsKey(name)) throw new ArgumentException(part.Id + " is in the window already");
        Control stands = part.MayLeave ? MayLeave(part, kind) : part.Body;
        if (name != null) SetContent(name, stands);
        else if (SideOf(kind.Seat) is { } side) AddDockPanel(side, name = part.Id, kind.Name, glyph ?? "panel." + part.Id, stands);
        else AddPane(name = part.Id, kind.Name, stands);
        Keep(name, part); if (part.MayLeave) HandOver(Parts.UnitOf(part.Id)!);
    }

    // ----- the second window (ADR-D01.86) -----

    // The places of the parts that may stand there.
    private readonly Dictionary<string, LeavingSeat> leaving = new(StringComparer.Ordinal);
    private Surfaces? surfaces;
    // Who knows what stands in the second window, and the one way there and back. Without it every part stays here.
    public Surfaces? Surfaces
    {
        get => surfaces;
        set
        {
            if (surfaces == value) return;
            if (surfaces is { } old) { foreach (PartUnit unit in Parts.Units.Where(unit => unit.Parts.Any(leaving.ContainsKey))) old.Put(unit.Id, null); old.Changed -= SurfaceMoved; old.Settling -= SettleParts; }
            surfaces = value; if (surfaces == null) return;
            surfaces.Changed += SurfaceMoved; surfaces.Settling += SettleParts; foreach (PartUnit unit in Parts.Units) HandOver(unit);
        }
    }

    /// <summary>Where the keyboard is: the second window while it has the keys, else this one. What asks for the control in focus or under the pointer, whatever window it is in, asks here.</summary>
    public Viewport KeyPort => surfaces?.Body is { } body && LeavingSeat.Of(body).Select(seat => seat.Held)
        .FirstOrDefault(held => held.IsInsideTree() && held.GetWindow() is { } window && window != GetWindow() && window.HasFocus()) is { } there ? there.GetViewport() : GetViewport();

    private LeavingSeat MayLeave(IPartControl part, PartKind kind)
    {
        PartUnit unit = Parts.UnitOf(part.Id) ?? throw new ArgumentException(part.Id + " leaves with no unit (Parts.Units)");
        return leaving[part.Id] = new LeavingSeat(part.Body, () => part.Title.Length > 0 ? part.Title : kind.Name, () => RunRow(Surfaces.CloseRow, unit.Id), part);
    }
    // The parts of a unit that the window has now leave as one, and come home as one.
    private void HandOver(PartUnit unit)
    {
        LeavingSeat[] there = unit.Parts.Select(part => leaving.GetValueOrDefault(part)).OfType<LeavingSeat>().ToArray();
        if (there.Length > 0) surfaces?.Put(unit.Id, new PartsTogether(there));
    }
    private void SurfaceMoved() { dirty = true; if (IsInsideTree()) TellShown(); }
    // Every text of the window is asked for: the parts that never leave tell of theirs too.
    private void SettleParts() { foreach (IPartControl part in brought.Values.ToArray()) if (!leaving.ContainsKey(part.Id)) Safe.Raise(part.Settle); }
    private bool Away(string part) => leaving.TryGetValue(part, out LeavingSeat? seat) && !seat.IsHome && surfaces?.Second == Parts.UnitOf(part)!.Id;

    private void Keep(string name, IPartControl part) { brought[name] = part; needs?.Put(part); part.Changed += () => dirty = true; dirty = true; }

    // The parts that the frame has a control of its own for, until a package brings one.
    private static readonly IReadOnlyList<string> Framed = Array.AsReadOnly(new[] { Parts.Bar, Parts.Tools, Parts.Rail, Parts.Commit, Parts.Keys });
    // The one control of such a part.
    private Control? Of(string part, Control? own) => brought.TryGetValue(part, out IPartControl? instead) ? instead.Body : own;
    private string TitleOf(string stored, string title) => brought.TryGetValue(stored, out IPartControl? part) && part.Title.Length > 0 ? part.Title : title;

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
        Own(Parts.Global, Seats.Views, "Global", Global); Own(Parts.Local, Seats.Views, "Local", Local); Own(Parts.Bar, Seats.Bar, "Top bar", Of(Parts.Bar, topBar)); Own(Parts.Keys, Seats.Keys, "Keys", Of(Parts.Keys, KeyCaps));
        Own(Parts.Commit, Seats.Aside, "Commit", Of(Parts.Commit, strip)); Own(Parts.Rail, Seats.Over, "Orbits", Of(Parts.Rail, pairHead)); Own(TopPart, Seats.Over, "Puzzle", topStrip); Own(DocumentsPart, Seats.Over, "Documents", documentRow);
        Own(SeamPart, Seats.Aside, "Relations", seam); Own(LocalPart, Seats.Aside, "Local's numbers", LocalApart ? localContent : null); Own(Parts.Tools, Seats.Tools, "Tools", Of(Parts.Tools, tools));
        void Held(string stored, string home, string title, Func<Control?> body)
        {
            string id = Parts.OfStored(stored) is { } part && all.All(one => one.Id != part) ? part : stored;
            all.Add((id, id != stored || Parts.Knows(id) ? Parts.Of(id)!.Seat : home, title, stored, body));
        }
        foreach (DockPanel panel in dockPanels) Held(panel.Id, SeatOf(panel.Side), TitleOf(panel.Id, panel.Title), () => panel.Content);
        foreach (Pane pane in panes.Values) Held(pane.Id, Parts.OfStored(pane.Id) is { } part ? Parts.Of(part)!.Seat : Seats.Page, TitleOf(pane.Id, pane.Title), () => pane.Content);
        return all;
    }

    // The control that a rebuild may take out of its place, and whether whatever has the keyboard in it keeps it (PartKeep).
    private IEnumerable<(Control Body, bool All)> Bodies() =>
        dockPanels.Select(panel => ((Control)panel.Content, true)).Concat(panes.Values.Select(pane => (pane.Content, false)))
            .Concat(Framed.Where(brought.ContainsKey).Select(part => (brought[part].Body, true))).Concat(round.Values.Where(one => IsInstanceValid(one.Round)).Select(one => (one.Round, true))).Concat(new[] { strip, topStrip, seam, pairHead, documentRow, localContent, globalContent }.OfType<Control>().Select(body => (body, false)));

    private bool LocalApart => OpenGround && LocalDrawn;

    // The way to a part that is not on the screen, until the tools are a part of their own: a button for each panel and pane.
    private readonly HFlowContainer tools = new() { Name = "SeatTools" };
    private string listed = "";
    private void ListTools()
    {
        var all = dockPanels.Select(panel => (panel.Id, Title: TitleOf(panel.Id, panel.Title))).Concat(panes.Values.Select(pane => (pane.Id, Title: TitleOf(pane.Id, pane.Title)))).ToArray();
        string now = Tokens.Density + "|" + string.Join("|", all.Select(one => one.Id + "=" + one.Title)); if (now == listed) return;
        listed = now; foreach (Node old in tools.GetChildren()) { tools.RemoveChild(old); old.QueueFree(); }
        foreach (var (id, title) in all) { Button open = ChromeWidgets.Tool(title, title); open.Name = "SeatTool_" + id.Replace('.', '_'); open.Pressed += () => ShowStored(id); tools.AddChild(open); }
    }

    /// <summary>Whether a point of the window is on an open drawer of a seat, whatever view lies beneath it.</summary>
    private bool OnSeatDrawer(Vector2 window) => plans != null && Seating.Drawer != null && Seating.Now.FirstOrDefault(seat => seat.Drawer && seat.Open) is { } open && boxes.TryGetValue(open.Key, out SeatBox? box) && box.IsVisibleInTree() && box.GetGlobalRect().HasPoint(Inside(window));

    // ----- a pane that draws with the core -----

    // Whether one that was opened has something to draw: then the third view has its place beside the pair, or beside a room's work.
    private bool WantsThird() => panes.Values.Any(pane => pane.Openings != null && pane.Filled?.Invoke() != false && Model.IsOpen(pane.Id));
    private IReadOnlyDictionary<string, string>? third;
    // Those that wait in a drawer. An opening there would lie over the views or over another part, and show their picture under its own name.
    private readonly HashSet<string> shut = new(StringComparer.Ordinal);
    /// <summary>Whether the core may draw in that pane where it stands now. Where it may not, the pane says that it has no room.</summary>
    public bool OpensThere(string pane) => !shut.Contains(pane);

    // Whether a part has something to show, by the name that the seats have for it.
    private bool Filled(string id)
    {
        foreach (var (stored, part) in brought) if (part.Id == id || stored == id) return part.Filled;
        return panes.Values.FirstOrDefault(pane => pane.Id == id || seatedAs.GetValueOrDefault(pane.Id) == id)?.Filled?.Invoke() != false;
    }
    private readonly Dictionary<string, string> seatedAs = new(StringComparer.Ordinal);

    // Each part's scroll, which it has for as long as the seats stand.
    private readonly Dictionary<string, ScrollContainer> mounts = new(StringComparer.Ordinal);
    private Control? Mounted(string part, Control? body)
    {
        if (body == null || Seats.IsView(Seating.Of(part)?.Place.Seat.Id ?? "") && part is Parts.Global or Parts.Local) return body;
        if (!mounts.TryGetValue(part, out ScrollContainer? mount)) mounts[part] = mount = new ScrollContainer { Name = "SeatScroll", FollowFocus = true, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        if (body.GetParent() == mount) return mount;
        foreach (Control old in mount.GetChildren().OfType<Control>()) ChromeWidgets.Detach(old);
        ChromeWidgets.Detach(body); body.SizeFlagsHorizontal = SizeFlags.ExpandFill; body.SizeFlagsVertical = SizeFlags.ExpandFill; mount.AddChild(body);
        return mount;
    }
    private void Unmount(string part)
    {
        if (!mounts.Remove(part, out ScrollContainer? mount) || !IsInstanceValid(mount)) return;
        foreach (Control body in mount.GetChildren().OfType<Control>()) ChromeWidgets.Detach(body);
        ChromeWidgets.Detach(mount); mount.QueueFree();
    }

    // The part in which a text is being written, where it is on the screen.
    private string? Written() => IsInsideTree() && GetViewport().GuiGetFocusOwner() is { } owner && owner is TextEdit or LineEdit or IOwnKeys
        ? Seating.Now.Where(seat => seat.Open).SelectMany(seat => seat.Fronts.Where(part => boxes.GetValueOrDefault(seat.Key)?.Of(part)?.IsAncestorOf(owner) == true)).FirstOrDefault() : null;
    private Room laidRoom;

    // ----- the plan -----

    private void Planned(PlanSet set, Control? wasBar)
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
        ViewFrame wasGlobal = Global, wasLocal = Local; string? writing = Room == laidRoom ? Written() : null; laidRoom = Room; paneScrolls.Clear(); localLayout = null; pairWant = () => 0;
        // What lies in Local's slot under a picture of the core is a part of its own here (LocalPart); else the content is the picture itself.
        TopBar(); Global = View("Global", globalContent); Local = View("Local", LocalApart ? new Control { MouseFilter = MouseFilterEnum.Pass } : localContent); Global.Bare = Local.Bare = true; WireViews(OpenGround, LocalApart); ListTools();
        if (window.GetNodeOrNull("BandPlace") is { } bandWas) { ChromeWidgets.Detach(band); ChromeWidgets.Detach(bandWas); bandWas.QueueFree(); }

        var standing = Standing().Where(one => needs?.Waits(one.Id) != true).ToList(); var ids = standing.ToDictionary(one => one.Id, StringComparer.Ordinal);
        seatedAs.Clear(); foreach (var one in standing) if (one.Stored != null) seatedAs[one.Stored] = one.Id;
        foreach (string gone in Seating.Now.SelectMany(seat => seat.Parts).Where(part => !ids.ContainsKey(part)).ToArray()) { Seating.Remove(gone); Unmount(gone); }
        Seating.Filled = Filled; bool stands(string part) => Seating.Has(part) && Filled(part);
        foreach (var one in standing) if (!Seating.Has(one.Id)) Seating.Put(one.Id, one.Home);
        // Focus mode, then the pair at full size in a room that is made for something else, or by the key that maximises it.
        FloorPlan plan = set.Of(Room, jumbling); bool focused = Model.FocusMode, large = Model.PairMaximised || Room != Room.Solve && Model is { PairPlaced: true, PairPlace: "main" };
        if (focused && focusLeft == null) focusLeft = Seating.Keep();
        plan = focused ? set.Focus(plan) : large ? set.Large(plan) : plan; var space = new PlanWindow((int)size.X, (int)size.Y, Tokens.DisplayScale);
        planChoice.Take(set, plan, space, settles > 0, third = WantsThird() ? PlanSet.Third : null, stands); Places = set.Lay(planChoice.Stands!, space, PartStyles.Now, stands); Seating.Take(Places);
        if (!focused && focusLeft is { } left) { focusLeft = null; Seating.Back(left); }
        FollowModel(standing); Lessons();
        bool small = Places.Views.Any(view => view.Seat.Id == Seats.Corner); PlaceButton(small, !focused && !Model.PairMaximised);
        if (comes != null && Seating.Has(comes)) Seating.Show(comes); comes = null;
        // The notice has its slot in the bar that the frame made, while that one is on the screen; else it stands on its card.
        if (Of(Parts.Bar, null) != null || !Seating.Shows(Parts.Bar)) noticeSlot = null;
        // A window that gets smaller folds seats into drawers. The text that is being written stays in sight and keeps the keyboard: its drawer opens.
        if (writing != null && Seating.Has(writing) && !Seating.Shows(writing) && Seating.Of(writing) is { Drawer: true, Open: false }) Seating.Show(writing);
        shut.Clear(); foreach (Pane pane in panes.Values) if (pane.Openings != null && seatedAs.TryGetValue(pane.Id, out string? id) && Seating.Of(id) is { Drawer: true }) shut.Add(pane.Id);

        // First each seat that is gone gives its part back, then each part that has another seat goes there; the others are not touched.
        foreach (string key in boxes.Keys.Where(key => Seating.Now.All(seat => seat.Key != key)).ToArray()) { boxes[key].Hold(null, Array.Empty<(string, Control)>()); boxes[key].QueueFree(); seats.RemoveChild(boxes[key]); boxes.Remove(key); }
        int order = 0;
        // The band has a control of its own, which takes no press beside its words: an empty box there would keep the views' upper edge from the pointer.
        foreach (SeatNow seat in Seating.Now.Where(seat => seat.Place.Seat.Id != Seats.Band).OrderBy(seat => seat.Place.Z))
        {
            if (!boxes.TryGetValue(seat.Key, out SeatBox? box))
                seats.AddChild(boxes[seat.Key] = box = new SeatBox(seat.Key, Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer && seat.Place.Seat.Id != Seats.Third, ShowPart, CloseSeat));
            Pane[] drawn = seat.Fronts.Select(part => ids[part].Stored is { } stored ? panes.GetValueOrDefault(stored) : null).OfType<Pane>().ToArray();
            box.Hold(seat.Front, seat.Open ? seat.Fronts.Select(part => (part, Body: Mounted(part, ids[part].Body()))).Where(one => one.Body != null).Select(one => (one.part, one.Body!)).ToArray() : Array.Empty<(string, Control)>(), seat.SideBySide); box.Lay(seat, seat.Place.At, part => ids[part].Title, OpenGround && !seat.Drawer && (drawn.Any(pane => pane.Openings != null) || Places.Views.Any(view => view.At.Overlaps(seat.Place.At))));
            if (seat.Open) foreach (string part in seat.Fronts) if (ids[part].Stored is { } stored && panes.ContainsKey(stored) && box.Of(part) is ScrollContainer scroll) paneScrolls[stored] = scroll;
            // A part that lies round a view and over it, as a ring of orbits, leaves the view its presses.
            box.Through = !seat.Drawer && Places.Views.Any(view => view.Z < seat.Place.Z && view.At.Overlaps(seat.Place.At)) ? at => InView(at, seat.Place.Z) : null;
            seats.MoveChild(box, order++);
        }
        foreach (Control? old in new Control?[] { wasGlobal, wasLocal, wasBar }) Spend(old); FreeSpent();
        AddBand(window, Global, Tokens.Px("status.height")); window.MoveChild(above, -1); KeyCaps?.Dress();
        BesideViews = Places.Views.SelectMany(view => Beside(view)).ToArray();
        LayLayers();
    }

    // Where the core draws besides the pair: the openings in panes, in the frame's own pixels. The ground hears of them when they are laid out.
    private IReadOnlyList<PaneRect> openings = Array.Empty<PaneRect>();
    internal void OpeningsAt(IReadOnlyList<PaneRect> now) { if (openings.SequenceEqual(now)) return; openings = now; LayLayers(); }
    private void LayLayers()
    {
        if (Places is not { } places) return;
        IReadOnlyList<PaneRect> ground = ViewPanes.Ground(places.Window, places.Views.Select(OpeningOf).Concat(openings).ToArray()).Concat(BesideViews).ToArray();
        below.Laid(places, ground); above.Laid(places, ground);
    }

    // The views and the bar that the frame made for the last layout, freed when the next one has taken out what the host put into them.
    private readonly List<Control> spent = new();
    private void Spend(Control? made) { if (made != null && IsInstanceValid(made)) spent.Add(made); }
    private void FreeSpent() { foreach (Control made in spent) if (IsInstanceValid(made) && !made.IsQueuedForDeletion() && !made.IsInsideTree()) made.QueueFree(); spent.Clear(); }

    // What stood where before focus mode, while it is on.
    private (IReadOnlyDictionary<string, string> Front, string? Drawer)? focusLeft;
    // The layout of the lessons is Solve with Help open: it opens with the layout and goes with it.
    private string? opens;
    private void Lessons()
    {
        string? now = Rooms.Opens(Workspace); if (now == opens) return;
        if (opens != null && Seating.Of(opens) is { Drawer: true, Open: true }) Seating.CloseDrawer();
        opens = now; if (now != null) Seating.Show(now);
    }

    // The plans go: every part leaves its seat, and the arrangement takes them.
    private void LeaveSeats()
    {
        if (seats == null) return;
        foreach (SeatBox box in boxes.Values) box.Hold(null, Array.Empty<(string, Control)>());
        foreach (string part in mounts.Keys.ToArray()) Unmount(part);
        foreach (Control? made in new[] { Global, Local, topBar }) Spend(made); shut.Clear(); openings = Array.Empty<PaneRect>(); third = null; comes = null;
        ChromeWidgets.Detach(below); ChromeWidgets.Detach(above); boxes.Clear(); seats = null; Places = null; BesideViews = Array.Empty<PaneRect>(); opened.Clear(); settles = 0; focusLeft = null; opens = null;
        foreach (string part in Seating.Now.SelectMany(seat => seat.Parts).ToArray()) Seating.Remove(part);
    }

    // What the frame made for a style and stands nowhere goes with it.
    private void FreeAside() { foreach (Control? one in new Control?[] { below, above, tools, topBar }.Concat(mounts.Values)) if (one != null && IsInstanceValid(one) && one.GetParent() == null) one.Free(); }

    // A part hears when it comes on the screen and when it leaves it: what stands nowhere is out of the frame's tree.
    private void TellShown()
    {
        foreach (var (name, part) in brought)
        {
            // In the second window it is on a screen for as long as it is there.
            bool now = IsInstanceValid(part.Body) && (IsAncestorOf(part.Body) || Away(part.Id));
            if (now ? shown.Add(name) : shown.Remove(name)) Safe.Raise(() => part.Shown(now));
        }
    }

    // The rows of the window open a panel or bring a pane in the arrangement; here the same act brings its part to the front.
    private readonly Dictionary<string, string?> opened = new(StringComparer.Ordinal);
    private void FollowModel(IReadOnlyList<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)> standing)
    {
        // Another room brings its own arrangement along. What that has open comes to the front of a seat that stands; no drawer opens over the
        // views for it, since nobody asked for one.
        bool entered = followed != Workspace; followed = Workspace;
        void See(string of, string? now)
        {
            bool first = !opened.TryGetValue(of, out string? was); opened[of] = now;
            if (!first && now != null && now != was && standing.FirstOrDefault(one => one.Stored == now).Id is { } part && !(entered && Seating.Of(part) is { Drawer: true })) Seating.Show(part);
        }
        foreach (var (side, dock) in Model.Docks) See(side.ToString(), dock.Open);
        // One that is brought again is wanted again, though it was the last one before.
        if (Model.Brought != broughtLast) { broughtLast = Model.Brought; opened["pane"] = null; }
        See("pane", Model.LastFree);
    }
    private int broughtLast; private string? followed;

    // The part comes to the front of its seat, over the views where its seat is a drawer now. One that has not come yet comes with it, and its
    // line says why (Needs); one that this window does not have is said. In `plain` its panel or its pane opens.
    private string? comes;
    public void ShowPart(string part)
    {
        bool waits = needs?.Waits(part) == true; if (waits) needs!.Reach(part);
        if (waits && plans != null) { comes = part; dirty = true; return; }
        var one = Standing().FirstOrDefault(one => one.Id == part || one.Stored == part);
        if (one.Id == null) { Say((Parts.Of(part)?.Name ?? part) + " has no place in this window yet", true); return; }
        // Its place says where it is, and the second window comes forward.
        if (Away(one.Id)) surfaces!.Front(Parts.UnitOf(one.Id)!.Id);
        if (plans != null) { if (!Drawing(one.Stored) && Seating.Show(one.Id)) dirty = true; return; }
        if (one.Stored is not { } stored) return;
        if (dockPanels.FirstOrDefault(panel => panel.Id == stored) is { } dock) Reveal(dock.Side, stored); else Model.Bring(stored);
    }
    private void CloseSeat() { if (Seating.CloseDrawer()) dirty = true; }
    // The part of a panel or a pane by its stored name, in a style with plans. False: it is there already, or there are no plans.
    private bool ShowStored(string stored)
    {
        if (plans == null || Standing().FirstOrDefault(one => one.Stored == stored).Id is not { } part) return false;
        if (needs?.Waits(part) == true) { ShowPart(part); return true; }
        if (Drawing(stored)) return true;
        if (!Seating.Show(part)) return false;
        dirty = true; return true;
    }
    // A pane that draws with the core and is not open yet opens in the arrangement, as its own row opens it: that asks for its place.
    private bool Drawing(string? stored)
    {
        if (stored == null || !panes.TryGetValue(stored, out Pane? pane) || pane.Openings == null || Model.IsOpen(stored)) return false;
        Model.Bring(stored); return true;
    }

    // ----- the outline of a view -----

    // The ground that lies inside the box of an opening and outside its outline, in the frame's own pixels. In `plain` a view is a box and there is
    // none. The frame covers it, and a press there is no press on the view.
    internal IReadOnlyList<PaneRect> BesideViews { get; private set; } = Array.Empty<PaneRect>();
    private PartForms.Made FormOf(Place view) => Forms.Of(view.Parts.Count > 0 ? view.Parts[0] : Parts.Further, OpeningOf(view) is var at ? new PartSize(at.Width, at.Height) : default);
    private IEnumerable<PaneRect> Beside(Place view) => OpeningOf(view) is var at ? FormOf(view).Outside.Select(piece => piece.Offset(at.X, at.Y)) : Array.Empty<PaneRect>();
    public bool OnGround(Vector2 window)
    {
        if (plans == null || Places == null) return false;
        Vector2 at = Inside(window);
        return Places.Views.Any(view => view.At.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y)) && OpeningOf(view) is var opening && !FormOf(view).Outline.Contains(at.X - opening.X, at.Y - opening.Y));
    }

    // Whether a point is a view's that stands below `over`: its picture, what stands round it, or the button in its corner.
    private bool InView(Vector2 at, int over) => Places is { } places && places.Views.Any(view => view.Z < over && view.At.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y))
        && (OpeningOf(view) is var open && !open.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y)) || FormOf(view).Outline.Contains(at.X - open.X, at.Y - open.Y)
            || Global.FindChild(PairPlaceButton, true, false) is Control move && move.IsVisibleInTree() && move.GetGlobalRect().HasPoint(at)));

    // ----- what stands round a view -----

    private readonly Dictionary<string, (Control Round, int Width)> round = new(StringComparer.Ordinal);
    /// <summary>`control` stands round a main view (Parts.Global, Parts.Local): it has the view's whole place, and the opening stands inside it, `width`
    /// pixels in from each side, for as long as the control is there (RoundRoom). It stays through every layout, room and style. Null takes it away
    /// and gives it back to its package.</summary>
    public void RoundView(string view, Control? control, int width = 0)
    {
        if (view is not (Parts.Global or Parts.Local)) throw new ArgumentException(view + " is no main view");
        if (control == null) round.Remove(view); else round[view] = (control, width);
        PutRound(); if (Places == null) return;
        BesideViews = Places.Views.SelectMany(Beside).ToArray(); LayLayers();
    }
    private void PutRound()
    {
        foreach (var (view, frame) in new[] { (Parts.Global, Global), (Parts.Local, Local) })
        {
            if (frame == null || !IsInstanceValid(frame)) continue;
            // Local's picture is the upper part of its slot where its lines stand below it.
            bool inner = frame == Local && localLayout != null && IsInstanceValid(localLayout) && frame.Slot.IsAncestorOf(localLayout); RoundPlace place = inner ? localLayout!.Place : frame.Place;
            bool has = round.TryGetValue(view, out var one) && IsInstanceValid(one.Round); place.Put(has ? one.Round : null, has ? one.Width : 0);
        }
    }
    private PaneRect OpeningOf(Place view) => view.Parts.Count > 0 && round.TryGetValue(view.Parts[0], out var one) ? RoundRoom.Opening(view.At, one.Width) : view.At;
}
