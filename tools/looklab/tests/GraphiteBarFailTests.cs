#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

// The bar of `graphite` (GraphiteBar.Laid): a laying that throws takes back what it did before the fault goes on, as its end does. The class needs Godot,
// so the test reads its source; only the real window shows that BarTools and the frame's events are as they were after such a fault.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> GraphiteBarFailTests() => new (string, Action)[]
    {
        ("GraphiteBarFailTakesBackWhatItDid", GraphiteBarFailTakesBackWhatItDid),
    };

    private static void GraphiteBarFailTakesBackWhatItDid()
    {
        string source = Read("app/Chrome/Ui/Style/Forms/graphite/Bar.cs");
        string made = source[source.IndexOf("public Laid(GraphiteBar by, BarParts bar)", StringComparison.Ordinal)..source.IndexOf("private static string Said(", StringComparison.Ordinal)];
        int tried = made.IndexOf("try", StringComparison.Ordinal), caught = made.IndexOf("catch", StringComparison.Ordinal);
        Check(tried > 0 && caught > tried, "the laying has no way back when it throws");
        // Everything that reaches beyond its first line, handlers and dressing, is inside the try; the way back is the end's own, and the fault goes on.
        string[] does = { "back[tools] =", "tools.AddThemeConstantOverride(", "tools.ChildOrderChanged += Queue", "bar.Frame.Recoloured += Queue", "bar.Frame.Redressed += Queue", "bar.Right.AddChild(more)", "Dress(); Queue();" };
        foreach (string one in does) { int at = made.IndexOf(one, StringComparison.Ordinal); Check(at > tried && at < caught, $"`{one}` is not taken back when the laying throws"); }
        string back = made[caught..];
        K2P4InOrder(back, "the way back of a laying that throws", "Dispose();", "more, apart", "QueueFree();", "throw;");
        Check(!back.Contains("throw ", StringComparison.Ordinal), "the fault is not the one that came");
        // What stays hooked to the bar itself draws nothing of a laying that was taken back.
        Check(source.Contains("private void PaintRooms() { if (!gone) ", StringComparison.Ordinal), "the rooms' tray is painted after the laying was taken back");
        string end = source[source.IndexOf("public void Dispose()", StringComparison.Ordinal)..];
        K2P4InOrder(end, "the end of the laying", "tools.ChildOrderChanged -= Queue;", "bar.Frame.Recoloured -= Queue;", "bar.Frame.Redressed -= Queue;", "Safe.Raise(undo)");
    }
}
