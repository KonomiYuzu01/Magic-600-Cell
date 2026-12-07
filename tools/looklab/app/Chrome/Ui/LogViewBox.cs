using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D14 (ADR-D01.82; ADR-D01.10): a checked log's view of its saved state, a block of the log's pane above
// the log's text. The pane's head carries the binding chip "saved"; the block says which state it shows and what
// that state is, and holds the scrub over the log's history: Back, the scrub and Forward, from before the first
// entry to the saved state. The scrub is direct manipulation, as the preview view's is, so it runs no row, and it
// commits nothing. The block is hidden until its host gives it a view, and it is a row of the pane, no overlay.
public sealed partial class LogViewBox : VBoxContainer
{
    public const string BoxName = "LogView", ScrubName = "LogViewScrub", BackName = "LogViewBack", ForwardName = "LogViewForward";
    public const string PositionName = "LogViewPosition", LineName = "LogViewLine";
    private readonly Button back, forward;
    private readonly HSlider scrub;
    private readonly Label position;
    private readonly VBoxContainer lines = new();
    public LogView? View { get; private set; }

    public LogViewBox()
    {
        Name = BoxName; Visible = false;
        var row = new HBoxContainer(); AddChild(row);
        back = ChromeWidgets.Tool("Back", LogView.BackTip); back.Name = BackName;
        back.Pressed += () => View?.Step(-1);
        scrub = new HSlider { Name = ScrubName, MinValue = 0, Step = 1, SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ShrinkCenter, TooltipText = LogView.ScrubTip };
        scrub.ValueChanged += value => View?.Set((int)value);
        forward = ChromeWidgets.Tool("Forward", LogView.ForwardTip); forward.Name = ForwardName;
        forward.Pressed += () => View?.Step(1);
        row.AddChild(back); row.AddChild(scrub); row.AddChild(forward);
        position = ChromeWidgets.Text("", "AccentLabel"); position.Name = PositionName;
        AddChild(position);
        AddChild(lines);
        AddChild(new HSeparator());
    }

    // The host gives the view, or null to hide the block. The block follows the view's scrub.
    public void Show(LogView? view)
    {
        if (View != null) View.Changed -= Refresh;
        View = view;
        if (View != null) View.Changed += Refresh;
        Refresh();
    }

    private void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        Visible = View != null;
        foreach (Node child in lines.GetChildren()) { lines.RemoveChild(child); child.QueueFree(); }
        if (View is not { } view) return;
        scrub.MaxValue = view.Count; scrub.SetValueNoSignal(view.Position); scrub.Editable = view.Count > 0;
        back.Disabled = view.Position == 0; forward.Disabled = view.AtSaved;
        position.Text = view.PositionWords;
        // The first line is the position's, which the label above says.
        for (int i = 1; i < view.Lines.Count; i++)
        {
            string words = view.Lines[i];
            Label line = ChromeWidgets.Text(words, words == LogView.NotDrawn || words == LogView.NoReplay ? "MicroLabel" : "");
            line.Name = LineName; line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            lines.AddChild(line);
        }
    }
}
