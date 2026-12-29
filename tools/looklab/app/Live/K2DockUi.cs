using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// F13, F15 and F22 of run 1, in the engine: the edge of a panel of words is dragged and the width stays, no word in a narrow dock stands
// one letter to a line, and a view's foot is not cut within a line. It runs within the mode k2-numbers.
internal static class K2DockUi
{
    private sealed class Reader : ICardReader
    {
        public string Name => "now";
        public IReadOnlyList<CardField> Read(PinnedCard card) => new CardField[] { new("Orientation", "+2 of 3"), new("Occupant", "1510") };
    }

    public static async Task Run(ChromeFrame frame)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport(); Vector2I was = tree.Root.Size;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) throw new Exception("docks: " + what); }
        T Part<T>(string name) where T : Control => frame.FindChildren(name, "", true, false).OfType<T>().First(part => part.IsVisibleInTree());
        async Task Drag(Control edge, float by)
        {
            Vector2 from = edge.GetGlobalRect().GetCenter(), to = from + new Vector2(by, 0);
            port.PushInput(new InputEventMouseMotion { Position = from, GlobalPosition = from });
            port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, Position = from, GlobalPosition = from });
            port.PushInput(new InputEventMouseMotion { Position = to, GlobalPosition = to, Relative = to - from, ButtonMask = MouseButtonMask.Left }); await Frames(2);
            port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false, Position = to, GlobalPosition = to }); await Frames(3);
        }
        var cards = new PinnedCards(); PinnedCardsPanel panel = null!;
        panel = new PinnedCardsPanel(cards, () => new Reader(), () => frame.Tokens) { CapControls = true };
        frame.AddDockPanel(DockSide.Right, PinnedCardsPanel.PanelId, "Cards", "palette.pin", panel); cards.Pin(17);
        foreach (Vector2I size in new Vector2I[] { new(1280, 720), new(960, 540) })
        {
            tree.Root.Size = size; await Frames(3); frame.Model.RevealDock(DockSide.Right, PinnedCardsPanel.PanelId, frame.Folds(DockSide.Right)); await Frames(4);
            foreach (Label label in panel.FindChildren("*", nameof(Label), true, false).OfType<Label>().Where(label => label.IsVisibleInTree() && label.AutowrapMode != TextServer.AutowrapMode.Off))
                Check(label.GetLineCount() <= label.Text.Split(' ').Length, $"\"{label.Text}\" stands in {label.GetLineCount()} lines at {size}, {label.Size.X} px");
            var count = Part<Label>("CardsCount"); Control holder = Part<ScrollContainer>("DockScroll");
            Check(count.GetGlobalRect().End.X <= panel.GetGlobalRect().End.X + 1 && panel.GetGlobalRect().Position.X >= holder.GetGlobalRect().Position.X - 1, "the count is not in the dock's sight");
        }
        tree.Root.Size = Sizes; await Frames(3); frame.Model.RevealDock(DockSide.Right, PinnedCardsPanel.PanelId, frame.Folds(DockSide.Right)); await Frames(4);
        float Wide() => panel.FindParent("DockScroll") is Control scroll ? scroll.GetParent<Control>().Size.X : 0;
        float before = Wide(); await Drag(Part<Control>("RightDockEdge"), -90); Check(Math.Abs(Wide() - before - 90) < 2, $"a drag of 90 px gives {Wide() - before}");
        frame.Invalidate(); await Frames(4); Check(Math.Abs(Wide() - before - 90) < 2, "the width is gone after the frame was laid out again");
        await Drag(Part<Control>("RightDockEdge"), 400); Check(Wide() >= Math.Min(before, 90) - 1 && Wide() <= before + 1, $"the panel is dragged away: {Wide()} px");
        await Drag(Part<Control>("RightDockEdge"), -5000); Check(frame.GetCombinedMinimumSize().X <= Sizes.X && Part<Control>("GlobalFrame").Size.X >= FrameFit.MinViewWidth, "the panel is dragged over the views");
        frame.Model.PressRail(DockSide.Right, PinnedCardsPanel.PanelId, frame.Folds(DockSide.Right)); await Frames(3);
        // Every height of the window that a foot gives way at.
        for (int high = 720; high >= 420; high -= 7)
        {
            tree.Root.Size = new Vector2I(1000, high); await Frames(4);
            foreach (ScrollContainer foot in frame.FindChildren("FooterScroll", "", true, false).OfType<ScrollContainer>().Where(foot => foot.IsVisibleInTree()))
            {
                float end = foot.GetGlobalRect().End.Y - (foot.GetHScrollBar().Visible ? foot.GetHScrollBar().Size.Y : 0);
                foreach (Label label in foot.FindChildren("*", nameof(Label), true, false).OfType<Label>().Where(label => label.IsVisibleInTree() && label.Text.Length > 0))
                    for (int line = 0; line < label.GetLineCount(); line++)
                    {
                        float each = label.Size.Y / label.GetLineCount(), top = label.GlobalPosition.Y + line * each;
                        Check(!(top + 3 < end && top + each - 3 > end), $"\"{label.Text}\" is cut within line {line + 1} at a window of {high} px: {top} to {top + each}, seen to {end}, foot {foot.Size.Y}");
                    }
            }
        }
        tree.Root.Size = was; await Frames(3);
        GD.Print("LOOKLAB_K2_DOCKS_PASS");
    }

    private static readonly Vector2I Sizes = new(1280, 720);
}
