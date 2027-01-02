using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The owner's answers of 31 December 2026 in the window's frame: the band of special states over the views (Q1.4), the thick frame
// around the pane that has the keyboard and the row of key caps at the bottom (Q2.2), and the drawer of a side panel (Q2.1). What each
// one shows is decided in StateBand, KeyRow, ViewChoice, FrameModel and FrameFit.
public sealed partial class ChromeFrame
{
    // ----- the band of special states -----

    public StateBand States { get; } = new();
    public const string BandName = "StateBand";
    private readonly HFlowContainer band = new() { Name = BandName };
    private FitScroll? bandPart;
    private bool bandInLine;

    // It lies over the top edge of the views' pictures, below the heads of their panes, so no view moves or shrinks when it comes or goes. What
    // takes a press at that edge, a view's marks and the panel in the place of a closed opening, stands below it meanwhile (ViewFrame.Covered).
    private void AddBand(Container window, Control centre, int line)
    {
        ChromeWidgets.Detach(band);
        var ground = new PanelContainer { ThemeTypeVariation = "BandGround" }; ground.AddChild(band);
        bandPart = new FitScroll(ground, "StateBandScroll", line);
        var over = new Container { Name = "BandPlace", MouseFilter = MouseFilterEnum.Ignore }; window.AddChild(over); over.AddChild(bandPart);
        over.SortChildren += PlaceBand; ground.MinimumSizeChanged += PlaceBandAgain;
        foreach (Control part in new Control[] { centre, Global, Local, Global.Slot, Local.Slot }.Distinct()) part.ItemRectChanged += () => PlaceBandAgain();
        band.AddThemeConstantOverride("h_separation", Tokens.Px("space.3")); band.AddThemeConstantOverride("v_separation", 0);
        ShowStates();
    }

    private void PlaceBandAgain() { if (bandPart is { } part && IsInstanceValid(part) && part.GetParent() is Container over) over.QueueSort(); }

    // The line that the plan gives the band for itself, or null where it lies over the views.
    private Place? BandLine => Places is { } places && places.Of(Parts.Band) is { } line && !places.Views.Any(view => view.At.Overlaps(line.At)) ? line : null;

    // As wide as the views that stand at the top, without what a drawer covers of them; of many states it scrolls rather than hide a picture.
    private void PlaceBand()
    {
        using var lap = Laps.In("PlaceBand");
        if (bandPart is not { Visible: true } part) { foreach (ViewFrame view in new[] { Global, Local }) Cover(view, 0); return; }
        ViewFrame[] views = new[] { Global, Local }.Where(view => view.IsVisibleInTree()).OrderBy(view => view.GetGlobalRect().Position.Y).ToArray();
        if (views.Length == 0) return;
        // In a plan that gives it a line of its own it has that line, and no view moves for it.
        if (BandLine is { } line) { part.GlobalPosition = GetGlobalRect().Position + new Vector2(line.At.X, line.At.Y); part.Size = new Vector2(line.At.Width, line.At.Height); return; }
        Rect2[] row = views.Where(view => view.GetGlobalRect().Position.Y < views[0].GetGlobalRect().End.Y - 1).Select(view => view.Slot.GetGlobalRect()).ToArray();
        float left = row.Min(slot => slot.Position.X), right = row.Max(slot => slot.End.X), top = row.Max(slot => slot.Position.Y), low = row.Min(slot => slot.End.Y);
        if (drawer is { } open && IsInstanceValid(open.Box)) { Rect2 box = open.Box.GetGlobalRect(); if (open.Side == DockSide.Left) left = Math.Max(left, box.End.X); else right = Math.Min(right, box.Position.X); }
        part.GlobalPosition = new Vector2(left, top);
        part.Size = new Vector2(Math.Max(0, right - left), Math.Min(part.NaturalHeight(), Math.Max(part.CustomMinimumSize.Y, (low - top) / 3)));
        Rect2 lies = part.GetGlobalRect();
        foreach (ViewFrame view in new[] { Global, Local })
        {
            Rect2 slot = view.Slot.GetGlobalRect();
            Cover(view, view.IsVisibleInTree() ? FrameFit.Covered((slot.Position.X, slot.End.X, slot.Position.Y), (lies.Position.X, lies.End.X, lies.End.Y)) : 0);
        }
    }

