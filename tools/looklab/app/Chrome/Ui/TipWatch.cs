using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2, faults of the solver's window: a tooltip that was up, or came up under a resting pointer, stood above a palette, a menu, a
// question or a sheet and covered what that says. The engine has no call that takes a tooltip away, so its window is found by the
// look that the engine gives it, and hidden; the engine frees it with the pointer's next motion. New ones are looked for only
// while an overlay is open, and one of the overlay's own controls stays. The watch ends with the first one after it closed.
public static class TipWatch
{
    private const string Look = "TooltipPanel";
    private static ChromeOverlay? over;
    private static SceneTree? tree;

    // Whether a tooltip may stand: over an open overlay only the overlay's own does.
    public static bool Stands(bool open, bool own) => !open || own;

    // Takes away what is up: a question that stands in the frame itself calls this alone.
    public static void Clear(Node of)
    {
        if (!of.IsInsideTree()) return;
        foreach (Window tip in of.GetTree().Root.FindChildren("*", nameof(PopupPanel), true, false).OfType<Window>().Where(IsTip)) tip.Hide();
    }

    internal static void Open(ChromeOverlay overlay)
    {
        Closed();
        if (!overlay.IsInsideTree()) return;
        Clear(overlay);
        (over, tree) = (overlay, overlay.GetTree()); tree.NodeAdded += Made;
    }

    private static void Closed()
    {
        if (tree == null) return;
        tree.NodeAdded -= Made; (over, tree) = (null, null);
    }

    private static bool IsTip(Window window) => window.ThemeTypeVariation == Look;

    // The engine shows it right after it made it, so it is hidden at the end of the same step, before a frame is drawn.
    private static void Made(Node node)
    {
        if (node is not Window tip || !IsTip(tip)) return;
        if (!GodotObject.IsInstanceValid(over) || !over!.IsOpen) { Closed(); return; }
        if (!Stands(true, over.IsAncestorOf(tip))) Callable.From(() => { if (GodotObject.IsInstanceValid(tip)) tip.Hide(); }).CallDeferred();
    }
}
