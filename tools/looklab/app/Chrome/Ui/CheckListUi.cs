using System;
using Godot;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q5.1): the check list over the commit bar's end (CommitLook). It stands over the views and moves
// nothing in the frame, lies on no control of the bar, and scrolls where the window has no room for all of it.
public sealed partial class CheckListUi : PanelContainer
{
    public CheckList State { get; } = new();
    // The host's look at the pending preview, or null where it tells none. Without it there is no list.
    public Func<CommitLook?>? Read { get; set; }
    // What that look is of besides the preview (CheckList.Took).
    public Func<object?>? Of { get; set; }
    private readonly PreviewModel model; private readonly Func<TokenSet> tokens; private readonly Control bar;
    private readonly StepsScroll scroll = new() { Name = "CheckListLines", FocusMode = FocusModeEnum.All, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private Preview? shown;

    public CheckListUi(PreviewModel model, Func<TokenSet> tokens, Control bar)
    {
        (this.model, this.tokens, this.bar, Name, Visible, TopLevel, ThemeTypeVariation) = (model, tokens, bar, "CheckList", false, true, "OverlayBox");
        AddChild(scroll); scroll.FocusEntered += QueueRedraw; scroll.FocusExited += QueueRedraw;
        scroll.Draw += () => { if (scroll.HasFocus()) scroll.DrawStyleBox(GetThemeStylebox("focus", "Button"), new Rect2(Vector2.Zero, scroll.Size)); };
    }

    // The bar's button that opens and closes the list, or null where there is nothing to look at.
    public Button? Switch(Preview p)
    {
        if (Read == null || p.Status != PreviewStatus.Ready || model.Done || model.Working != null) return null;
        var button = new OwnedButton("CheckListButton", "Check list", "What this commit does to the Target, the buffers, the chosen piece, the locks and each orbit") { ToggleMode = true, ButtonPressed = State.Follow(p.Id, p.Moves.Count) };
        button.Pressed += () => { State.Toggle(); button.SetPressedNoSignal(State.Open); Follow(); };
        return button;
    }

    // Once a frame: an open list is read again when it is of something else.
    public void Step() { if (Visible && State.Old(Of?.Invoke())) Follow(true); }

    // Shows what the state says. The host is asked once for each preview, and at `again`.
    public void Follow(bool again = false)
    {
        Preview? p = Read != null && !model.Done && model.Working == null && model.Pending is { Status: PreviewStatus.Ready } ready ? ready : null;
        if (!State.Follow(p?.Id, p?.Moves.Count ?? 0)) { Visible = false; shown = null; return; }
        if (again || !ReferenceEquals(shown, p)) { State.Took(Of?.Invoke()); Fill(Read!()); }
        shown = p; Visible = true; Place();
    }

    private void Fill(CommitLook? look)
    {
        TokenSet t = tokens(); int at = scroll.ScrollVertical;
        foreach (Node child in scroll.GetChildren()) { scroll.RemoveChild(child); child.QueueFree(); }
        var lines = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; scroll.AddChild(lines);
        if (look == null) { lines.AddChild(ChromeWidgets.Text(CommitLook.NotTold, "DimLabel")); return; }
        GridContainer Table(string head)
        {
            lines.AddChild(ChromeWidgets.Text(head, "MicroLabel"));
            var table = new GridContainer { Columns = 3 }; table.AddThemeConstantOverride("h_separation", t.Px("space.3")); lines.AddChild(table);
            return table;
        }
        GridContainer pieces = Table("PIECES");
        foreach (var (role, piece, goes) in look.Pieces) foreach (string text in new[] { role, piece, goes }) pieces.AddChild(ChromeWidgets.Text(text, ""));
        if (look.PieceNote is { } unsaid) lines.AddChild(ChromeWidgets.Text(unsaid, "DimLabel"));
        lines.AddChild(ChromeWidgets.Text("LOCKS", "MicroLabel"));
        Label locks = ChromeWidgets.Text(look.Locks, ""); locks.Name = "CheckListLocks"; locks.AutowrapMode = TextServer.AutowrapMode.WordSmart; lines.AddChild(locks);
        if (look.Touched) locks.AddThemeColorOverride("font_color", t.C("severity.warning"));
        GridContainer orbits = Table("ORBITS THAT CHANGE");
        foreach (var (orbit, locked, home) in look.Orbits) foreach (string text in new[] { orbit, locked ? "locked" : "", home }) orbits.AddChild(ChromeWidgets.Text(text, ""));
        if (look.OrbitNote is { } none) lines.AddChild(ChromeWidgets.Text(none, "DimLabel"));
        scroll.SetDeferred(ScrollContainer.PropertyName.ScrollVertical, at);
    }

    // Over the right end of the bar, no higher than three fifths of what is above it.
    public void Place()
    {
        if (!Visible || !bar.IsInsideTree() || scroll.GetChildCount() == 0) return;
        Rect2 under = bar.GetGlobalRect(); Vector2 lines = scroll.GetChild<Control>(0).GetCombinedMinimumSize(), edge = GetThemeStylebox("panel").GetMinimumSize();
        scroll.CustomMinimumSize = new Vector2(Math.Min(lines.X + tokens().Px("space.4"), under.Size.X - edge.X), Math.Min(lines.Y, under.Position.Y * .6f - edge.Y));
        Size = scroll.CustomMinimumSize + edge; GlobalPosition = new Vector2(under.End.X - Size.X, under.Position.Y - Size.Y);
    }
}
