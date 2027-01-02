#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

// What a style laid in the bar is taken back by one function, from each place where the bar goes: before the next bar, in Focus (where no bar is made),
// when the seats are left and when the frame leaves the tree. The frame needs Godot, so the test reads its source; only the real window shows that
// BarTools is undressed in Focus and after the frame left the tree.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> BarBackTests() => new (string, Action)[]
    {
        ("BarBackOneFunctionFromEachPlace", BarBackOneFunctionFromEachPlace),
    };

    private static void BarBackOneFunctionFromEachPlace()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), seats = Read("app/Chrome/Ui/FrameSeats.cs"), both = frame + seats;
        Check(both.Split("laid.Dispose").Length == 2, "what the style laid in the bar is taken back in more places than one function, or nowhere");
        Check(frame.Contains("private void BarBack() { if (barLaid is { } laid) { barLaid = null; Safe.Raise(laid.Dispose); } }", StringComparison.Ordinal), "no one function takes the style's bar back");
        K2P4InOrder(K2P4Body(frame, "private Control TopBar()"), "the next bar", "BarBack();", "new PanelContainer { Name = \"TopBar\"");
        string arranged = K2P4Body(frame, "private void Arranged()"); arranged = arranged[..arranged.IndexOf("var middle", StringComparison.Ordinal)];
        K2P4InOrder(arranged, "Focus", "if (focus) BarBack();", "if (focus) noticeCard.AddChild(Notice); else");
        K2P4InOrder(K2P4Body(seats, "private void LeaveSeats()"), "the seats are left", "barFor.Goes();", "BarBack();");
        string exit = K2P4Body(frame, "public override void _ExitTree()");
        K2P4InOrder(exit, "the frame leaves the tree", "BarBack();", "barFor.Goes();", "dirty = true;");
    }
}
