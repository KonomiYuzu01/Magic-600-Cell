using System;
using Godot;

namespace Magic600.Chrome;

public static class SeenParts
{
    /// <summary>What a part does when its model changed: at once where it is seen, else later (<see cref="WhenSeen"/>). Godot says that a control was
    /// shown before it draws it, and says the same of one that comes into the window.</summary>
    public static WhenSeen WhenSeen(this Control part, Action follow)
    {
        var one = new WhenSeen(() => GodotObject.IsInstanceValid(part) && part.IsVisibleInTree(), follow, Quiet.Window);
        part.VisibilityChanged += one.Shown; return one;
    }
}
