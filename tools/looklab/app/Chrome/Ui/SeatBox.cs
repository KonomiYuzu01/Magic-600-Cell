using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The control of one seat in a style that has floor plans. It stays for as long as the seat does: a layout moves it and gives it another size,
// and a part that keeps its seat keeps its parent, so nothing of it is let go. More than one part has a row of tabs, and an open drawer has
// its name and the button that closes it.
internal sealed partial class SeatBox : Control
{
    private readonly PanelContainer ground = new() { Name = "Ground", MouseFilter = MouseFilterEnum.Stop };
    private readonly HBoxContainer head = new() { Name = "SeatHead" };
    private readonly ScrollContainer scroll = new() { Name = "SeatScroll", FollowFocus = true, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Action<string> press; private readonly Action close;
    private string? tabs;
    public bool View { get; }
    public ScrollContainer Scroll => scroll;
    // The body that stands here now, and the part whose body it is.
    public Control? Held { get; private set; }
    public string? Part { get; private set; }

    public SeatBox(string key, bool view, Action<string> press, Action close)
    {
        Name = "Seat_" + key.Replace('.', '_'); View = view; this.press = press; this.close = close; ClipContents = true; MouseFilter = MouseFilterEnum.Ignore;
        if (view) return;
        // The picture of the core lies under the window, so what is no view has a ground of its own.
        AddChild(ground); ground.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        var column = new VBoxContainer(); column.AddThemeConstantOverride("separation", 0); ground.AddChild(column); column.AddChild(head); column.AddChild(scroll);
    }

    public void Hold(string? part, Control? body)
    {
        if (ReferenceEquals(body, Held) && body?.GetParent() == (View ? (Node)this : scroll)) { Part = part; return; }
        if (Held != null && IsInstanceValid(Held) && (Held.GetParent() == scroll || Held.GetParent() == this)) ChromeWidgets.Detach(Held);
        (Part, Held) = (part, body); if (body == null) return;
        ChromeWidgets.Detach(body);
        if (View) { AddChild(body); body.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
        else { body.SizeFlagsHorizontal = SizeFlags.ExpandFill; body.SizeFlagsVertical = SizeFlags.ExpandFill; scroll.AddChild(body); }
    }

    // Lays the seat. The head is made anew only when it says something else, so a tab is not replaced under the pointer.
    public void Lay(SeatNow seat, PaneRect at, Func<string, string> title, bool open)
    {
        // An opening of the core has the size of its place at once, whatever moves over it (ADR-D01.36).
        Position = new Vector2(at.X, at.Y); Size = new Vector2(at.Width, at.Height); ZIndex = 0; Visible = seat.Open && !at.IsEmpty;
        if (View) return;
        // A part with an opening of the core in it, or a view in its hole, leaves that free: the frame's ground lies round it, and its form draws the rest.
        ground.ThemeTypeVariation = open ? "FrameOpen" : seat.Drawer ? "DockRight" : "";
        string now = seat.Parts.Count > 1 || seat.Drawer ? seat.Front + "|" + seat.Drawer + "|" + string.Join("|", seat.Parts.Select(title)) : "";
        if (now == tabs) return;
        tabs = now; head.Visible = now.Length > 0;
        foreach (Node old in head.GetChildren()) { head.RemoveChild(old); old.QueueFree(); }
        if (now.Length == 0) return;
        foreach (string part in seat.Parts)
        {
            Button tab = ChromeWidgets.Tool(title(part), title(part), true, "TabButton"); tab.Name = "SeatTab_" + part.Replace('.', '_'); tab.SetPressedNoSignal(part == seat.Front);
            tab.Pressed += () => press(part); head.AddChild(tab);
        }
        if (!seat.Drawer) return;
        head.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
        Button go = ChromeWidgets.Tool("×", "Close"); go.Name = "SeatClose"; go.Pressed += () => close(); head.AddChild(go);
    }
}
