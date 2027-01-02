using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// W4: the sheet before a practice copy, with five switches for what comes along (TakeAlong), and the list after it (CameAlong).

// Tab goes through the switches and the two answers, Space switches, Enter makes the copy, Escape leaves. All switches are on at each opening.
// It stays as it is while the host refuses: the sentence stands in it, and it closes only when the copy is being made.
public sealed partial class TakeAlongSheet : ChromeOverlay
{
    public const string SheetName = "TakeAlongSheet", MakeName = "TakeAlongMake", CancelName = "TakeAlongCancel", WhyName = "TakeAlongWhy", SwitchName = "TakeAlong_";
    private readonly List<CheckButton> switches = new();
    private readonly Label why;

    // The kinds that are switched off, by the host's names.
    public event Action<IReadOnlyList<string>>? Asked;
    public IReadOnlyList<string> Left => TakeAlong.Switches.Zip(switches).Where(one => !one.Second.ButtonPressed).Select(one => one.First.Kind).ToArray();

    public TakeAlongSheet(Func<TokenSet> tokens) : base(tokens, .36f, .14f)
    {
        Name = SheetName;
        var column = new VBoxContainer();
        column.AddChild(ChromeWidgets.Text(TakeAlong.Title, "SheetTitle", true));
        foreach (AlongSwitch one in TakeAlong.Switches)
        {
            var button = new CheckButton { Name = SwitchName + one.Kind, Text = one.Words, ButtonPressed = true, FocusMode = FocusModeEnum.All };
            // Enter is the sheet's, wherever the keyboard stands among the switches: the button would take it as its own press.
            button.GuiInput += e => { if (e is InputEventKey { Pressed: true, Echo: false, Keycode: Godot.Key.Enter or Godot.Key.KpEnter, CtrlPressed: false, AltPressed: false, ShiftPressed: false, MetaPressed: false }) { button.AcceptEvent(); Ask(); } };
            button.Toggled += _ => Tell(null);
            switches.Add(button); column.AddChild(button);
        }
        foreach (string line in new[] { TakeAlong.Always, TakeAlong.Never }) column.AddChild(Wrapped(line, "DimLabel"));
        why = Wrapped("", ""); why.Name = WhyName; why.Visible = false; column.AddChild(why);
        column.AddChild(new HSeparator());
        var answers = new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End };
        Button make = ChromeWidgets.Tool(TakeAlong.Make, TakeAlong.Make + " (Enter)"), cancel = ChromeWidgets.Tool(TakeAlong.Cancel, TakeAlong.Cancel + " (Esc)");
        (make.Name, make.ThemeTypeVariation, cancel.Name) = (MakeName, ControlSlots.MainTool, CancelName);
        make.Pressed += () => { if (CanAnswer(answers)) Ask(); }; cancel.Pressed += Close;
        answers.AddChild(make); answers.AddChild(cancel);
        Sheet(column, answers);
    }

    internal static Label Wrapped(string text, string look) =>
        new() { Text = text, ThemeTypeVariation = look, AutowrapMode = TextServer.AutowrapMode.WordSmart, SizeFlagsHorizontal = SizeFlags.ExpandFill };

    public override void Open()
    {
        foreach (CheckButton one in switches) one.SetPressedNoSignal(true);
        Tell(null);
        base.Open();
        switches[0].GrabFocus();
    }

    // Why no copy was made, or null for nothing.
    public void Tell(string? words) => (why.Text, why.Visible) = (words ?? "", words != null);

    private void Ask() { if (IsOpen) Safe.Raise(Asked, Left); }

    public override bool Key(string key)
    {
        switch (key)
        {
            case "Escape": Close(); return true;
            case "Enter" or "Kp Enter": Ask(); return true;
            default: return false;
        }
    }
}

// What came along and what stayed: one line for each kind, with the names of those that have one and the host's reason.
public sealed partial class CameAlongSheet : ChromeOverlay
{
    public const string SheetName = "CameAlongSheet", CloseName = "CameAlongClose", RowName = "CameAlongRow";
    public CameAlong? Shown { get; private set; }

    public CameAlongSheet(Func<TokenSet> tokens) : base(tokens, .44f, .12f) { Name = SheetName; }

    public void Show(CameAlong along)
    {
        Shown = along; SessionWidgets.Clear(Panel);
        TokenSet t = Tokens(); var column = new VBoxContainer(); column.AddChild(ChromeWidgets.Text(CameAlong.Title, "SheetTitle", true));
        AlongRow[] rows = along.Rows.ToArray();
        foreach (bool stays in new[] { false, true })
        {
            AlongRow[] these = rows.Where(row => row.Stays == stays).ToArray();
            if (stays && these.Length == 0) break;
            if (stays) column.AddChild(ChromeWidgets.Text(CameAlong.StayedTitle, "HeadingLabel", true));
            if (these.Length == 0) column.AddChild(TakeAlongSheet.Wrapped(CameAlong.Nothing, "DimLabel"));
            foreach (AlongRow row in these)
            {
                var lines = new VBoxContainer { Name = RowName, SizeFlagsHorizontal = SizeFlags.ExpandFill }; lines.AddThemeConstantOverride("separation", 0); column.AddChild(lines);
                lines.AddChild(TakeAlongSheet.Wrapped(row.Why.Length == 0 ? row.Words : row.Words + ": " + row.Why, ""));
                if (row.Names.Length > 0) lines.AddChild(TakeAlongSheet.Wrapped(row.Names, "DimLabel"));
            }
        }
        column.AddChild(new HSeparator());
        var answers = new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End };
        Button close = ChromeWidgets.Tool("Close", "Close (Esc)"); close.Name = CloseName; close.Pressed += Close; answers.AddChild(close);
        Sheet(column, answers);
        Open(); close.GrabFocus();
    }

    public override bool Key(string key)
    {
        if (key is not ("Escape" or "Enter" or "Kp Enter")) return false;
        Close(); return true;
    }
}