    private void Cover(ViewFrame view, int height)
    {
        if (view.Covered == height) return;
        view.Covered = height;
        if (view == Local && localLayout != null && IsInstanceValid(localLayout)) localLayout.QueueSort();
    }

    // A press of the pointer on one of its buttons leaves the keyboard with the pane that has it; the keys reach the buttons all the same.
    private void BandByKey(bool key) { foreach (Button leave in band.FindChildren("Leave*", nameof(Button), true, false).OfType<Button>()) leave.FocusMode = key ? FocusModeEnum.All : FocusModeEnum.None; }

    // Drawn again only when a state is on, off or says something else. The button that has the keyboard keeps it.
    private void ShowStates()
    {
        if (bandPart == null || !IsInstanceValid(bandPart)) return;
        string? held = IsInsideTree() && GetViewport().GuiGetFocusOwner() is { } owner && band.IsAncestorOf(owner) ? owner.Name.ToString() : null;
        foreach (Node old in band.GetChildren()) { band.RemoveChild(old); old.QueueFree(); }
        bool line = bandInLine = BandLine != null;
        foreach (BandState state in States.Shown)
        {
            var part = new HBoxContainer { Name = "State" + state.Id, TooltipText = state.Tip, MouseFilter = MouseFilterEnum.Pass }; band.AddChild(part);
            Label words = ChromeWidgets.Text(state.Words, "StatusLabel"); words.AddThemeColorOverride("font_color", Tokens.C(state.Colour));
            if (state.Under.Length == 0) part.AddChild(words);
            else
            {
                // More of it stands under the words; where the plan gives the band one line, beside them, as far as the line goes.
                BoxContainer both = line ? new HBoxContainer() : new VBoxContainer(); both.MouseFilter = MouseFilterEnum.Ignore; part.AddChild(both); both.AddChild(words);
                if (!line) both.AddThemeConstantOverride("separation", 0);
                Label under = ChromeWidgets.Text(state.Under, "DimLabel", line); under.Name = "Under" + state.Id; under.MouseFilter = MouseFilterEnum.Ignore; both.AddChild(under);
                if (line) part.SizeFlagsHorizontal = both.SizeFlagsHorizontal = under.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            }
            Button leave = ChromeWidgets.Tool(state.Exit, state.ExitTip); leave.ThemeTypeVariation = ControlSlots.SmallKey; leave.Name = "Leave" + state.Id; leave.FocusMode = FocusModeEnum.All;
            leave.Pressed += () => States.Leave(state.Id); part.AddChild(leave);
            if (held != null && leave.Name == held) { leave.GrabFocus(); held = null; }
        }
        bandPart.Visible = band.GetChildCount() > 0;
        if (held != null) ChooseBack(); // the state ended by its button, which had the keyboard
    }

    // ----- the pane that has the keyboard -----

    // The panes that can have it besides the two views, each with the thick frame drawn over it, so that nothing moves for it.
    private readonly List<PaneRing> rings = new();

    // Called when the pane has its content: the frame is drawn over it. What the pane holds has the frame's room at its sides from the
    // start, so that no letter is beneath the frame and nothing moves when it shows. Above and below it scrolls, or has a room of its own.
    private T Ringed<T>(T pane) where T : PanelContainer
    {
        var room = new MarginContainer { Name = "RingRoom", MouseFilter = MouseFilterEnum.Ignore };
        foreach (Node held in pane.GetChildren()) { pane.RemoveChild(held); room.AddChild(held); }
        pane.AddChild(room);
        // The pane's own style is known once it has its theme.
        pane.ThemeChanged += () =>
        {
            StyleBox own = pane.GetThemeStylebox("panel");
            foreach ((string margin, Side side) in new[] { ("margin_left", Side.Left), ("margin_right", Side.Right) })
                room.AddThemeConstantOverride(margin, FrameFit.RingRoom(Tokens.Px("focus.width"), own.GetMargin(side)));
        };
        rings.Add(PaneRing.Over(pane, Tokens));
        return pane;
    }

    // What had the keyboard is done with it: the view that was chosen before has it again, unless another text or panel has it now.
    // `done`: the part that lets go of it.
    private void ChooseBack(Control? done = null)
    {
        if (!Choice.Ever || GetViewport().GuiGetFocusOwner() is { } owner && done?.IsAncestorOf(owner) != true) return;
        if (Choice.Back(OpenOverlay != null, LocalHide.Hidden) is { } view) Choose(view);
    }

