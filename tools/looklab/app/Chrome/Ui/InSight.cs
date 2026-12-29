using Godot;

namespace Magic600.Chrome;

// K2: brings what a press has just made into sight in the scrolls around it: the place that Use filled with Preview below it, and
// the question of the orbit rail. It takes the few frames in which the column finds its new height, and then it is over. The place
// in a scroll is no part of a layout, so its history has no step.
internal static class InSight
{
    private const int Frames = 3;

    // The last one wins where not all of them fit.
    public static async void Bring(Node of, params Control[] parts)
    {
        if (!of.IsInsideTree()) return;
        SceneTree tree = of.GetTree();
        for (int frame = 0; frame < Frames; frame++)
        {
            await tree.ToSignal(tree, SceneTree.SignalName.ProcessFrame);
            foreach (Control part in parts)
            {
                if (!GodotObject.IsInstanceValid(part) || !part.IsVisibleInTree()) continue;
                for (Node? up = part.GetParent(); up != null; up = up.GetParent()) if (up is ScrollContainer scroll) scroll.EnsureControlVisible(part);
            }
        }
    }
}
