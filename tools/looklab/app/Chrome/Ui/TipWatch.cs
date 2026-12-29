using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2, faults of the solver's window: a tooltip that was up, or came up under a resting pointer, stood above a palette, a menu, a
// question or a sheet and covered what that says. The engine has no call that takes a tooltip away, so its window is found by the
// look that the engine gives it, and freed, as the engine frees it with the pointer's next motion: one that is only hidden still
// takes the next Escape (F27 of run 1). New ones are looked for only while an overlay is open, and one of the overlay's own
// controls stays. The watch ends with the first one after it closed.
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
        foreach (Window tip in of.GetTree().Root.FindChildren("*", nameof(PopupPanel), true, false).OfType<Window>().Where(IsTip)) tip.Free();
    }

    // F32 of run 1: the engine asks a control for its tooltip once, so one that stood while a turn was made went on saying the old count.
    // What stands says what the control under the pointer says now.
    public static void Follow(Control? hovered, Vector2 pointer)
    {
        Window? tip = null;
        for (Control? at = hovered; at != null && tip == null; at = at.GetParentControl())
            if (at.GetChildCount() is > 0 and var count && at.GetChild(count - 1) is PopupPanel { Visible: true } last && IsTip(last)) tip = last;
        if (tip?.GetChildren().OfType<Label>().FirstOrDefault() is not { } words || Now(hovered, pointer) is var now && now == words.Text) return;
        if (now.Length == 0) { tip.Free(); return; }
        words.Text = now; tip.ResetSize();
        Rect2 room = tip.IsEmbedded() ? hovered!.GetTree().Root.GetVisibleRect() : DisplayServer.ScreenGetUsableRect(tip.CurrentScreen);
        tip.Position = (Vector2I)((Vector2)tip.Position).Min(room.End - tip.Size).Max(room.Position);
    }

    // The tooltip as the engine looks for it: the control's own, or that of the first one around it that has one.
    private static string Now(Control? control, Vector2 pointer)
    {
        for (; control != null; control = control.GetParentControl())
        {
            if (control.GetTooltip(control.GetGlobalTransform().AffineInverse() * pointer) is { Length: > 0 } words) return words;
            if (control.TopLevel || control.MouseFilter == Control.MouseFilterEnum.Stop) break;
        }
        return "";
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

    // The engine shows it right after it made it, so it is freed at the end of the same step, before a frame is drawn.
    private static void Made(Node node)
    {
        if (node is not Window tip || !IsTip(tip)) return;
        if (!GodotObject.IsInstanceValid(over) || !over!.IsOpen) { Closed(); return; }
        if (!Stands(true, over.IsAncestorOf(tip))) Callable.From(() => { if (GodotObject.IsInstanceValid(tip)) tip.Free(); }).CallDeferred();
    }
}
