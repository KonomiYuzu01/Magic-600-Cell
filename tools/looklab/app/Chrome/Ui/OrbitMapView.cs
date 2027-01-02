using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.64, .85, .88): the part `map`. 35 tiles in two groups, in the solver's own order and apart from it in
// the rail's (PlanMap has the words, MapPlaces the places), the line for tomorrow over them, and the page of the orbit that was pressed beside
// them. What is pressed for a lock or for the working orbit is the rail's to ask and to send (IRailSource).
public sealed partial class OrbitMapView : VBoxContainer, IPartControl
{
    private static readonly string[] PageKeys = [.. PlanFields.Keys, "W"];
    private readonly PlanMap map; private readonly Func<TokenSet> tokens; private readonly MapTiles tiles; private readonly PlanTextBox? tomorrow; private readonly PlanFields? fields;
    private readonly HBoxContainer head = new() { Name = "MapHead" }; private readonly Label count; private readonly PlanAsk asks;
    private readonly Control stack = new() { Name = "MapStack", ClipContents = true, SizeFlagsVertical = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore };
    private readonly PanelContainer page = new() { Name = "MapPage", ThemeTypeVariation = "RailGround", Visible = false, MouseFilter = MouseFilterEnum.Stop };
    private readonly VBoxContainer inside = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill }; private readonly Label title; private readonly Button? works;
    private bool on, due = true, asking, left;

    // plan, picks and body are null in the sample, which has no plan and opens the page on its rail. body: the orbit's page in the open solve.
    public OrbitMapView(IRailSource source, Func<IReadOnlyList<RailCell>> cells, OrbitPlan? plan, IPlanPicks? picks, OrbitPageView? body, Func<TokenSet> tokens)
    {
        (map, this.tokens, Name, SizeFlagsVertical) = (new PlanMap(source, cells, plan), tokens, "OrbitMap", SizeFlags.ExpandFill); HelpTopics.Mark(this, "orbit");
        count = ChromeWidgets.Text("", "MicroLabel", true); (count.Name, count.SizeFlagsHorizontal) = ("MapCount", SizeFlags.ExpandFill); head.AddChild(count); AddChild(head);
        if (plan != null)
        {
            head.AddChild(Back); Back.Name = "MapBack";
            AddChild(tomorrow = new PlanTextBox(plan, Parts.Map, "MapTomorrow", "Line for tomorrow", "What you mean to do next time. It stands here when this solve is opened again", tokens)); tomorrow.Left += () => tiles!.GrabFocus();
        }
        AddChild(asks = new PlanAsk(Parts.Map, "MapAsk", tokens)); AddChild(stack);
        stack.AddChild((tiles = new MapTiles(map, tokens)).Scroll); stack.AddChild(page); stack.Resized += Lay;
        tiles.PageOpen = () => Orbit != null; tiles.Pressed += orbit => Press(orbit); tiles.Locked += orbit => { asking = true; source.Lock(orbit); Refresh(); }; tiles.Key += Keyed;
        title = ChromeWidgets.Text("", "AccentLabel", true); title.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        var room = new ScrollContainer { Name = "MapPageScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true }; page.AddChild(room); room.AddChild(inside);
        if (plan != null && picks != null && body != null)
        {
            var top = new HBoxContainer(); inside.AddChild(top); top.AddChild(title);
            works = new OwnedButton("MapWorkHere", PlanWords.WorkHere, "Make this the orbit that you work with (W)"); works.Pressed += WorkHere; top.AddChild(works);
            var close = new OwnedButton("MapPageClose", "\u00d7", "Close this page (Esc)"); close.Pressed += () => ClosePage(true); top.AddChild(close);
            inside.AddChild(fields = new PlanFields(plan, picks, Parts.Map, "Plan", tokens)); fields.Left += () => tiles.GrabFocus(); inside.AddChild(body);
            plan.Changed += Tell;
        }
        facts = body;
        source.Changed += Tell; PartStyles.Changed += Dress; Dress();
    }

    public override void _Notification(int what) { if (what != NotificationPredelete) return; map.Source.Changed -= Tell; if (map.Plan is { } plan) plan.Changed -= Tell; PartStyles.Changed -= Dress; }

    private readonly OrbitPageView? facts;
    // The orbit whose page opens or closes here, for who reads its positions.
    public event Action<int?>? Opened;
    // The sample's press: its rail takes it.
    public Action<int>? Sample { get; set; }
    public DeskBack Back { get; } = new();
    public int? Orbit { get; private set; }
    // Whether the question that stands was asked by a press here, so that the rail does not ask it a second time.
    public bool Asks => asking && map.Source.Question != null && IsVisibleInTree();

    public Control Body => this;
    public string Id => Parts.Map;
    public string Title => PlanWords.MapTitle;
    public bool Filled => true;
    public PartNeed Need { get; } = new(SolveKind.OrbitFinished, "The orbits stand here in your own order");
    public bool MayLeave => false;
    public event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public bool On => on;
    public void Shown(bool now) { on = now; if (on && due) Refresh(); }

    // The tiles have the keyboard of the part.
    public void Take() => tiles.GrabFocus();
    public void Choose(int orbit) => tiles.Choose(orbit);

    private void Dress()
    {
        if (!IsInstanceValid(this)) return;
        int gap = PartStyles.Stands ? PartStyles.Now.Of(Parts.Map).Gap : tokens().Px("space.1"); AddThemeConstantOverride("separation", gap); inside.AddThemeConstantOverride("separation", gap);
        tiles.Lay(); Tell();
    }
    private void Tell() { if (!IsInstanceValid(this)) return; due = true; if (on || map.Plan == null) Refresh(); }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        due = false; count.Text = count.TooltipText = map.Head; tiles.Tell();
        tomorrow?.Show(map.Plan?.Tomorrow);
        // A question that another press asked stands where that one was.
        if (map.Source.Question is not { } ask) { asking = false; asks.Show(null, "", "", "", _ => { }); }
        else if (asking) asks.Show(ask, ask.Words, ask.Yes, ask.No, yes => { map.Source.Answer(yes); Refresh(); });
        if (Orbit is not { } orbit || fields == null) return;
        MapTile tile = map.Tile(orbit); title.Text = title.TooltipText = tile.Name + (tile.Says.Length > 0 ? " · " + tile.Says : "") + (PlanWords.Lock(tile.Lock) is { } held ? " · " + held : "");
        works!.Disabled = tile.Works || map.Source.Off; works.TooltipText = tile.Works ? "You work here" : map.Source.Off ? SolveRail.JumbleOff : "Make this the orbit that you work with (W)";
        fields.Refresh(); facts?.Refresh();
    }

    // ----- the page -----

    private void Press(int orbit)
    {
        if (map.Plan == null) { Sample?.Invoke(orbit); Refresh(); return; }
        if (Orbit == orbit) { ClosePage(true); return; }
        OpenPage(orbit);
    }

    public void OpenPage(int orbit)
    {
        if (fields == null) return;
        Orbit = orbit; left = tiles.Of(orbit) is { } at && at.Position.X + at.Size.X / 2 > tiles.Size.X / 2;
        tiles.Choose(orbit); fields.Show(orbit); page.Visible = true; Lay(); Opened?.Invoke(orbit); Refresh();
    }

    public void ClosePage(bool back)
    {
        if (Orbit == null) return;
        Orbit = null; fields?.Show(null); page.Visible = false; Opened?.Invoke(null);
        if (back && tiles.IsVisibleInTree()) tiles.GrabFocus();
    }

    // Escape closes the page first, and only then whatever the part stands in. False: nothing of it is open here.
    public bool Escape()
    {
        if (Orbit == null || !IsVisibleInTree()) return false;
        if (GetViewport()?.GuiGetFocusOwner() is { } owner && !IsAncestorOf(owner)) return false;
        ClosePage(true); return true;
    }

    // It lies over the tiles at the side where the pressed one is not, so that no tile moves for it. In a narrow part it takes the whole room.
    private void Lay()
    {
        Vector2 size = stack.Size; (tiles.Scroll.Position, tiles.Scroll.Size) = (Vector2.Zero, size);
        float scale = Math.Max(1, (float)tokens().DisplayScale), least = 260 * scale, wide = size.X < least * 1.7f ? size.X : Math.Clamp(size.X * .55f, least, size.X);
        (page.Position, page.Size) = (new Vector2(left && wide < size.X ? 0 : size.X - wide, 0), new Vector2(wide, size.Y));
    }

    private void WorkHere() { if (Orbit is { } orbit) Work(orbit); }
    public void Work(int orbit)
    {
        if (map.Tile(orbit).Works) return;
        asking = true; map.Source.Press(orbit); Refresh();
    }

    // ----- the keys -----

    private void Keyed(int orbit, string key)
    {
        if (map.Plan is not { } plan) return;
        switch (key)
        {
            case "Enter" or "Kp Enter": plan.PutLast(orbit); tiles.Own(); break;
            case "Alt+Left" or "Alt+Up": plan.Move(orbit, -1); tiles.Own(); break;
            case "Alt+Right" or "Alt+Down": plan.Move(orbit, 1); tiles.Own(); break;
            case "Delete": if (plan.Order.Contains(orbit)) { plan.Without(orbit); tiles.Own(); } break;
            case "Space": Press(orbit); break;
            case "L": asking = true; map.Source.Lock(orbit); Refresh(); break;
            case "W": Work(orbit); break;
            default: if (Orbit != orbit) OpenPage(orbit); fields!.Key(key); break;
        }
    }

    // The keys of the page reach it from its buttons too, and never from a field that is typed in. A key that the control with the keyboard did
    // not take comes here before the window's own keys do.
    public override void _ShortcutInput(InputEvent @event)
    {
        if (Orbit is not { } orbit || @event is not InputEventKey { Pressed: true, Echo: false, MetaPressed: false } key || !IsVisibleInTree()) return;
        if (GetViewport().GuiGetFocusOwner() is not { } owner || owner is LineEdit or TextEdit || !IsAncestorOf(owner)) return;
        string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (name != "Escape" && !PageKeys.Contains(name)) return;
        GetViewport().SetInputAsHandled();
        if (name == "Escape") ClosePage(true); else if (name == "W") Work(orbit); else fields!.Key(name);
    }
}

