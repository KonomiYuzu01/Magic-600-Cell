using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// W4: the sheet before a practice copy, with five switches for what comes along (TakeAlong), and the list after it (CameAlong).

// The lines of the practice copy under Local: each is a button with its words.
public static class CopyLines
{
    public const string ButtonName = "PracticeCopy", ChooseName = "PracticeCopyChoose", LineName = "PracticeCopyAlong", ListName = "PracticeCopyList", AgainName = "PracticeCopyAgain";

    // Without words the line is not there. All of them are made at once, so that they always stand in one order.
    public static void Way(Control readouts, string name, string? words, string? why, Action press, bool small = false)
    {
        Button? button = readouts.GetNodeOrNull<Button>(name);
        if (button is null)
        {
            button = new PartButton(name, "", "", small ? ControlSlots.SmallKey : "ToolButton") { AutowrapMode = TextServer.AutowrapMode.WordSmart, Alignment = HorizontalAlignment.Left };
            button.Pressed += press;
            readouts.AddChild(button);
        }
        // The keyboard stays at the lines where the button that had it goes.
        if (words is null && button.HasFocus()) readouts.GetNodeOrNull<Button>(ButtonName)?.GrabFocus();
        (button.Visible, button.Text, button.Disabled, button.TooltipText) = (words is not null, words ?? "", why is not null, why ?? "");
    }
}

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
            Keyed(button, () => button.ButtonPressed = !button.ButtonPressed, Ask);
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
        Keyed(make, Ask, Ask); Keyed(cancel, Close, Close);
        answers.AddChild(make); answers.AddChild(cancel);
        Sheet(column, answers);
        ring = new Control[] { make, cancel };
    }

    private readonly Control[] ring;

    // What Space and Enter do on a control of the sheets. The engine's button leaves both keys to the window after its own press, where Space opens
    // the palette and Enter would be the sheet's: so each is taken here, once.
    internal static void Keyed(Button on, Action space, Action enter) => on.GuiInput += e =>
    {
        if (e is not InputEventKey { Keycode: Godot.Key.Space or Godot.Key.Enter or Godot.Key.KpEnter, CtrlPressed: false, AltPressed: false, ShiftPressed: false, MetaPressed: false } key) return;
        on.AcceptEvent();
        if (key is { Pressed: true, Echo: false }) (key.Keycode == Godot.Key.Space ? space : enter)();
    };

    // The keyboard stays in the sheet, whose controls these are, in this order: what lies beneath it has no key while it is open.
    internal static void Ring(params Control[] order)
    {
        for (int i = 0; i < order.Length; i++)
        {
            Control on = order[i], back = order[Math.Max(0, i - 1)], next = order[Math.Min(order.Length - 1, i + 1)];
            (on.FocusNext, on.FocusPrevious) = (on.GetPathTo(order[(i + 1) % order.Length]), on.GetPathTo(order[(i + order.Length - 1) % order.Length]));
            (on.FocusNeighborTop, on.FocusNeighborLeft, on.FocusNeighborBottom, on.FocusNeighborRight) = (on.GetPathTo(back), on.GetPathTo(back), on.GetPathTo(next), on.GetPathTo(next));
        }
    }

    internal static Label Wrapped(string text, string look) =>
        new() { Text = text, ThemeTypeVariation = look, AutowrapMode = TextServer.AutowrapMode.WordSmart, SizeFlagsHorizontal = SizeFlags.ExpandFill };

    public override void Open()
    {
        foreach (CheckButton one in switches) one.SetPressedNoSignal(true);
        Tell(null);
        base.Open();
        Ring(switches.Concat(ring).ToArray());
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
    public const string SheetName = "CameAlongSheet", CloseName = "CameAlongClose", RowMeta = "row";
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
                var lines = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; lines.SetMeta(RowMeta, row.Words); lines.AddThemeConstantOverride("separation", 0); column.AddChild(lines);
                lines.AddChild(TakeAlongSheet.Wrapped(row.Why.Length == 0 ? row.Words : row.Words + ": " + row.Why, ""));
                if (row.Names.Length > 0) lines.AddChild(TakeAlongSheet.Wrapped(row.Names, "DimLabel"));
            }
        }
        column.AddChild(new HSeparator());
        var answers = new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End };
        Button close = ChromeWidgets.Tool("Close", "Close (Esc)"); close.Name = CloseName; close.Pressed += Close; TakeAlongSheet.Keyed(close, Close, Close); answers.AddChild(close);
        Sheet(column, answers);
        // The arrows move the list, where it is longer than the sheet.
        close.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true, Keycode: Godot.Key.Up or Godot.Key.Down or Godot.Key.Pageup or Godot.Key.Pagedown } key || Panel.FindChildren("*", nameof(ScrollContainer), true, false).OfType<ScrollContainer>().FirstOrDefault() is not { } scroll) return;
            int step = key.Keycode is Godot.Key.Up or Godot.Key.Down ? t.Px("row.height") : Math.Max(1, (int)scroll.Size.Y - t.Px("row.height"));
            scroll.ScrollVertical += key.Keycode is Godot.Key.Up or Godot.Key.Pageup ? -step : step;
            close.AcceptEvent();
        };
        Open(); TakeAlongSheet.Ring(close); close.GrabFocus();
    }

    public override bool Key(string key)
    {
        if (key is not ("Escape" or "Enter" or "Kp Enter")) return false;
        Close(); return true;
    }
}
