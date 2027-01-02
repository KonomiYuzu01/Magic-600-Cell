#nullable enable
using System;
using System.Collections.Generic;
using Magic600.Chrome;

// The way back from a style whose plans throw after the bar was made (ChromeFrame.Build): the controls that stand in every bar are taken out of it
// before it is freed, and the style that failed lays no bar in the plain window.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> BarWayBackTests() => new (string, Action)[]
    {
        ("BarWayBackFailedStyleLaysNoBar", BarWayBackFailedStyleLaysNoBar),
        ("BarWayBackTakesTheLastingControlsOutFirst", BarWayBackTakesTheLastingControlsOutFirst),
    };

    private static void BarWayBackFailedStyleLaysNoBar()
    {
        object failed = new(), other = new();
        Check(BarLays.By(failed, failed) == null, "the style whose plans could not be laid out lays the bar of the plain window");
        Check(ReferenceEquals(BarLays.By(other, failed), other), "another style that is chosen lays no bar");
        Check(ReferenceEquals(BarLays.By(failed, (object?)null), failed), "a style lays no bar while none has failed");
        Check(BarLays.By((object?)null, failed) == null, "no style lays a bar");
        // The frame asks the rule, with the style that failed.
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        string form = frame[frame.IndexOf("IPartForm? BarForm =>", StringComparison.Ordinal)..]; form = form[..form.IndexOf('\n')];
        Check(form.Contains("BarLays.By(PartStyles.Now, unlaid)", StringComparison.Ordinal), "the bar's form does not ask which style lays it: " + form.Trim());
    }

    // What only the real window shows: that BarTools and Health are whole in the plain bar after the way back, also in Focus, where no bar is made.
    private static void BarWayBackTakesTheLastingControlsOutFirst()
    {
        string build = K2P4Body(Read("app/Chrome/Ui/ChromeFrame.cs"), "private void Build()");
        string back = build[build.IndexOf("catch (Exception error)", StringComparison.Ordinal)..]; back = back[..back.IndexOf("if (plans == null)", StringComparison.Ordinal)];
        K2P4InOrder(back, "the way back", "PutPlansAway(error);", "ChromeWidgets.Detach(BarTools);", "ChromeWidgets.Detach(Health);", "LeaveSeats();", "DetachParts();", "FreeSpent();", "root.QueueFree();");
    }
}