// The 35 tiles, drawn as one control. Nothing moves under the pointer: while it rests here only the solver's own act moves a tile.
public sealed partial class MapTiles : Control, IKeepsKeys
{
    private static readonly string[] Moves = ["Up", "Down", "Left", "Right", "Home", "End"], Acts = ["Enter", "Kp Enter", "Space", "Delete", "Alt+Up", "Alt+Down", "Alt+Left", "Alt+Right", "L", "W", .. PlanFields.Keys];
    private const int Gap = 4;
    private readonly PlanMap map; private readonly Func<TokenSet> tokens; private MapPlaces places = MapPlaces.Of([], [], 1, 1, 1, 1, 0);
    private IReadOnlyList<MapTile> placed = [], others = []; private Dictionary<int, MapTile> by = new(); private (string Order, float Width) laid; private bool own, waits;
    private int? under, pressed, aim; private bool onLock, aims;

    public MapTiles(PlanMap map, Func<TokenSet> tokens)
    {
        (this.map, this.tokens, Name, FocusMode, SizeFlagsHorizontal) = (map, tokens, "MapTiles", FocusModeEnum.All, SizeFlags.ExpandFill);
        Scroll = new ScrollContainer { Name = "MapScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled }; Scroll.AddChild(this);
        MouseExited += () => { (under, onLock, aims) = (null, false, false); TooltipText = ""; if (waits) Tell(); QueueRedraw(); };
        FocusEntered += () => { Chosen ??= placed.Concat(others).Select(tile => (int?)tile.Orbit).FirstOrDefault(); QueueRedraw(); }; FocusExited += QueueRedraw;
        Resized += () => { if (Mathf.Abs(Size.X - laid.Width) > .5f) Lay(); };
    }

    public ScrollContainer Scroll { get; }
    // Escape is the map's own while the page of an orbit lies over it.
    public Func<bool> PageOpen { get; set; } = () => false;
    // The tile that the keys are at.
    public int? Chosen { get; private set; }
    public event Action<int>? Pressed, Locked;
    public event Action<int, string>? Key;
    public Rect2? Of(int orbit) => places.Tiles.Where(tile => tile.Orbit == orbit).Select(tile => (Rect2?)Box(tile.At)).FirstOrDefault();
    public MapTile? Tile(int orbit) => by.GetValueOrDefault(orbit);
    private static Rect2 Box(PaneRect at) => new(at.X, at.Y, at.Width, at.Height);

    // The solver moved a tile: the new order comes at once, wherever the pointer is.
    public void Own() { own = true; Tell(); own = false; if (Chosen is { } orbit) Into(orbit); }

    public void Tell()
    {
        var (first, second) = map.Tiles(); by = first.Concat(second).ToDictionary(tile => tile.Orbit);
        string order = Order(first, second); bool rests = under != null && IsVisibleInTree() && GetGlobalRect().HasPoint(GetGlobalMousePosition());
        // The same tiles have their words of now; where each stands waits until the pointer leaves.
        if (order != laid.Order && rests && !own && laid.Order != null) { waits = true; (placed, others) = (placed.Select(tile => by[tile.Orbit]).ToArray(), others.Select(tile => by[tile.Orbit]).ToArray()); QueueRedraw(); return; }
        (placed, others, waits) = (first, second, false); if (order != laid.Order || jumbled != map.Source.Off) Lay(); else QueueRedraw();
    }
    private bool jumbled;
    private static string Order(IReadOnlyList<MapTile> first, IReadOnlyList<MapTile> second) => string.Join(",", first.Select(tile => tile.Orbit)) + "|" + string.Join(",", second.Select(tile => tile.Orbit));

    public void Choose(int orbit) { if (Chosen != orbit) { Chosen = orbit; QueueRedraw(); } Into(orbit); }
    private void Into(int orbit)
    {
        if (Of(orbit) is not { } at || Scroll.Size.Y < 1) return;
        if (at.Position.Y < Scroll.ScrollVertical) Scroll.ScrollVertical = (int)at.Position.Y; else if (at.End.Y > Scroll.ScrollVertical + Scroll.Size.Y) Scroll.ScrollVertical = (int)(at.End.Y - Scroll.Size.Y);
    }

    // ----- the look: inks, type and gaps of the style -----

    private static Color Ink(string role) => PartDress.Ink(Parts.Map, role);
    private (Font Font, int Size) Face(TextRole role) => PartDress.Face(Parts.Map, role, tokens());
    private static float Wide((Font Font, int Size) face, string text) => face.Font.GetStringSize(text, HorizontalAlignment.Left, -1, face.Size).X;
    private static float High((Font Font, int Size) face) => face.Font.GetHeight(face.Size);
    private int Inset => Math.Max(Gap, PartStyles.Now.Of(Parts.Map).Inset);

    public void Lay()
    {
        if (!PartStyles.Stands) return;
        jumbled = map.Source.Off; var number = Face(TextRole.Number); var name = Face(TextRole.Value); var small = Face(TextRole.Hint);
        // As wide as the longest words of the two lines need; what is the solver's own is shortened.
        float least = 2 * Inset + Wide(number, "35") + Wide(name, "O00") + High(name) + 3 * Gap + Math.Max(Wide(name, jumbled ? PlanWords.JumbleLeft : OrbitPlan.NotYet), Wide(name, "7,200 left"));
        int high = (int)Mathf.Ceil(High(name) + High(small) + 2 * Gap + 3 * Gap), head = (int)Mathf.Ceil(High(Face(TextRole.Label)) + 2 * Gap);
        places = MapPlaces.Of(placed.Select(tile => tile.Orbit).ToArray(), others.Select(tile => tile.Orbit).ToArray(), (int)Size.X, (int)Mathf.Ceil(least), high, head, Gap);
        laid = (Order(placed, others), Size.X);
        if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, places.High)) CustomMinimumSize = new Vector2(0, places.High);
        QueueRedraw();
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands) return;
        using var lap = Laps.On ? Laps.In("map, drawn") : default;
        var label = Face(TextRole.Label); float from = Scroll.ScrollVertical, to = from + Scroll.Size.Y;
        void Head(string words, int top, int count) => DrawString(label.Font, new Vector2(Inset, top + Gap + label.Font.GetAscent(label.Size)), NumberKeeper.Flow(label.Font, label.Size, $"{words} · {count}", Size.X - 2 * Inset, 1), HorizontalAlignment.Left, -1, label.Size, Ink(PartCell.Dim));
        if (map.Plan != null)
        {
            Head(SolverOrder.Placed, places.HeadPlaced, placed.Count); Head(SolverOrder.Unplaced, places.HeadOthers, others.Count);
            if (placed.Count == 0 && map.Orders) DrawString(label.Font, new Vector2(Inset, places.HeadOthers - places.Tiles[0].At.Height / 2), NumberKeeper.Flow(label.Font, label.Size, PlanWords.DropHere, Size.X - 2 * Inset, 1), HorizontalAlignment.Left, -1, label.Size, Ink(PartCell.Off));
        }
        foreach (var (orbit, at) in places.Tiles) if (at.Bottom >= from && at.Y <= to && by.TryGetValue(orbit, out MapTile? tile)) DrawTile(tile, Box(at));
        if (aims) DrawAim();
        if (HasFocus()) DrawRect(new Rect2(0, from, Size.X, Math.Max(1, Math.Min(Size.Y, Scroll.Size.Y))), Ink("accent.line"), false, 1);
    }

    private void DrawTile(MapTile tile, Rect2 box)
    {
        bool chosen = tile.Orbit == Chosen && HasFocus(), hovers = tile.Orbit == under; var name = Face(TextRole.Value); var number = Face(TextRole.Number); var small = Face(TextRole.Hint);
        string plain = tile.Aside ? PartCell.Off : tile.Works ? "accent.line" : PartCell.Plain, dim = tile.Aside ? PartCell.Off : PartCell.Dim;
        if (RowGround.Form != null) RowGround.Draw(this, box, (tile.Works ? PartStates.Chosen : 0) | (hovers ? PartStates.Hover : 0) | (chosen ? PartStates.Focus : 0));
        else { if (tile.Finished) DrawRect(box, Ink("ground.raised")); DrawRect(box.Grow(tile.Works || chosen ? -1 : -.5f), Ink(tile.Works ? "accent.line" : chosen ? "mark.selected" : hovers ? "mark.hovered" : "line.region"), false, tile.Works || chosen ? 2 : 1); }
        float x = box.Position.X + Inset, right = box.End.X - Inset, line = box.Position.Y + Gap + name.Font.GetAscent(name.Size);
        if (tile.Number is { } place) { string digits = NumberKeeper.Flow(number.Font, number.Size, place.ToString(System.Globalization.CultureInfo.InvariantCulture), Size.X, 1); DrawString(number.Font, new Vector2(x + Wide(number, "35") - Wide(number, digits), line), digits, HorizontalAlignment.Left, -1, number.Size, Ink(dim)); }
        x += Wide(number, "35") + Gap; DrawString(name.Font, new Vector2(x, line), tile.Name, HorizontalAlignment.Left, -1, name.Size, Ink(plain)); x += Wide(name, "O00") + Gap;
        DrawLock(tile, LockBox(box), hovers);
        float says = Wide(name, tile.Says), room = right - x - High(name) - Gap; string words = NumberKeeper.Flow(name.Font, name.Size, tile.Says, Math.Max(1, room), 1);
        DrawString(name.Font, new Vector2(right - Math.Min(says, Wide(name, words)), line), words, HorizontalAlignment.Left, -1, name.Size, Ink(tile.Left == null && !map.Source.Off ? PartCell.Pending : dim));
        // What is left as a length, the same form in each tile; where it is not known there is none, and where none is left the track is whole and plain.
        var track = new Rect2(box.Position.X + Inset, box.Position.Y + Gap + High(name) + 1, box.Size.X - 2 * Inset, Gap - 1);
        DrawRect(track, Ink("line.region"), tile.Finished); if (!tile.Finished) DrawRect(track, Ink("line.region"), false, 1);
        if (tile.Share > 0) DrawRect(new Rect2(track.Position, new Vector2(Math.Max(1, track.Size.X * (float)tile.Share), track.Size.Y)), Ink("orbit.residual"));
        float low = track.End.Y + Gap + small.Font.GetAscent(small.Size), end = right;
        foreach (var (text, ink) in new[] { (tile.Time, dim), (tile.Aside ? PlanWords.Aside : null, PartCell.Off) })
            if (text != null) { end -= Wide(small, text); DrawString(small.Font, new Vector2(end, low), text, HorizontalAlignment.Left, -1, small.Size, Ink(ink)); end -= 2 * Gap; }
        if (tile.Note != null && end > box.Position.X + Inset) DrawString(small.Font, new Vector2(box.Position.X + Inset, low), NumberKeeper.Flow(small.Font, small.Size, tile.Note, end - box.Position.X - Inset, 1), HorizontalAlignment.Left, -1, small.Size, Ink(dim));
    }

    // A lock is a closed padlock and a part of one an open, wider one, as on the rail. An open orbit shows one under the pointer only, where a press locks it.
    private Rect2 LockBox(Rect2 box) { float high = High(Face(TextRole.Value)); return new Rect2(box.Position.X + Inset + Wide(Face(TextRole.Number), "35") + Wide(Face(TextRole.Value), "O00") + 2 * Gap, box.Position.Y + Gap, high, high); }
    private void DrawLock(MapTile tile, Rect2 at, bool hovers)
    {
        if (!map.Source.Locks || tile.Lock is not { } held || held == OrbitLock.None && !hovers) return;
        RailCells.Padlock(this, at.GetCenter(), held == OrbitLock.Partial ? ProtectionKinds.None : ProtectionKinds.Orbit, _ => Ink(held == OrbitLock.None ? "mark.hovered" : "mark.protected"), held == OrbitLock.Partial);
        if (hovers && onLock) DrawRect(at, Ink("mark.hovered"), false, 1);
    }

    // Where the tile that is carried would go: a line before the tile at the gap, or round the group of those without a place.
    private void DrawAim()
    {
        Color ink = Ink("accent.line");
        if (aim is not { } gap) { DrawRect(Box(places.Others).Grow(-1), ink, false, 2); return; }
        if (placed.Count == 0) { DrawRect(Box(places.Placed).Grow(-1), ink, false, 2); return; }
        Rect2 at = Box(places.Tiles[Math.Min(gap, placed.Count - 1)].At); bool behind = gap == placed.Count;
        if (places.Columns == 1) { float y = behind ? at.End.Y + Gap / 2f : at.Position.Y - Gap / 2f; DrawLine(new Vector2(at.Position.X, y), new Vector2(at.End.X, y), ink, 3); }
        else { float x = behind ? at.End.X + 1 : Math.Max(1, at.Position.X - Gap / 2f); DrawLine(new Vector2(x, at.Position.Y), new Vector2(x, at.End.Y), ink, 3); }
    }

    // ----- the pointer -----

    private int? At(Vector2 at) => places.At((int)at.X, (int)at.Y);
    private bool LockAt(Vector2 at, int orbit) => map.Source.Locks && by.GetValueOrDefault(orbit)?.Lock != null && Of(orbit) is { } box && LockBox(box).HasPoint(at);

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventKey { Pressed: true, MetaPressed: false } key)
        {
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (!Keeps(name) || name == "Escape") return;
            AcceptEvent();
            if (Moves.Contains(name)) { if (Chosen is { } now && places.Step(now, name) is { } to) Choose(to); }
            else if (!key.Echo || name.StartsWith("Alt+", StringComparison.Ordinal)) { if (Chosen is { } orbit) { if (map.Plan == null) { if (name is "Enter" or "Kp Enter" or "Space") Pressed?.Invoke(orbit); } else Key?.Invoke(orbit, name); } }
        }
        else if (@event is InputEventMouseMotion motion)
        {
            int? now = At(motion.Position); bool lockNow = now is { } one && LockAt(motion.Position, one);
            if (now != under || lockNow != onLock) { (under, onLock) = (now, lockNow); TooltipText = now is { } tip && by.TryGetValue(tip, out MapTile? of) ? map.Tip(of, lockNow) : ""; QueueRedraw(); }
        }
        else if (@event is InputEventMouseButton { ButtonIndex: MouseButton.Left } button)
        {
            AcceptEvent(); int? at = At(button.Position);
            // A press counts when it is let go on the same tile, so that a tile can be dragged. The second press of a double click is none.
            if (button.Pressed) { pressed = button.DoubleClick ? null : at; if (at is { } chosen) Chosen = chosen; QueueRedraw(); return; }
            int? was = pressed; pressed = null;
            if (at is not { } orbit || was != orbit) return;
            if (LockAt(button.Position, orbit)) Locked?.Invoke(orbit); else Pressed?.Invoke(orbit);
        }
    }
    public bool Keeps(string key) => Moves.Contains(key) || Acts.Contains(key) || key == "Escape" && PageOpen();

    // An orbit is carried as its typed reference, so that it can go into the editor too, and a cell of the rail can come here.
    public static int? Carried(Variant data) => data.VariantType != Variant.Type.String ? null
        : Enumerable.Range(0, OrbitAtlas.Count).Where(id => SixCsService.Reference("orbit", OrbitAtlas.Name(id)) == data.AsString()).Select(id => (int?)id).FirstOrDefault();

    public override Variant _GetDragData(Vector2 atPosition)
    {
        if (At(atPosition) is not { } orbit) return default;
        pressed = null; SetDragPreview(ChromeWidgets.Text(OrbitAtlas.Name(orbit), "ReadoutLabel"));
        return SixCsService.Reference("orbit", OrbitAtlas.Name(orbit));
    }

    public override bool _CanDropData(Vector2 atPosition, Variant data)
    {
        if (!map.Orders || Carried(data) == null) return false;
        int? gap = places.Gap((int)atPosition.X, (int)atPosition.Y, placed.Select(tile => tile.Orbit).ToArray());
        carriedAt = GetGlobalTransform() * atPosition; if (!aims || aim != gap) { (aims, aim) = (true, gap); QueueRedraw(); }
        return true;
    }

    public override void _DropData(Vector2 atPosition, Variant data)
    {
        aims = false; QueueRedraw();
        if (Carried(data) is not { } orbit || map.Plan is not { } plan) return;
        int? gap = places.Gap((int)atPosition.X, (int)atPosition.Y, placed.Select(tile => tile.Orbit).ToArray());
        if (gap is { } to) plan.Put(orbit, to); else if (plan.Order.Contains(orbit)) plan.Without(orbit);
        Chosen = orbit; Own();
    }

    // A tile that is carried to the upper or lower edge of the list brings what is beyond it into sight.
    private const int Edge = 28; private const float Speed = 420; private float rest; private Vector2 carriedAt;
    public override void _Notification(int what)
    {
        if (what == NotificationDragBegin) { rest = 0; SetProcess(IsVisibleInTree() && map.Orders && Carried(GetViewport().GuiGetDragData()) != null); }
        else if (what == NotificationDragEnd) { SetProcess(false); if (aims) { aims = false; QueueRedraw(); } }
    }
    public override void _Ready() => SetProcess(false);
    public override void _Process(double delta)
    {
        Rect2 seen = Scroll.GetGlobalRect(); Vector2 at = carriedAt;
        if (!aims || !seen.HasPoint(at)) return;
        float way = at.Y < seen.Position.Y + Edge ? -1 : at.Y > seen.End.Y - Edge ? 1 : 0; rest = way == 0 ? 0 : rest + way * Speed * (float)delta;
        if (Math.Abs(rest) < 1) return;
        int step = (int)rest; rest -= step; Scroll.ScrollVertical += step;
    }
}