    // Escape in a field of the drawer leaves the field: seen after the field had the key.
    private void LeftField()
    {
        if (drawer is not { } open || GetViewport().GuiGetFocusOwner() is not LineEdit field || !open.Box.IsAncestorOf(field)) return;
        Callable.From(() => { if (IsInstanceValid(this) && IsInsideTree() && IsInstanceValid(open.Box) && (!IsInstanceValid(field) || !field.IsEditing())) ChooseBack(open.Box); }).CallDeferred();
    }

    // One look after anything that can move the keyboard or change what a key does: never at a frame in which nothing happened.
    private bool looks;
    public void LookAtKeys()
    {
        if (looks) return;
        looks = true;
        Callable.From(() => { looks = false; if (IsInstanceValid(this) && IsInsideTree()) { ShowKeyboard(); KeyCaps?.Refresh(); } }).CallDeferred();
    }

    private void ShowKeyboard()
    {
        Control? owner = GetViewport().GuiGetFocusOwner();
        foreach (PaneRing ring in rings) if (IsInstanceValid(ring)) ring.On = Choice.Chosen == null && owner != null && ring.GetParent().IsAncestorOf(owner);
    }

    // The row of key caps, the window's last line; the key map's panel makes it.
    public KeyRowBar? KeyCaps { get; private set; }
    public void SetKeyCaps(KeyRowBar row) { KeyCaps = row; dirty = true; }

    // ----- the drawer of a side panel -----

    /// <summary>The widths and the pins of the side panels, for each workspace and panel.</summary>
    public SideSizes Sizes { get; } = new();
    private (DockSide Side, string Id, Control Box)? drawer;
    // A row of the window's own opened this panel: the dock keeps the width that it had, until a hand drags it.
    private (DockSide Side, string Id, int Width)? stands;

    // B-48: the panel that a row opens in the place of another one has that one's width.
    private void Stand(DockSide side, string id) { if (OnScreen(side)?.Id != id && WidthNow(side) is > 0 and var width) stands = (side, id, width); }

    private DockPanel? OnScreen(DockSide side)
    {
        DockState dock = Model.Docks[side];
        string? id = dock.Open is { } open && Sizes.Pinned(Workspace, open) ? open : dock.Shown(Folds(side));
        return id == null ? null : dockPanels.FirstOrDefault(panel => panel.Side == side && panel.Id == id);
    }
    private bool Drawn(DockSide side, DockPanel? panel) => panel != null && Folds(side) && !Sizes.Pinned(Workspace, panel.Id);

    private int WidthNow(DockSide side) => drawer is { } open && open.Side == side ? (int)open.Box.CustomMinimumSize.X
        : OnScreen(side) is { } panel && layoutCells.TryGetValue(LayoutPreviews.DockKind + ":" + panel.Id, out Control? box) && IsInstanceValid(box) ? (int)box.CustomMinimumSize.X : 0;

    private void Drawer(Control over, Control middle, HBoxContainer rail, DockSide side, DockPanel panel, int rails)
    {
        int token = Tokens.Px("dock.width"), own = stands is { } kept && kept.Side == side && kept.Id == panel.Id ? kept.Width : Sizes.Width(Workspace, panel.Id);
        PanelContainer box = SideBox(panel, side, FrameFit.Drawer((int)Window.X, rails, token, own), DrawerHead(panel, side, over: true));
        box.Name = side + "Drawer"; box.MouseFilter = MouseFilterEnum.Stop; over.AddChild(box);
        DockGrip grip = null!;
        grip = new DockGrip(side, () => (int)box.CustomMinimumSize.X, wide => { box.CustomMinimumSize = new Vector2(FrameFit.Drawer((int)Window.X, rails, token, wide), 0); Place(); }, () => KeepWidth(side, panel, box));
        over.AddChild(grip);
        // It stands beside its rail and is as high as the frame's middle; the views beneath it stay as they are.
        void Place()
        {
            float wide = box.CustomMinimumSize.X, edge = FrameFit.Divider, x = side == DockSide.Left ? rail.Position.X + rail.Size.X : rail.Position.X - wide;
            box.Position = new Vector2(x, middle.Position.Y); box.Size = new Vector2(wide, middle.Size.Y);
            grip.Position = new Vector2(side == DockSide.Left ? x + wide - edge / 2 : x - edge / 2, middle.Position.Y); grip.Size = new Vector2(edge, middle.Size.Y);
            PlaceBandAgain();
        }
        ((Container)middle).SortChildren += Place;
        drawer = (side, panel.Id, box);
    }

