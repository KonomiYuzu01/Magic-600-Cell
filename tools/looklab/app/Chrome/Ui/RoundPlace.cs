using Godot;

namespace Magic600.Chrome;

// The place of an opening, with what stands round it (RoundRoom). The opening lies above it, so that no press inside the opening reaches it.
// With nothing round it the opening has the whole place.
internal sealed partial class RoundPlace : Container
{
    private readonly Control opening, strip = new() { Name = "Round", MouseFilter = MouseFilterEnum.Ignore, ClipContents = true, Visible = false };
    private int width;

    public RoundPlace(Control opening)
    {
        this.opening = opening; Name = "ViewPlace"; MouseFilter = MouseFilterEnum.Pass; SizeFlagsHorizontal = opening.SizeFlagsHorizontal; SizeFlagsVertical = opening.SizeFlagsVertical;
        AddChild(strip); AddChild(opening); SetProcess(false);
    }

    public void Put(Control? round, int width)
    {
        foreach (Node old in strip.GetChildren()) if (old != round) strip.RemoveChild(old);
        this.width = round == null ? 0 : width;
        if (round != null && round.GetParent() != strip) { ChromeWidgets.Detach(round); strip.AddChild(round); round.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
        // It is there before the place has its size, so that it has the keyboard again after a layout.
        strip.Visible = this.width > 0;
        QueueSort();
    }

    public override void _Process(double delta) { strip.Visible = RoundRoom.Stands((int)Size.X, (int)Size.Y, width); SetProcess(false); }

    public override Vector2 _GetMinimumSize() => opening.GetCombinedMinimumSize();

    public override void _Notification(int what)
    {
        if (what != NotificationSortChildren) return;
        PaneRect at = RoundRoom.Opening(new PaneRect(0, 0, (int)Size.X, (int)Size.Y), width); bool stands = RoundRoom.Stands((int)Size.X, (int)Size.Y, width);
        // A layout gives the place its size in more than one step. What has no room is empty at once and goes when the next picture comes.
        if (stands) strip.Visible = true; SetProcess(!stands && strip.Visible);
        FitChildInRect(strip, new Rect2(Vector2.Zero, stands ? Size : Vector2.Zero));
        FitChildInRect(opening, stands ? new Rect2(at.X, at.Y, Size.X - 2 * width, Size.Y - 2 * width) : new Rect2(Vector2.Zero, Size));
    }
}
