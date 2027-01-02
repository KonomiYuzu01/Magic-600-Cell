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
    public bool SafeLook { get => safeLook; set { if (safeLook == value) return; safeLook = value; PartStyles.Guard(value ? PartStyles.Plain(Tokens, Motions) : null); StyleChanged(); } }
    // Whether the Jumble puzzle is open, which has plans of its own.
    private bool jumbling;
    public bool Jumbling { get => jumbling; set { if (jumbling == value) return; jumbling = value; CutPlays(); if (plans != null) dirty = true; } }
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
    // The layers of the style that stand now, the lower one first.
    public IReadOnlyList<IDrawnLayer> LayersShown => new[] { below.Layer, above.Layer }.OfType<IDrawnLayer>().ToArray();

    private PlanSet? plans;
    private readonly PlanChoice planChoice = new();
    private readonly Dictionary<string, SeatBox> boxes = new(StringComparer.Ordinal);
    // The seats that this room does not have and another one has had: each waits unseen, with what stood in it.
    private readonly Dictionary<string, SeatBox> resting = new(StringComparer.Ordinal);
    private void EmptySeats() { foreach (SeatBox box in boxes.Values) box.Empty(); foreach (SeatBox box in resting.Values) { box.Empty(); box.QueueFree(); } resting.Clear(); }
    private readonly MadeFor viewsFor = new();
    private static bool IsMain(SeatNow seat) => Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer && seat.Place.Seat.Id != Seats.Third;
    private Control? seats, pictures;
    private readonly LayerPlace below = new("StyleBelow", false), above = new("StyleAbove", true);
    // Until when a window whose edge is dragged keeps its arrangement: a moment after its size was another one last.
    private double settles;

    // The frame puts `plain` where no style stands, and follows its own tokens with it.
    private void Dress()
    {
        if (safeLook) PartStyles.Guard(PartStyles.Plain(Tokens, Motions));
        if (PartStyles.Chosen is not { } chosen || PartStyles.IsPlain(chosen)) PartStyles.Put(PartStyles.Plain(Tokens, Motions));
    }

    private void StyleChanged()
    {
        IPartStyle? now = safeLook || !PartStyles.Stands || PartStyles.IsPlain(PartStyles.Now) || ReferenceEquals(PartStyles.Now, unlaid) ? null : PartStyles.Now;
        if (!ReferenceEquals(barBy, BarForm)) dirty = true;
        PlanSet? next = null; if (now != null) Safe.Raise(() => next = PlansOf?.Invoke(now));
        if (next == null && plans == null) return;
        StyleLayers layers = StyleLayers.None; if (next != null) Safe.Raise(() => layers = LayersOf(now!) ?? Named(now!));
        // What is open now is open in the next style too, by its part: the seats are others.
        if (plans == null && next != null) (arranged, wrote) = OnScreen();
        plans = next; below.Take(layers.Below); above.Take(layers.Above); dirty = true;
    }
    private IReadOnlyList<string> arranged = Array.Empty<string>(); private string? wrote;
    // The layers that the style's file names. Each is made once, and has its pictures still when the style comes back.
    private readonly Dictionary<string, IDrawnLayer?> named = new(StringComparer.Ordinal);
    private StyleLayers Named(IPartStyle style)
    {
        IDrawnLayer? of(IReadOnlyList<string> names) => names.Select(name => named.TryGetValue(name, out IDrawnLayer? had) ? had : named[name] = StyleLayers.Makers.TryGetValue(name, out Func<IDrawnLayer>? make) ? make() : null).FirstOrDefault(layer => layer != null);
        return style is StyleLook look ? new StyleLayers(of(look.Below), of(look.Above)) : StyleLayers.None;
    }
    // The parts that the solver sees in a window without seats, and the one in which they write.
    private (IReadOnlyList<string> Seen, string? Writes) OnScreen()
    {
        if (!IsInsideTree() || root == null) return (Array.Empty<string>(), null);
        Control? owner = GetViewport().GuiGetFocusOwner(); var seen = Standing().Select(one => (one.Id, Body: one.Body())).Where(one => one.Body is { } body && IsInstanceValid(body) && body.IsInsideTree() && body.IsVisibleInTree()).ToArray();
        string? writes = owner is TextEdit or LineEdit or IOwnKeys ? seen.Where(one => one.Body == owner || one.Body!.IsAncestorOf(owner)).Select(one => one.Id).FirstOrDefault() : null;
        return (seen.Select(one => one.Id).OrderByDescending(id => id == writes).ToArray(), writes);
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
        needs?.Happened(of); player?.Happened(of);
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
        else AddPane(name = part.Id, kind.Name, stands, openings: part is IDrawnPart drawn ? drawn.Openings : null, filled: () => part.Filled);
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
            second = surfaces.Second; surfaces.Changed += SurfaceMoved; surfaces.Settling += SettleParts; foreach (PartUnit unit in Parts.Units) HandOver(unit);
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
    private void SurfaceMoved()
    {
        if (second != null && second != surfaces!.Second) came = second;
        second = surfaces!.Second; dirty = true; if (IsInsideTree()) TellShown();
    }
    // What stood in the second window before the last way, and what came home since the last layout.
    private string? second, came;

    // What came home has its keyboard where the solver sees its place. Where nobody does, since it stands in a drawer that is shut or in another room,
    // one line says where it is, and the keyboard is on the button that brings it, or on that of the room which has it, or else of the one that is open. No view takes it: what is typed on was meant for a text.
    private void CameHome()
    {
        if (came is not { } unit || surfaces is not { } ways) return;
        came = null; LeavingSeat[] seats = ways.BodyOf(unit) is { } body ? LeavingSeat.Of(body).Where(seat => seat.IsHome).ToArray() : Array.Empty<LeavingSeat>(); foreach (LeavingSeat seat in seats) seat.Again();
        if ((seats.FirstOrDefault(seat => seat.Owes) ?? seats.FirstOrDefault()) is not { } home || IsAncestorOf(home) && home.IsVisibleInTree()) return;
        var at = Standing().FirstOrDefault(one => one.Body() is { } its && (its == home || its.IsAncestorOf(home))); if (at.Id == null) return;
        string line = ways.IsBack(unit); Say((message?.StartsWith(line, StringComparison.Ordinal) == true ? message : line) + ". " + Lies(at.Id, at.Stored, out leadsTo), true);
        owes = home; if (ways.Second != null || GetViewport().GuiGetFocusOwner() != null) return;
        Choice.End(); leads = at.Stored ?? at.Id; Lead();
    }
    // The part that came home unseen and still has its keyboard to give, and the panel whose button has the keyboard meanwhile, until something else has it.
    private LeavingSeat? owes; private string? leads, leadsTo; private Control? led;
    // After a layout. The button may be another one by then, and the part may be seen by now: its field has the keyboard again, where nothing else took it.
    private void Lead()
    {
        if (owes == null && leads == null || !IsInsideTree()) return;
        Control? owner = GetViewport().GuiGetFocusOwner(); bool free = (owner == null || owner == led) && Choice.Chosen == null && surfaces?.Second == null;
        if (owes is { } seat && (!IsInstanceValid(seat) || !seat.Owes)) owes = null;
        if (owes is { } home && free && IsAncestorOf(home) && home.IsVisibleInTree()) { owes = null; leads = null; home.Again(); return; }
        if (leads == null) return;
        if (!free) { leads = null; return; }
        if (owner != null) return;
        string name = leads.Replace('.', '_');
        Control? way = new[] { "SeatTool_" + name, "DockRail_" + name }.Select(one => FindChild(one, true, false) as Control).Concat(FindChildren("*", nameof(Button), true, false).OfType<Button>().Where(tab => tab.ThemeTypeVariation == "TabButton" && tab.GetMeta("pane", "").AsString() == leads))
            .Concat(new[] { leadsTo, Workspace }.OfType<string>().SelectMany(room => FindChildren("*", nameof(Button), true, false).OfType<Button>().Where(tab => tab.GetMeta("workspace", "").AsString() == room)))
            .FirstOrDefault(one => one is BaseButton { Disabled: false } && one.IsVisibleInTree()) ?? SeatStops().Select(stop => stop.Target).FirstOrDefault(target => target is BaseButton);
        if (way == null) { leads = null; return; }
        // A tool takes no keyboard by a press; this one has it until it goes on.
        if (way.FocusMode != FocusModeEnum.All) { var was = way.FocusMode; way.FocusMode = FocusModeEnum.All; way.Connect(Control.SignalName.FocusExited, Callable.From(() => way.FocusMode = was), (uint)ConnectFlags.OneShot); }
        led = way; way.GrabFocus(); InSight.Bring(way, way);
    }
    // Where a part is that nobody sees, and the room in which it has a place of its own.
    private string Lies(string part, string? stored, out string? room)
    {
        string here;
        if (plans is { } set)
        {
            here = Seating.Of(part) is { Drawer: true } ? "It waits in a closed drawer here" : Seating.Of(part)?.Front is { } front ? $"It stands behind {Parts.Of(front)?.Name ?? PaneName(front)} here" : "It is not on the screen here";
            room = Rooms.All.Where(one => one != Room && set.Of(one, jumbling).Tree.Leaves().Any(leaf => leaf.Parts.Contains(part))).Select(Rooms.Id).FirstOrDefault();
        }
        else
        {
            bool dock = dockPanels.Any(panel => panel.Id == stored); here = !dock && stored != null && Model.IsOpen(stored) ? "It stands behind another tab here" : $"It is not open in {WorkspaceName(Workspace)}";
            string named = "\"" + stored + "\""; room = Workspaces.Order.Where(id => id != Workspace && OwnArrangement(id)?.Contains(named, StringComparison.Ordinal) == true).FirstOrDefault();
        }
        return room == null ? here : $"{here}, and has its place in {WorkspaceName(room)}";
    }
    // Every text of the window is asked for: the parts that never leave tell of theirs too.
    private void SettleParts() { foreach (IPartControl part in brought.Values.ToArray()) if (!leaving.ContainsKey(part.Id)) Surfaces.Told(part); }
    private bool Away(string part) => leaving.TryGetValue(part, out LeavingSeat? seat) && !seat.IsHome && surfaces?.Second == Parts.UnitOf(part)!.Id;

    private void Keep(string name, IPartControl part) { brought[name] = part; if (part is IPlayed played) Plays.Attach(part.Id, played); needs?.Put(part); part.Changed += () => dirty = true; dirty = true; }

    // A layout opens the tab of a part that stands in a drawer, so the tab says that it is not open. That is the program's own fault, and the log
    // tells of it, once.
    private readonly HashSet<string> astray = new(StringComparer.Ordinal);
    private void Astray(string pane) { if (brought.ContainsKey(pane) && astray.Add(pane)) Safe.Report($"a layout opens the tab {PaneName(pane)}, and its part stands in a drawer"); }

    // The parts that the frame has a control of its own for, until a package brings one.
    private static readonly IReadOnlyList<string> Framed = Array.AsReadOnly(new[] { Parts.Bar, Parts.Tools, Parts.Rail, Parts.Commit, Parts.Keys });
    // The one control of such a part.
    private Control? Of(string part, Control? own) => brought.TryGetValue(part, out IPartControl? instead) ? instead.Body : own;
    private string TitleOf(string stored, string title) => brought.TryGetValue(stored, out IPartControl? part) && part.Title.Length > 0 ? part.Title : title;

    internal static DockSide? SideOf(string seat) => seat switch { Seats.Lookup => DockSide.Left, Seats.Aside or Seats.Hand => DockSide.Right, Seats.Under => DockSide.Bottom, _ => null };
    private static string SeatOf(DockSide side) => side switch { DockSide.Left => Seats.Lookup, DockSide.Right => Seats.Aside, _ => Seats.Under };

    // Every part that the window has now: its id, the seat that it belongs to, its name and its control. Of several panels of one part the first
    // has the part's id, and the others their own names.
    private List<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)> Standing()
    {
        var all = new List<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)>();
        void Own(string id, string home, string title, Control? body) { if (body != null) all.Add((id, home, title, null, () => body)); }
        Own(Parts.Global, Seats.Views, "Global", Global); Own(Parts.Local, Seats.Views, "Local", Local); Own(Parts.Bar, Seats.Bar, "Top bar", Of(Parts.Bar, topBar)); Own(Parts.Keys, Seats.Keys, "Keys", Of(Parts.Keys, KeyCaps));
        Own(Parts.Commit, Seats.Aside, "Commit", Of(Parts.Commit, strip)); Own(Parts.Rail, Seats.Over, "Orbits", Of(Parts.Rail, pairHead)); Own(Parts.Tools, Seats.Tools, "Tools", Of(Parts.Tools, tools));
        foreach (var (id, home, title) in FrameOwn.All) Own(id, home, title, id switch { FrameOwn.Top => topStrip, FrameOwn.Documents => documentRow, FrameOwn.Seam => seam, _ => LocalApart ? localContent : null });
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
            .Concat(Framed.Where(brought.ContainsKey).Select(part => (brought[part].Body, true))).Concat(round.Keys.Select(RoundOf).OfType<(Control Round, int Width)>().Select(one => (one.Round, true))).Concat(new[] { strip, topStrip, seam, pairHead, documentRow, localContent, globalContent }.OfType<Control>().Select(body => (body, false)));

    private bool LocalApart => OpenGround && LocalDrawn;

    // The way to a part that is not on the screen, until the tools are a part of their own: a button for each part that a plan can put away (SeatWays),
    // whoever brought it. Where the tools have no room themselves, one button of the bar opens them.
    private readonly HFlowContainer tools = new() { Name = "SeatTools" };
    private Button? menu;
    private string listed = "";
    /// <summary>The parts that are in the window now and can be called to the front, each with its name, for the finder.</summary>
    public IReadOnlyList<(string Id, string Title)> Ways() => Called().Select(one => (one.Id, one.Title)).ToArray();
    // A pane that draws with the core has the third view's place, which a press on it asks for.
    private IEnumerable<(string Id, string Home, string Title, string? Stored, Func<Control?> Body)> Called() => Standing().Where(one => one.Stored != null || SeatWays.Listed(one.Id)).OrderBy(one => one.Stored == null);
    private void ListTools()
    {
        // Where they lie over the window there is room for the names too.
        bool names = SeatWays.Menu(Seating); var all = Called().Select(one => (one.Id, Name: one.Stored ?? one.Id, one.Title, Sign: dockPanels.FirstOrDefault(panel => panel.Id == one.Stored)?.Glyph ?? SeatWays.Sign(one.Stored ?? one.Id))).ToArray();
        string now = Tokens.Density + "|" + Tokens.DisplayScale + "|" + names + "|" + string.Join("|", all.Select(one => one.Name + "=" + one.Title)); if (now == listed) return;
        listed = now; foreach (Node old in tools.GetChildren()) { tools.RemoveChild(old); old.QueueFree(); }
        foreach (var (id, name, title, sign) in all)
        {
            Button open = ChromeWidgets.Tool("", title, true); open.Name = "SeatTool_" + name.Replace('.', '_'); open.SetMeta("part", id); open.SetMeta("title", title); open.Pressed += () => Picked(id);
            ChromeIcons.Apply(open, sign, Tokens.Px("icon.small")); if (open.Icon == null) open.Text = title; else if (names) { ChromeIcons.Beside(open, title); open.RemoveThemeFontSizeOverride("font_size"); } else if (open.Icon is SignIcon alone) alone.Fills = true; open.AccessibilityName = title;
            tools.AddChild(open);
        }
        ToolsByKey(lastKey);
    }
    // Where the style says how large a tool is, all of a column are as large as that, and lower where there is no room for so many: none is out of sight.
    private void FitTools()
    {
        IControlForm? form = PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) && !SeatWays.Menu(Seating) ? PartStyles.Now.Form("tools.key") as IControlForm : null; PartSize own = form?.SizeOf(ControlPiece.Body) ?? default;
        Button[] all = tools.GetChildren().OfType<Button>().ToArray(); bool fits = own.Width > 1 && own.Height > 1 && all.Length > 0 && mounts.TryGetValue(Parts.Tools, out ScrollContainer? mount) && mount.Size.Y > 1; int apart = Tokens.Px("space.1"), sign = Tokens.Px("icon.small"); Vector2 size = Vector2.Zero;
        if (fits)
        {
            Vector2 room = mounts[Parts.Tools].Size - mounts[Parts.Tools].GetThemeStylebox("panel").GetMinimumSize(); size = new Vector2(Math.Min(own.Width, MathF.Floor(room.X)), Math.Min(own.Height, MathF.Floor((room.Y + apart) / all.Length) - apart));
            sign = new[] { "icon.large", "icon.medium" }.Select(name => Tokens.Px(name)).FirstOrDefault(of => of <= .6f * Math.Min(size.X, size.Y), sign); tools.AddThemeConstantOverride("v_separation", apart);
        }
        else tools.RemoveThemeConstantOverride("v_separation");
        foreach (Button one in all)
        {
            string type = fits ? "ToolKey" : "ToolButton"; if (one.ThemeTypeVariation != type) one.ThemeTypeVariation = type; if (one.CustomMinimumSize != size) one.CustomMinimumSize = size;
            if (one.Icon is SignIcon had && had.Own != sign) one.Icon = new SignIcon(had.Meaning, sign);
        }
    }
    // The button of the tools, in the bar that the frame makes. It is seen where the plan that stands has no room for them.
    private Button? Menu()
    {
        menu = null; if (plans == null) return null;
        menu = ChromeWidgets.Tool("", SeatWays.MenuTip, true); ChromeIcons.Named(menu, "mount.context", Tokens, Tokens.Px("icon.small"), SeatWays.MenuName, SeatWays.MenuWord); menu.Name = SeatWays.MenuName; menu.Visible = SeatWays.Menu(Seating);
        menu.Pressed += () => { Tokens.ButtonNames.Use(SeatWays.MenuName); Picked(Parts.Tools); }; ToolsByKey(lastKey);
        return menu;
    }
    private IEnumerable<Button> ToolButtons() => tools.GetChildren().OfType<Button>().Concat(new[] { menu }.Where(one => one != null && IsInstanceValid(one)).Select(one => one!));
    // The keyboard reaches them, and a press of the pointer leaves it where it is, as with the band's buttons.
    private void ToolsByKey(bool key) { foreach (Button one in ToolButtons()) one.FocusMode = key ? FocusModeEnum.All : FocusModeEnum.None; }

    // A press on a tool. By the keyboard it takes that along: into the part, or to the first of the tools.
    private void Picked(string part)
    {
        bool keys = lastKey; ShowPart(part, true); MarkTools(); if (!keys) return;
        Callable.From(() =>
        {
            if (!IsInstanceValid(this) || !IsInsideTree()) return;
            Flush(); if (SeatStops().FirstOrDefault(stop => stop.Id == part).Target is not { } target) return;
            Choice.End(); target.GrabFocus(); InSight.Bring(target, target);
        }).CallDeferred();
    }

    // The sign of a part that is open says so, also where the part waits since this style has no seat for it.
    private void MarkTools()
    {
        foreach (Button sign in tools.GetChildren().OfType<Button>())
        {
            string part = sign.GetMeta("part", "").AsString(), title = sign.GetMeta("title", "").AsString();
            sign.SetPressedNoSignal(Seating.IsOpen(part)); sign.TooltipText = Seating.Waiting.Contains(part) ? title + ", open" : title;
        }
        if (menu == null || !IsInstanceValid(menu)) return;
        menu.Visible = SeatWays.Menu(Seating); menu.SetPressedNoSignal(Seating.Shows(Parts.Tools));
    }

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
    private Control? Mounted(string part, Control? body, bool open)
    {
        if (body == null || Seats.IsView(Seating.Of(part)?.Place.Seat.Id ?? "") && part is Parts.Global or Parts.Local) return body;
        if (!mounts.TryGetValue(part, out ScrollContainer? mount)) mounts[part] = mount = new ScrollContainer { Name = "SeatScroll", FollowFocus = true, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        PartGround.Wear(mount, part, open); if (body.GetParent() == mount) return mount;
        foreach (Control old in mount.GetChildren().OfType<Control>()) ChromeWidgets.Detach(old);
        // The part has the width of its seat, and what is wider scrolls in it. A column of signs is as narrow as they are, and a bar below it would cover some.
        if (part == Parts.Tools) { mount.HorizontalScrollMode = ScrollContainer.ScrollMode.ShowNever; mount.Resized += FitTools; }
        ChromeWidgets.Detach(body); body.SizeFlagsHorizontal = SizeFlags.ExpandFill; body.SizeFlagsVertical = FrameOwn.Line(part) ? SizeFlags.ShrinkBegin : SizeFlags.ExpandFill; mount.AddChild(body);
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
    private Room laidRoom; private PlanSet? laidSet; private bool laidFocus;

    // ----- the plan -----

    private void Planned(PlanSet set, Control? wasBar)
    {
        var window = root as Container;
        if (seats == null || window == null)
        {
            window = new PanelContainer { Name = "PlannedWindow", ThemeTypeVariation = OpenGround ? "FrameOpen" : "FrameGround" }; root = window; AddChild(window); MoveChild(window, 0); window.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
            if (OpenGround) window.AddChild(new GroundMask(this));
            seats = new Control { Name = "Seats", MouseFilter = MouseFilterEnum.Ignore }; window.AddChild(below); window.AddChild(seats); window.AddChild(above); seats.AddChild(pictures = PictureLayer());
        }
        // The ground of a window that shows no picture of the core has a margin for what is arranged in it; a plan has the whole window.
        if (!OpenGround) { var whole = (StyleBox)Theme.GetStylebox("panel", "FrameGround").Duplicate(); whole.ContentMarginLeft = whole.ContentMarginRight = whole.ContentMarginTop = whole.ContentMarginBottom = 0; window.AddThemeStyleboxOverride("panel", whole); }
        // A window move is for what a person opens and closes, not for another arrangement of the whole window.
        bool otherRoom = Room != laidRoom, anew = !ReferenceEquals(set, laidSet) || Model.FocusMode != laidFocus; (laidSet, laidFocus) = (set, Model.FocusMode);
        Vector2 size = Window is { X: > 0, Y: > 0 } real ? real : new Vector2(1280, 720);
        ViewFrame wasGlobal = Global, wasLocal = Local; string? writing = Room == laidRoom ? Written() : null; writing ??= wrote; wrote = null; laidRoom = Room; paneScrolls.Clear(); localLayout = null; pairWant = () => 0;
        // What lies in Local's slot under a picture of the core is a part of its own here (FrameOwn.Local); else the content is the picture itself.
        Laps.Step("TopBar"); if (barStays) BarStands(wasBar!); else TopBar(); Laps.Step("views"); if (ReferenceEquals(wasBar, topBar)) wasBar = null;
        // The views stay from one room to the next, with what the host has put on them.
        bool stand = viewsFor.Stays(Tokens, Labels, OpenGround, LocalApart, globalContent, localContent) && IsInstanceValid(Global) && IsInstanceValid(Local);
        if (stand) { if (Global.Slot.GetNodeOrNull(PairPlaceButton) is { } placed) { Global.Slot.RemoveChild(placed); placed.QueueFree(); } }
        else { Global = View("Global", globalContent); Local = View("Local", LocalApart ? new Control { MouseFilter = MouseFilterEnum.Pass } : localContent); Global.Bare = Local.Bare = true; }
        WireViews(OpenGround, LocalApart, stand);
        if (!stand && window.GetNodeOrNull("BandPlace") is { } bandWas) { ChromeWidgets.Detach(band); ChromeWidgets.Detach(bandWas); bandWas.QueueFree(); }

        Laps.Step("standing, seats"); var standing = Standing().Where(one => needs?.Waits(one.Id) != true).ToList(); var ids = standing.ToDictionary(one => one.Id, StringComparer.Ordinal);
        seatedAs.Clear(); foreach (var one in standing) if (one.Stored != null) seatedAs[one.Stored] = one.Id;
        foreach (string gone in Seating.Now.SelectMany(seat => seat.Parts).Where(part => !ids.ContainsKey(part)).ToArray()) { Seating.Remove(gone); Unmount(gone); }
        Seating.Filled = Filled;
        foreach (var one in standing) if (!Seating.Has(one.Id)) Seating.Put(one.Id, one.Home);
        // Focus mode, then the pair at full size in a room that is made for something else, or by the key that maximises it.
        bool focused = Model.FocusMode, large = Model.PairMaximised || Room != Room.Solve && Model is { PairPlaced: true, PairPlace: "main" };
        bool look = Store.At?.Style != set.Style; SeatsTurn? turn = Enters(set, focused);
        Laps.Step("plan"); Places = planChoice.Lay(set, Room, jumbling, (of, plan) => focused ? of.Focus(plan) : large ? of.Large(plan) : plan, WindowNow(), settles > 0, PartStyles.Now, Safe.Report, third = WantsThird() ? PlanSet.Third : null, Stands, Store.Share); Seating.Take(Places);
        Laps.Step("seating"); turn?.Give(Seating); Seating.Written(writing, true); FollowModel(standing); if (!focused) Lessons();
        bool small = Places.Views.Any(view => view.Seat.Id == Seats.Corner); PlaceButton(small, !focused && !Model.PairMaximised);
        if (comes != null && Seating.Has(comes)) Seating.Show(comes); comes = null;
        // The notice has its slot in the bar that the frame made, while that one is on the screen; else it stands on its card.
        if (Of(Parts.Bar, null) != null || !Seating.Shows(Parts.Bar)) noticeSlot = null;
        // The text that is being written stays in sight and keeps the keyboard, also where a style or a layout opened something by itself.
        Seating.Written(writing, look);
        Laps.Step("tools"); ListTools(); MarkTools(); FitTools(); shut.Clear(); foreach (Pane pane in panes.Values) if (pane.Openings != null && seatedAs.TryGetValue(pane.Id, out string? id) && Seating.Of(id) is { Drawer: true }) shut.Add(pane.Id);

        // First each seat that is gone gives its part back, then each part that has another seat goes there; the others are not touched.
        // A main view that has another place now takes its seat's control along, so nothing of it is let go.
        foreach (SeatNow seat in Seating.Now.Where(seat => seat.Open && IsMain(seat) && !boxes.ContainsKey(seat.Key)))
            if (boxes.FirstOrDefault(one => one.Value.View && one.Value.Part == seat.Front && Seating.Now.All(now => now.Key != one.Key)) is { Value: { } moves, Key: var from }) { boxes.Remove(from); boxes[seat.Key] = moves; moves.Called(seat.Key); }
        foreach (string key in boxes.Keys.Where(key => Seating.Now.All(seat => seat.Key != key)).ToArray())
        {
            boxes.Remove(key, out SeatBox? gone); gone!.Hold(null, Array.Empty<(string, Control)>());
            if (gone.View) { gone.QueueFree(); seats.RemoveChild(gone); } else { gone.Visible = false; resting[key] = gone; }
        }
        int order = 0, overViews = 0; Laps.Step("boxes");
        // The band has a control of its own, which takes no press beside its words: an empty box there would keep the views' upper edge from the pointer.
        foreach (SeatNow seat in Seating.Now.Where(seat => seat.Place.Seat.Id != Seats.Band).OrderBy(seat => seat.Place.Z))
        {
            if (!boxes.TryGetValue(seat.Key, out SeatBox? box))
            {
                bool view = IsMain(seat);
                if (!view && resting.Remove(seat.Key, out box)) boxes[seat.Key] = box; else seats.AddChild(boxes[seat.Key] = box = new SeatBox(seat.Key, view, ShowPart, CloseSeat));
            }
            using var lap = Laps.In(seat.Key); Pane[] drawn = seat.Fronts.Select(part => ids[part].Stored is { } stored ? panes.GetValueOrDefault(stored) : null).OfType<Pane>().ToArray();
            box.Hold(seat.Front, seat.Open ? seat.Fronts.Select(part => (part, Body: Mounted(part, ids[part].Body(), ids[part].Stored is { } of && panes.GetValueOrDefault(of)?.Openings != null))).Where(one => one.Body != null).Select(one => (one.part, one.Body!)).ToArray() : Array.Empty<(string, Control)>(), seat.SideBySide); box.Lay(seat, seat.Place.At, part => ids[part].Title, OpenGround && !seat.Drawer && (drawn.Any(pane => pane.Openings != null) || Places.Views.Any(view => view.At.Overlaps(seat.Place.At))));
            foreach (string part in seat.Open ? seat.Fronts : Array.Empty<string>()) if (ids[part].Body() is PanelStateBox { Content: INarrow fits }) fits.Narrow(seat.Place.At.Width < FrameFit.SideDockContentLeast(Tokens.Px("dock.width")));
            if (seat.Open) foreach (string part in seat.Fronts) if (ids[part].Stored is { } stored && panes.ContainsKey(stored) && box.Of(part) is ScrollContainer scroll) paneScrolls[stored] = scroll;
            // A part that lies round a view and over it, as a ring of orbits, leaves the view its presses.
            box.Through = !seat.Drawer && Places.Views.Any(view => view.Z < seat.Place.Z && view.At.Overlaps(seat.Place.At)) ? at => InView(at, seat.Place.Z) : null;
            seats.MoveChild(box, order++); if (Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer && seat.Place.Seat.Id != Seats.Third) overViews = order;
        }
        // What is drawn over the pictures lies above the main views and below all that stands higher.
        Laps.Step("PutGrips"); seats.MoveChild(pictures, overViews); PutGrips(); Laps.Step("band");
        foreach (Control? old in stand ? new[] { wasBar } : new Control?[] { wasGlobal, wasLocal, wasBar }) Spend(old); FreeSpent();
        // The band lies over the views and follows their edges, so it stays with them.
        if (stand && window.HasNode("BandPlace")) { if (bandInLine != (BandLine != null)) ShowStates(); PlaceBandAgain(); } else AddBand(window, Global, Tokens.Px("status.height"));
        window.MoveChild(above, -1); KeyCaps?.Dress();
        Laps.Step("BesideViews"); BesideViews = Places.Views.SelectMany(view => Beside(view)).ToArray();
        Laps.Step("LayLayers"); LayLayers(); Laps.Step("FollowSeats"); FollowSeats(anew, otherRoom, size); BarSeated();
    }

    // The bar and the line of keys have what their text makes them high, which is known once they stand. They only grow while the style, the size of the
    // text and the names below the signs are the same: a line whose names go since it is low would else come and go.
    private (string For, int Bar, int Keys) lines = ("", 0, 0);
    private bool LinesGrow()
    {
        if (plans == null || seats == null) return false;
        string now = $"{plans.Style}|{Tokens.DisplayScale}|{Tokens.Density}|{Tokens.ButtonNames.Mode}|{Labels}"; var was = lines; if (lines.For != now) lines = (now, 0, 0);
        int of(string part) => Seating.Of(part) is { Drawer: false, Open: true } seat && boxes.TryGetValue(seat.Key, out SeatBox? box) ? Math.Min(box.High(part), (int)Window.Y / 5) : 0;
        lines = (now, Math.Max(lines.Bar, of(Parts.Bar)), Math.Max(lines.Keys, of(Parts.Keys)));
        return (was.Bar, was.Keys) != (lines.Bar, lines.Keys);
    }

    // Where the core draws besides the pair: the openings in panes, in the frame's own pixels. The ground hears of them when they are laid out.
    private IReadOnlyList<PaneRect> openings = Array.Empty<PaneRect>();
    internal void OpeningsAt(IReadOnlyList<PaneRect> now) { if (openings.SequenceEqual(now)) return; openings = now; LayLayers(); }
    private void LayLayers()
    {
        if (Places is not { } places) return;
        IReadOnlyList<PaneRect> ground = ViewPanes.Ground(places.Window, places.Views.Select(OpeningOf).Concat(openings).ToArray()).Concat(BesideViews).ToArray();
        below.Laid(places, ground); above.Laid(places, ground); RingLayers();
    }
    // The view that has the keyboard, for a layer that draws the ring round it.
    private void RingLayers()
    {
        IRingedLayer[] ringed = LayersShown.OfType<IRingedLayer>().ToArray(); ViewFrame? chosen = null;
        foreach (ViewFrame? view in new[] { Global, Local }) if (view != null && IsInstanceValid(view)) { view.RingedOutside = ringed.Length > 0; if (view.Focused) chosen = view; }
        PaneRect? at = chosen == null ? null : Places?.Views.FirstOrDefault(view => view.Parts.Contains(chosen == Local ? Parts.Local : Parts.Global))?.At; foreach (IRingedLayer layer in ringed) layer.Ring(at);
    }

    // The views and the bar that the frame made for the last layout, freed when the next one has taken out what the host put into them.
    private readonly List<Control> spent = new();
    private void Spend(Control? made) { if (made != null && IsInstanceValid(made)) spent.Add(made); }
    private void FreeSpent() { foreach (Control made in spent) if (IsInstanceValid(made) && !made.IsQueuedForDeletion() && !made.IsInsideTree()) made.QueueFree(); spent.Clear(); }

    // Each room has its own parts in front, its own drawer and its own borders in each style, with Jumble and without, and has them again when the
    // solver comes back (SeatStore).
    private SeatStore? store;
    private SeatStore Store => store ??= new SeatStore(Sizes);
    private bool enters;
    private SeatsTurn? Enters(PlanSet set, bool focused)
    {
        var to = new SeatsAt(set.Style, Workspace, jumbling); SeatsAt? was = Store.At; Store.FromPlain(to, arranged); arranged = Array.Empty<string>();
        SeatsTurn? turn = Store.Turn(Seating, to, focused); if (was == null || turn == null) return turn;
        // What the arrangement of a room has open comes to the front when the room is seen for the first time; later the room's own word counts.
        enters = turn.First;
        if (turn.First || was.Value.Room != to.Room) foreach (string of in Model.Docks.Keys.Select(side => side.ToString()).Append("pane")) opened[of] = enters ? null : Arrives(of);
        return turn;
    }
    // A window without seats: what is on the screen when a room comes there was opened by nobody.
    private void PlainStands() { if (IsInsideTree()) Store.PlainShows(Workspace, OnScreen().Seen); }

    // ----- the borders between the seats -----

    private readonly Dictionary<(string Box, int First), SeatGrip> grips = new();
    // One that is dragged stays, and so does its press. Under an open drawer there is none.
    private void PutGrips()
    {
        if (Places is not { } places || seats == null) return;
        PaneRect[] over = Seating.Now.Where(seat => seat.Drawer && seat.Open).Select(seat => seat.Place.At).ToArray(); var stand = places.Edges.Where(edge => !over.Any(drawer => drawer.Overlaps(edge.At))).ToDictionary(edge => (edge.Box, edge.First));
        foreach (var (key, old) in grips.ToArray()) if (!stand.ContainsKey(key) && !old.Held) { grips.Remove(key); ChromeWidgets.Detach(old); old.QueueFree(); }
        foreach (var (key, edge) in stand)
        {
            if (!grips.TryGetValue(key, out SeatGrip? grip)) seats.AddChild(grips[key] = grip = new SeatGrip(edge.Row, () => EdgeAt(key)?.Size ?? 0, to => PullBorder(key, to), () => { Store.Drop(); dirty = true; }));
            grip.Lay(edge.At); seats.MoveChild(grip, -1);
        }
    }
    private PlanEdge? EdgeAt((string Box, int First) key) => Places?.Edges.FirstOrDefault(edge => (edge.Box, edge.First) == key);
    private void PullBorder((string Box, int First) key, int to)
    {
        if (plans == null || EdgeAt(key) is not { } edge || edge.Size == to) return;
        Store.Pull(planChoice.Drag(WindowNow(), PartStyles.Now, Stands, Store.Share, edge, to)); dirty = true;
    }
    private bool Stands(string part) => Seating.Has(part) && Filled(part);
    private PlanWindow WindowNow() { Vector2 size = Window is { X: > 0, Y: > 0 } real ? real : new Vector2(1280, 720); return new PlanWindow((int)size.X, (int)size.Y, Tokens.DisplayScale) { BarHigh = lines.Bar, KeysHigh = lines.Keys }; }

    // What the arrangement had open as it was chosen: what an act opens after that, in the same step, is another word.
    private (string Room, IReadOnlyDictionary<string, string?> Open)? arrived;
    private void Arrived() => arrived = (Workspace, Model.Docks.ToDictionary(dock => dock.Key.ToString(), dock => dock.Value.Open).Append(new("pane", Model.LastFree)).ToDictionary(one => one.Key, one => one.Value));
    private string? Arrives(string of) { if (arrived?.Room != Workspace) Arrived(); return arrived!.Value.Open.GetValueOrDefault(of); }
    // The layout of the lessons is Solve with Help open: it opens with the layout. The next room has a drawer of its own.
    private string? opens;
    private void Lessons()
    {
        string? now = Rooms.Opens(Workspace); if (now == opens) return;
        opens = now; if (now != null) Seating.Show(now, false);
    }

    // The plans go: every part leaves its seat, and the arrangement takes them.
    private void LeaveSeats()
    {
        if (seats == null) return;
        string? text = Model.FocusMode || Written() is not { } writes ? null : Standing().FirstOrDefault(one => one.Id == writes).Stored;
        // What each room had open is known for the next style.
        Store.Leaves(Seating); grips.Clear();
        foreach (SeatBox box in boxes.Values) box.Hold(null, Array.Empty<(string, Control)>()); EmptySeats(); viewsFor.Goes(); barFor.Goes(); BarBack();
        foreach (string part in mounts.Keys.ToArray()) Unmount(part);
        foreach (Control? made in new[] { Global, Local, topBar }) Spend(made); shut.Clear(); openings = Array.Empty<PaneRect>(); third = null; comes = null;
        ChromeWidgets.Detach(below); ChromeWidgets.Detach(above); boxes.Clear(); seats = null; Places = null; laidSet = null; BesideViews = Array.Empty<PaneRect>(); opened.Clear(); settles = 0; enters = false; opens = null;
        foreach (string one in Seating.Now.SelectMany(seat => seat.Parts).ToArray()) Seating.Remove(one);
        // The text that is being written is on the screen in the arrangement too. The window opens it there, so the arrangement stays the solver's own.
        if (text == null) return;
        if (dockPanels.FirstOrDefault(panel => panel.Id == text) is { } dock) Reveal(dock.Side, text); else Model.Bring(text);
    }

    // What the frame made for a style and stands nowhere goes with it.
    private void FreeAside() { foreach (Control? one in new Control?[] { below, above, tools, topBar, OnViews }.Concat(mounts.Values).Concat(named.Values.Select(layer => layer?.Body))) if (one != null && IsInstanceValid(one) && one.GetParent() == null) one.Free(); }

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
        bool entered = enters; enters = false;
        void See(string of, string? now)
        {
            bool first = !opened.TryGetValue(of, out string? was); opened[of] = now;
            if (!first && now != null && now != was && standing.FirstOrDefault(one => one.Stored == now).Id is { } part && !(entered && Seating.Of(part) is { Drawer: true })) Seating.Show(part, !entered);
        }
        foreach (var (side, dock) in Model.Docks) See(side.ToString(), dock.Open);
        // One that is brought again is wanted again, though it was the last one before.
        if (Model.Brought != broughtLast) { broughtLast = Model.Brought; opened["pane"] = null; }
        See("pane", Model.LastFree);
    }
    private int broughtLast;

    // The part comes to the front of its seat, over the views where its seat is a drawer now. One that has not come yet comes with it, and its
    // line says why (Needs); one that this window does not have is said. In `plain` its panel or its pane opens.
    private string? comes;
    public void ShowPart(string part) => ShowPart(part, false);
    private void ShowPart(string part, bool picked)
    {
        bool waits = needs?.Waits(part) == true; if (waits) needs!.Reach(part);
        if (waits && plans != null) { comes = part; if (picked) Seating.PutToolsAway(); dirty = true; return; }
        var one = Standing().FirstOrDefault(one => one.Id == part || one.Stored == part);
        if (one.Id == null) { Say((Parts.Of(part)?.Name ?? part) + " has no place in this window yet", true); return; }
        // Its place says where it is, and the second window comes forward.
        if (Away(one.Id)) surfaces!.Front(Parts.UnitOf(one.Id)!.Id);
        if (plans != null) { if (Drawing(one.Stored) ? picked && Seating.PutToolsAway() : picked ? Seating.Pick(one.Id) : Seating.Show(one.Id)) dirty = true; return; }
        if (one.Stored is not { } stored) return;
        if (dockPanels.FirstOrDefault(panel => panel.Id == stored) is { } dock) Reveal(dock.Side, stored); else if (!OpenSheet(one.Id, stored)) Model.Bring(stored);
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

    // Whether a point is a view's that stands below `over`: its picture, what stands round it, or what lies over its picture.
    private bool InView(Vector2 at, int over) => Places is { } places && places.Views.Any(view => view.Z < over && view.At.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y))
        && (OpeningOf(view) is var open && !open.Contains((int)Math.Floor(at.X), (int)Math.Floor(at.Y)) || FormOf(view).Outline.Contains(at.X - open.X, at.Y - open.Y)
            || (view.Parts.Contains(Parts.Local) ? Local : Global) is var frame && PointerAt.Under(frame, at) is { } on && !Own(frame, on, at)));

    // ----- what stands round a view -----

    private readonly Dictionary<string, (Control Round, int Width)> round = new(StringComparer.Ordinal);
    // What stands round a view now: a control that was freed is none, whether its package said so or not.
    private (Control Round, int Width)? RoundOf(string view) => round.TryGetValue(view, out var one) && IsInstanceValid(one.Round) && !one.Round.IsQueuedForDeletion() ? one : null;
    /// <summary>`control` stands round a main view (Parts.Global, Parts.Local): it has the view's whole place, and the opening stands inside it, `width`
    /// pixels in from each side, for as long as the control is there (RoundRoom). It stays through every layout, room and style. Null takes it away
    /// and gives it back to its package; one that is freed gives its strip back by itself.</summary>
    public void RoundView(string view, Control? control, int width = 0)
    {
        if (view is not (Parts.Global or Parts.Local)) throw new ArgumentException(view + " is no main view");
        if (control == null) round.Remove(view); else if (!round.TryGetValue(view, out var was) || was.Round != control) { round[view] = (control, width); control.TreeExiting += () => RoundGoes(view, control); } else round[view] = (control, width);
        RoundChanged();
    }
    private void RoundChanged()
    {
        PutRound(); if (Places == null) return;
        BesideViews = Places.Views.SelectMany(Beside).ToArray(); LayLayers();
    }
    // It leaves the tree at each layout too, and comes back with it: what has become of it is known once this is over.
    private void RoundGoes(string view, Control control) => Callable.From(() =>
    {
        if (!IsInstanceValid(this) || !round.TryGetValue(view, out var one) || one.Round != control || RoundOf(view) != null) return;
        round.Remove(view); RoundChanged();
    }).CallDeferred();
    private void PutRound()
    {
        foreach (var (view, frame) in new[] { (Parts.Global, Global), (Parts.Local, Local) })
        {
            if (frame == null || !IsInstanceValid(frame)) continue;
            // Local's picture is the upper part of its slot where its lines stand below it.
            bool inner = frame == Local && localLayout != null && IsInstanceValid(localLayout) && frame.Slot.IsAncestorOf(localLayout); RoundPlace place = inner ? localLayout!.Place : frame.Place;
            var one = RoundOf(view); place.Put(one?.Round, one?.Width ?? 0);
        }
    }
    private PaneRect OpeningOf(Place view) => view.Parts.Count > 0 && RoundOf(view.Parts[0]) is { } one ? RoundRoom.Opening(view.At, one.Width) : view.At;
}
