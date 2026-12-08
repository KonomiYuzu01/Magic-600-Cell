using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D12 (ADR-D03.42; T4-Q5 (1)): the result of comparing two logs, as a block of a log's pane. Its head names
// the two logs and carries Close. Under it each level reads "equal" or "different" (the saved state, then the history
// with the last entry the logs share), and then each differing orbit has a line with its slots; the orbits scroll
// where they do not fit. It is a row of the pane and no overlay, so both logs stay readable. It is hidden until the
// host gives a result (Show), and Close tells the host (Closed) and hides nothing by itself.
public sealed partial class LogCompareBox : VBoxContainer
{
    public const string BoxName = "LogCompare", TitleName = "CompareTitle", LevelName = "CompareLevel", OrbitName = "CompareOrbit", CloseName = "CompareClose";
    public const string CloseTip = "Close the comparison. The compared log's pane closes and its tab stays";
    private readonly Label title = ChromeWidgets.Text("", "AccentLabel");
    private readonly VBoxContainer levels = new();
    private readonly ScrollContainer scroll = new() { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly VBoxContainer orbits = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public event Action? Closed;
    // The result's lines as the block shows them, top to bottom; none while it is hidden.
    public IReadOnlyList<string> Lines { get; private set; } = Array.Empty<string>();

    public LogCompareBox()
    {
        Name = BoxName; Visible = false;
        var head = new HBoxContainer(); AddChild(head);
        title.Name = TitleName; title.SizeFlagsHorizontal = SizeFlags.ExpandFill; head.AddChild(title);
        Button close = ChromeWidgets.Tool("Close", CloseTip); close.Name = CloseName;
        close.Pressed += () => Safe.Raise(Closed); head.AddChild(close);
        AddChild(levels);
        scroll.AddChild(orbits); AddChild(scroll);
    }

    public void Show(LogComparison? result)
    {
        foreach (VBoxContainer list in new[] { levels, orbits })
            foreach (Node child in list.GetChildren()) { list.RemoveChild(child); child.QueueFree(); }
        Visible = result != null;
        Lines = result?.Lines ?? Array.Empty<string>();
        if (result == null) return;
        title.Text = result.Title;
        foreach (string line in new[] { result.StateLine, result.HistoryLine, result.EntriesLine }.OfType<string>())
        {
            Label level = ChromeWidgets.Text(line); level.Name = LevelName; level.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            levels.AddChild(level, true);
        }
        foreach (OrbitDifference orbit in result.Orbits)
        {
            Label row = ChromeWidgets.Text(orbit.Words, "MicroLabel"); row.Name = OrbitName; row.SetMeta("orbit", orbit.Orbit);
            orbits.AddChild(row, true);
        }
        // The orbits share the pane with the log's text only where there are orbits to read.
        scroll.Visible = result.Orbits.Count > 0;
        SizeFlagsVertical = scroll.Visible ? SizeFlags.ExpandFill : SizeFlags.ShrinkBegin;
    }
}