    private void KeepWidth(DockSide side, DockPanel panel, Control box)
    {
        stands = null; Sizes.Drag(Workspace, panel.Id, (int)box.CustomMinimumSize.X);
        Invalidate(); // laid out again, so that the other panel's edge knows what is left
    }

    // What stands at the head of a side panel where the window has no room beside the views: the pin and the way out of a drawer.
    private Control DrawerHead(DockPanel panel, DockSide side, bool over)
    {
        bool pinned = Sizes.Pinned(Workspace, panel.Id);
        var row = new HBoxContainer { Name = "DrawerHead" };
        Label title = ChromeWidgets.Text(panel.Title.ToUpperInvariant(), "MicroLabel"); title.SizeFlagsHorizontal = SizeFlags.ExpandFill; title.ClipText = true; row.AddChild(title);
        Button pin = ChromeWidgets.Tool("", pinned ? "Pinned: the views give way to this panel. A press lays it over them again" : "Keep this panel open beside the views", true);
        ChromeIcons.Named(pin, "view.pin", Tokens, Tokens.Px("icon.small"), "view.pin", "Pin"); pin.Pressed += () => Tokens.ButtonNames.Use("view.pin"); pin.Name = "DrawerPin"; pin.SetPressedNoSignal(pinned); pin.FocusMode = FocusModeEnum.All;
        pin.Pressed += () => { if (pinned) Model.RevealDock(side, panel.Id, true); Sizes.Pin(Workspace, panel.Id, !pinned); Invalidate(); ChooseBack(row); };
        // In a wide window that is full of panes the pin would change nothing.
        if (Folds(side)) row.AddChild(pin); else pin.QueueFree();
        if (!over) return row;
        Button close = ChromeWidgets.Tool("", "Close " + panel.Title); ChromeIcons.Named(close, "pane.close", Tokens, Tokens.Px("icon.small"), "pane.close", "Close"); close.Pressed += () => Tokens.ButtonNames.Use("pane.close"); close.Name = "DrawerClose"; close.FocusMode = FocusModeEnum.All;
        close.Pressed += () => CloseDrawer(); row.AddChild(close);
        return row;
    }

    public bool DrawerOpen => plans != null ? Seating.Drawer != null : sheet != null || drawer != null;

    /// <summary>The drawer goes. It lay over the views, so nothing else is laid out again and nothing moves, unless a pinned panel comes
    /// back beside them. toPuzzle: a click in a view closed it, and that view is chosen.</summary>
    public bool CloseDrawer(bool toPuzzle = false)
    {
        if (plans != null) { if (!Seating.CloseDrawer()) return false; dirty = true; return true; }
        if (CloseSheet(toPuzzle)) return true;
        if (drawer is not { } open) return false;
        drawer = null; stands = null;
        if (!toPuzzle) ChooseBack(open.Box);
        bool was = dirty; Model.PutAway(open.Side); dirty = was || Model.Docks[open.Side].Open != open.Id;
        if (IsInstanceValid(open.Box)) { if (open.Box.GetParent() is Control over) over.Visible = false; }
        if (DockTab(open.Id) is { } tab) tab.SetPressedNoSignal(false);
        PlaceBandAgain(); LookAtKeys();
        return true;
    }

    // A click in a view is the way back into the puzzle: it closes the drawer and does nothing else there, and the view is chosen. Without a
    // drawer the host takes the click and chooses, where there is one. The pointer alone does neither.
    private void ClickedBack(InputEventMouseButton press)
    {
        if (OpenOverlay != null || ViewUnder(press.Position) is not { } view) return;
        bool closed = CloseDrawer(toPuzzle: true);
        if (closed || ownChoice) Choose(view.ViewName);
        if (closed) GetViewport().SetInputAsHandled();
    }
}

/// <summary>The thick frame of the pane that has the keyboard. It is drawn over the pane's edge and takes no room and no press.</summary>
public sealed partial class PaneRing : Control
{
    private readonly PanelContainer pane;
    private readonly TokenSet tokens;
    private bool on;
    public bool On { get => on; set { if (on == value) return; on = value; QueueRedraw(); } }

