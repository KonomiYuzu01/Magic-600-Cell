using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.85): a part of the seat `page` that lies over the views for as long as the solver needs it. The
// floor plans of a style have drawers for it. The window as the solver arranged it has none, and there these parts lie in one that is laid
// here: below the band, over the views, and no pane of the arrangement moves for it. Where the arrangement shows the part itself, it stands there.
public sealed partial class ChromeFrame
{
    private static readonly string[] SheetParts = { Parts.Map, Parts.Handover };
    private (string Part, string Stored, string In)? sheet;
    private Control? sheetBox;
    public const string SheetName = "SheetBox";

    private bool OpenSheet(string part, string stored)
    {
        if (!SheetParts.Contains(part) || Model.IsOpen(stored)) return false;
        if (sheet?.Part == part) return true;
        sheet = (part, stored, Workspace); dirty = true;
        return true;
    }

    // Whether this part lies over the views now, in an arrangement or in a style's plans.
    public bool Lies(string part) => plans == null ? sheet?.Part == part : Seating.Of(part) is { Drawer: true, Open: true } seat && seat.Front == part;
    // A part that has nothing to show any more goes, and nothing else does.
    public void CloseLying(string part) { if (Lies(part)) CloseDrawer(); }

    private bool CloseSheet(bool toPuzzle)
    {
        if (sheet == null) return false;
        Control? box = sheetBox; (sheet, sheetBox) = (null, null); dirty = true;
        if (box != null && IsInstanceValid(box)) { if (!toPuzzle) ChooseBack(box); if (box.GetParent() is Control place) place.Visible = false; }
        PlaceBandAgain(); LookAtKeys();
        return true;
    }

    // Each time that the arranged window is built.
    private void LaySheet(Container window, Control over)
    {
        sheetBox = null;
        if (sheet is not { } of) return;
        if (of.In != Workspace || Model.IsOpen(of.Stored) || !panes.TryGetValue(of.Stored, out Pane? pane) || Parts.Of(of.Part) is not { } kind) { sheet = null; return; }
        ChromeWidgets.Detach(pane.Content);
        var place = new Control { Name = "SheetPlace", MouseFilter = MouseFilterEnum.Ignore }; window.AddChild(place);
        var box = new PanelContainer { Name = SheetName, ThemeTypeVariation = "DockRight", MouseFilter = MouseFilterEnum.Stop }; place.AddChild(box); sheetBox = box;
        var column = (VBoxContainer)Tight(new VBoxContainer()); box.AddChild(column);
        var head = new HBoxContainer { Name = "SheetHead" }; column.AddChild(head);
        Label title = ChromeWidgets.Text(TitleOf(of.Stored, kind.Name).ToUpperInvariant(), "MicroLabel"); (title.SizeFlagsHorizontal, title.ClipText) = (SizeFlags.ExpandFill, true); head.AddChild(title);
        Button close = ChromeWidgets.Tool("", "Close " + kind.Name + " (Esc)"); ChromeIcons.Named(close, "pane.close", Tokens, Tokens.Px("icon.small"), "pane.close", "Close"); close.Pressed += () => Tokens.ButtonNames.Use("pane.close");
        (close.Name, close.FocusMode) = ("SheetClose", FocusModeEnum.All); close.Pressed += () => CloseDrawer(); head.AddChild(close);
        pane.Content.SizeFlagsVertical = SizeFlags.ExpandFill; column.AddChild(pane.Content); Ringed(box);
        void Put()
        {
            if (!IsInstanceValid(box) || !IsInstanceValid(over) || !over.IsInsideTree()) return;
            Rect2 room = over.GetGlobalRect(); float scale = (float)Tokens.DisplayScale, top = room.Position.Y, high = room.Size.Y;
            if (bandPart is { } line && IsInstanceValid(line) && line.Visible) { top = Math.Max(top, line.GetGlobalRect().End.Y); high = room.End.Y - top; }
            // The rail stays in sight: the sheet says more of the same orbits, and a cell of it can be carried onto the map.
            if (Of(Parts.Rail, pairHead)?.GetParent() is Control rail && rail.IsVisibleInTree() && rail.GetGlobalRect().End.Y is var under && room.End.Y - under >= Math.Min(kind.Least.Height * scale, room.Size.Y / 2)) { top = Math.Max(top, under); high = room.End.Y - top; }
            var size = new Vector2(Math.Min(kind.Wants.Width * scale + 2 * Tokens.Px("space.2"), room.Size.X), Math.Min(kind.Wants.Height * scale + head.Size.Y, high));
            box.GlobalPosition = new Vector2(room.Position.X + (room.Size.X - size.X) / 2, top).Round(); box.Size = size.Round();
        }
        ((Container)over).SortChildren += Put; head.Resized += Put; if (bandPart is { } band) band.ItemRectChanged += () => Put(); Callable.From(Put).CallDeferred();
    }
}
