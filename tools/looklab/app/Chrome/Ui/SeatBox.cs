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
    // The tabs go on in a second line where one is too short: they ask for no width, which would push what stands below them out of the seat.
    private readonly HFlowContainer head = new() { Name = "SeatHead" };
    private readonly VBoxContainer column = new();
    private readonly Action<string> press; private readonly Action close;
    private string? tabs;
    public bool View { get; }
    /// <summary>Whether a point of the frame is not this seat's, since a view that stands in its hole has it. Null: the whole seat is its own.</summary>
    public Func<Vector2, bool>? Through { get; set; }
    // The box clips what stands in it, so a point that it does not have is none of its parts' either.
    public override bool _HasPoint(Vector2 point) => new Rect2(Vector2.Zero, Size).HasPoint(point) && Through?.Invoke(GetGlobalTransform() * point) != true;
    // Where the parts stand that are in front together; for one alone it is as if it were not there.
    private readonly BoxContainer row = new() { Name = "SeatParts", SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    // What stands here now, and whose it is: a view, or the scroll that a part has for as long as the seats stand. So each tab keeps its own
    // place, also while another one is in front and when it goes to another seat.
    private readonly List<(string Part, Control Body)> held = new();
    // A part that leaves the front stays here unseen (SeatStand), and takes no press and no keyboard then.
    private readonly SeatStand<Control> stand;
    private static bool Hides(Control body) => body is ScrollContainer;
    /// <summary>Parts that nobody sees leave the window: for a change after which each of their texts is another one.</summary>
    public void Empty() => stand.Clear();
    public string? Part { get; private set; }
    public void Called(string key) => Name = "Seat_" + key.Replace('.', '_');
    public Control? Of(string part) => held.FirstOrDefault(one => one.Part == part).Body;
    // The pixels that the part is high here, with the grounds round it, so that nothing of it is cut.
    public int High(string part) => !View && Of(part) is ScrollContainer mount && mount.GetChildren().OfType<Control>().FirstOrDefault() is { } body
        ? (int)Math.Ceiling(body.GetCombinedMinimumSize().Y + mount.GetThemeStylebox("panel").GetMinimumSize().Y + ground.GetThemeStylebox("panel").GetMinimumSize().Y) : 0;

    public SeatBox(string key, bool view, Action<string> press, Action close)
    {
        Called(key); View = view; this.press = press; this.close = close; ClipContents = true; MouseFilter = MouseFilterEnum.Ignore;
        Node home = view ? this : row; string Named(Control body) => held.FirstOrDefault(one => one.Body == body).Part ?? "";
        stand = new SeatStand<Control>(body => IsInstanceValid(body) && body.GetParent() == home, body => !view && Hides(body), (body, on) => { if (body.Visible != on) body.Visible = on; },
            body => { using var lap = Laps.In("in " + Named(body)); ChromeWidgets.Detach(body); home.AddChild(body); }, body => { using var lap = Laps.In("out " + body.Name); ChromeWidgets.Detach(body); });
        if (view) { foreach (Node none in new Node[] { ground, column, head, row }) none.Free(); return; }
        // The picture of the core lies under the window, so what is no view has a ground of its own.
        AddChild(ground); ground.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        column.AddThemeConstantOverride("separation", 0); ground.AddChild(column); column.AddChild(head); column.AddChild(row);
    }

    // The first is the part whose seat it is now. What stays is not touched, so a text that is written in it keeps the keyboard.
    public void Hold(string? part, IReadOnlyList<(string Part, Control Body)> bodies, bool beside = false)
    {
        Part = part; if (!View) row.Vertical = !beside;
        held.Clear(); held.AddRange(bodies); stand.Take(bodies.Select(one => one.Body).ToArray());
        for (int i = 0; i < bodies.Count; i++)
        {
            Control body = bodies[i].Body;
            if (View) { body.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); continue; }
            if (body.GetIndex() != i) row.MoveChild(body, i);
            PartSize wants = Parts.Of(bodies[i].Part)?.Wants ?? new PartSize(1, 1); body.SizeFlagsStretchRatio = bodies.Count == 1 ? 1 : Math.Max(1, beside ? wants.Width : wants.Height);
        }
    }

    // Lays the seat. The head is made anew only when it says something else, so a tab is not replaced under the pointer.
    public void Lay(SeatNow seat, PaneRect at, Func<string, string> title, bool open)
    {
        // An opening of the core has the size of its place at once, whatever moves over it (ADR-D01.36).
        Position = new Vector2(at.X, at.Y); Size = new Vector2(at.Width, at.Height); ZIndex = 0; Visible = seat.Open && !at.IsEmpty;
        if (View) return;
        // A part with an opening of the core in it, or a view in its hole, leaves that free: the frame's ground lies round it, and its form draws the rest.
        ground.ThemeTypeVariation = open ? "FrameOpen" : seat.Drawer ? "SeatDrawer" : seat.Place.Seat.Id is Seats.Bar or Seats.Keys ? "SeatLine" : "SeatGround"; ClipContents = !seat.Drawer;
        // Parts that stand together are one tab. Alone in a seat they need none: each says its own name.
        var several = seat.Parts.Where(part => !seat.Fronts.Skip(1).Contains(part)).ToArray(); string Words(string part) => part == seat.Fronts.FirstOrDefault() ? string.Join(" · ", seat.Fronts.Select(title)) : title(part);
        string now = several.Length > 1 || seat.Drawer ? seat.Front + "|" + seat.Drawer + "|" + string.Join("|", several.Select(Words)) : "";
        if (now == tabs) return;
        tabs = now; head.Visible = now.Length > 0;
        foreach (Node old in head.GetChildren()) { head.RemoveChild(old); old.QueueFree(); }
        if (now.Length == 0) return;
        foreach (string part in several)
        {
            Button tab = ChromeWidgets.Tool(Words(part), Words(part), true, "TabButton"); tab.Name = "SeatTab_" + part.Replace('.', '_'); tab.SetPressedNoSignal(seat.Fronts.Contains(part));
            tab.Pressed += () => press(part); head.AddChild(tab);
        }
        if (!seat.Drawer) return;
        head.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
        Button go = ChromeWidgets.Tool("×", "Close"); go.Name = "SeatClose"; go.Pressed += () => close(); head.AddChild(go);
    }
}