    private PaneRing(PanelContainer pane, TokenSet tokens) { (this.pane, this.tokens, Name, MouseFilter) = (pane, tokens, "PaneRing", MouseFilterEnum.Ignore); }
    public static PaneRing Over(PanelContainer pane, TokenSet tokens) { var ring = new PaneRing(pane, tokens); pane.AddChild(ring); return ring; }

    public override void _Draw()
    {
        if (!on || pane is ViewFrame { RingedOutside: true }) return;
        float width = FrameFit.RingWidth(tokens.Px("focus.width"));
        // A style gives a view another outline than a box: then the ring follows it, as fine as every other ring of the style.
        string part = (pane as ViewFrame)?.ViewName == "Local" ? Parts.Local : Parts.Global;
        if (pane is ViewFrame && PartStyles.Stands && PartStyles.Now.Form(part) is GraphiteView form)
        {
            width = tokens.Px("focus.width"); Vector2 most = pane.Size - new Vector2(width, width); Vector2[] line = form.Outline(new PartSize((int)most.X, (int)most.Y)).Corners.Select(point => new Vector2(point.X, point.Y) + new Vector2(width, width) / 2 - Position).ToArray();
            DrawPolyline(line.Append(line[0]).ToArray(), tokens.C("control.focus"), width, true); return;
        }
        DrawRect(new Rect2(-Position, pane.Size).Grow(-width / 2), tokens.C("control.focus"), false, width);
    }
}

/// <summary>The row of key caps at the bottom (<see cref="KeyRow"/>). It is written again when a key is held or let go, when the
/// keyboard goes to another pane and after an act, and only where its words are others.</summary>
public sealed partial class KeyRowBar : PanelContainer
{
    // The type of the theme that says how far the words stand from their cap and a key from the next one, where a style has its caps stand out.
    public const string Part = "KeyPart";
    private readonly Func<IReadOnlyList<KeyHint>> hints;
    private readonly ChromeFrame frame;
    private readonly HBoxContainer row = new() { Name = "KeyRowKeys" };
    public IReadOnlyList<KeyHint> Shown { get; private set; } = Array.Empty<KeyHint>();

    public KeyRowBar(ChromeFrame frame, Func<IReadOnlyList<KeyHint>> hints)
    {
        (this.frame, this.hints, Name, ThemeTypeVariation, ClipContents) = (frame, hints, "KeyRow", "BarBottom", true);
        // The row never widens the frame: what does not fit is left out.
        var clip = new Control { ClipContents = true, MouseFilter = MouseFilterEnum.Ignore }; AddChild(clip); clip.AddChild(row);
        Resized += () => { Shown = Array.Empty<KeyHint>(); Refresh(); };
    }

    public void Dress() { CustomMinimumSize = new Vector2(0, frame.Tokens.Px("status.height")); Shown = Array.Empty<KeyHint>(); Refresh(); }

    public void Refresh()
    {
        if (!IsInsideTree() || hints() is not { } now || now.SequenceEqual(Shown)) return;
        Shown = now;
        foreach (Node old in row.GetChildren()) { row.RemoveChild(old); old.QueueFree(); }
        bool stands = HasThemeConstant("separation", Part); int between = stands ? GetThemeConstant("between", Part) : frame.Tokens.Px("space.3"), beside = stands ? GetThemeConstant("separation", Part) : frame.Tokens.Px("space.1"); row.AddThemeConstantOverride("separation", between);
        var parts = now.Select(hint =>
        {
            var part = new HBoxContainer(); part.AddThemeConstantOverride("separation", beside);
            part.AddChild(ChromeWidgets.KeyCap(hint.Keys)); part.AddChild(ChromeWidgets.Text(hint.Words, "DimLabel")); row.AddChild(part);
            return (Control)part;
        }).ToArray();
        int fits = KeyRow.Fits(parts.Select(part => (int)Math.Ceiling(part.GetCombinedMinimumSize().X)).ToArray(), between, (int)Size.X - between);
        for (int i = fits; i < parts.Length - 1; i++) parts[i].Visible = false;
        row.Size = row.GetCombinedMinimumSize(); row.Position = new Vector2(between / 2, stands && row.GetParent() is Control clip ? MathF.Max(0, MathF.Floor((clip.Size.Y - row.Size.Y) / 2)) : 0);
    }
}
