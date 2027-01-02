using System;
using Godot;

namespace Magic600.Chrome;

internal static class SessionCellWidgets
{
    public static void Lamp(Label label, string slot, bool lit, string tip, TokenSet tokens)
    {
        label.Text = lit ? "●" : "○";
        label.TooltipText = tip;
        label.MouseFilter = Control.MouseFilterEnum.Pass;
        label.SetMeta("slot", slot);
        label.AddThemeColorOverride("font_color", tokens.C(lit ? "lamp.active" : "lamp.idle"));
    }
}

public sealed partial class TimerCell : PanelContainer, IShortForm, ISigns
{
    private readonly SessionTimer timer;
    private readonly Func<TokenSet> tokens;
    private readonly Func<double> now;
    private readonly Label time = ChromeWidgets.Text("", "CodeLabel");
    private readonly Label status = ChromeWidgets.Text("", "MicroLabel");
    private readonly Label lamp = ChromeWidgets.Text("", "MicroLabel");
    private readonly Button key = ChromeWidgets.Tool("", SessionTimer.Certifies);
    // While the clock waits for the first act: the solver leaves it stopped instead. What comes and goes stands behind the key, so that
    // the key stays under the pointer.
    private const string Stay = "Keep stopped";
    private readonly Button stay = ChromeWidgets.Tool(Stay, Stay + ": the next act does not start the timer. " + SessionTimer.Certifies);
    // Where the bar has no room for the words of the two keys they stand as icons, and the hover text says the words.
    private bool brief;
    public bool Short { get => brief; set { if (brief == value) return; brief = value; Refresh(); } }
    public float Saved { get; private set; }
    // The style has the clock in a well of its own, with both keys as signs however wide the bar is.
    private bool signs;
    public bool Signs { get => signs; set { if (signs == value) return; signs = value; (ThemeTypeVariation, time.ThemeTypeVariation) = value ? ("BarClock", "BarClockLabel") : ("Chip", "CodeLabel"); Refresh(); } }
    private SolveTime? live;
    // The second that the label shows, or null: it is to be written anew. Unknown is a second of its own.
    private long? shownSecond;
    public event Action<string>? Command;

    public TimerCell(SessionTimer timer, Func<TokenSet> tokens, Func<double> now)
    {
        this.timer = timer;
        this.tokens = tokens;
        this.now = now;
        Name = "TimerCell";
        ThemeTypeVariation = "Chip";
        TooltipText = SessionTimer.Certifies;
        SetMeta("slot", "cell.timer");
        var line = new HBoxContainer { MouseFilter = MouseFilterEnum.Pass };
        AddChild(line);
        line.AddChild(time);
        line.AddChild(lamp);
        key.Name = "TimerKey";
        key.FocusMode = FocusModeEnum.All;
        key.Pressed += () => Safe.Raise(Command, timer.Row);
        line.AddChild(key);
        stay.Name = "TimerStay";
        stay.FocusMode = FocusModeEnum.All;
        stay.Pressed += () => Safe.Raise(Command, SolveTime.StopRow);
        line.AddChild(stay);
        line.AddChild(status);
        Refresh();
    }

    public void Bind(SolveTime? host)
    {
        if (ReferenceEquals(live, host)) return;
        if (live != null && IsInsideTree()) live.Changed -= Refresh;
        live = host; timer.HostRunning = host == null ? null : () => host.Running;
        if (live != null && IsInsideTree()) live.Changed += Refresh;
        shownSecond = null; Refresh();
    }

    public override void _EnterTree() { timer.Changed += Refresh; if (live != null) live.Changed += Refresh; Refresh(); }
    public override void _ExitTree() { timer.Changed -= Refresh; if (live != null) live.Changed -= Refresh; }
    public override void _Process(double delta) => RefreshTime();

    public void Refresh()
    {
        TokenSet t = tokens();
        bool running = live?.Running ?? timer.Running;
        bool waiting = live is { Waiting: true };
        bool stopped = live is { StoppedByHand: true };
        TooltipText = time.TooltipText = live?.Tooltip ?? SessionTimer.Certifies;
        if (waiting || stopped) time.AddThemeColorOverride("font_color", t.C("text.dim"));
        else time.RemoveThemeColorOverride("font_color");
        if (!waiting && stay.HasFocus()) key.GrabFocus();
        stay.Visible = waiting;
        status.Visible = stopped;
        status.Text = stopped ? "stopped" : "";
        if (stopped) status.AddThemeColorOverride("font_color", t.C("text.dim"));
        string lampTip = running ? $"Timer is running. {SessionTimer.Certifies}"
            : waiting ? $"Timer stands: {SolveTime.WaitingHint}. {SessionTimer.Certifies}"
            : stopped ? $"Timer is stopped by hand. {SessionTimer.Certifies}"
            : $"Timer is paused. {SessionTimer.Certifies}";
        SessionCellWidgets.Lamp(lamp, "lamp.running", running, lampTip, t);
        string act = running ? "Pause" : "Start";
        key.TooltipText = act + " the timer. " + SessionTimer.Certifies;
        // Both forms are measured and the one that is due stands last.
        float[] wide = new float[2];
        foreach (bool icons in signs ? new[] { true } : new[] { !brief, brief })
        {
            Face(key, act, icons ? running ? "follow.pause" : signs ? "motion.play" : "script.run" : null, t); Face(stay, Stay, icons ? "task.cancel" : null, t);
            wide[icons ? 1 : 0] = key.GetCombinedMinimumSize().X + (waiting ? stay.GetCombinedMinimumSize().X : 0);
        }
        Saved = signs ? 0 : wide[0] - wide[1]; if (signs) (key.AccessibilityName, stay.AccessibilityName) = (act, Stay);
        key.Disabled = live is { Open: false };
        RefreshTime(); SetProcess(running);
    }

    private static void Face(Button button, string word, string? icon, TokenSet t)
    {
        if (icon != null) { ChromeIcons.Apply(button, icon, t.Px("icon.small")); return; }
        ChromeIcons.Bare(button); button.Text = word;
    }

    // The letters may have another size now, and the two forms other widths.
    public override void _Notification(int what) { if (what == NotificationThemeChanged && IsInsideTree() && IsNodeReady()) Refresh(); }

    private void RefreshTime()
    {
        // Each frame asks; a text is made only for another second.
        double at = now();
        long whole = live != null ? live.Seconds(at) ?? -1 : (long)Math.Floor(timer.Elapsed(at));
        if (shownSecond == whole) return;
        shownSecond = whole; time.Text = live != null ? live.Text(at) : SessionTimer.Text(whole);
    }
}

public sealed partial class SessionCell : PanelContainer
{
    private readonly SessionCellModel model;
    private readonly Func<TokenSet> tokens;

    public SessionCell(SessionCellModel model, Func<TokenSet> tokens)
    {
        this.model = model;
        this.tokens = tokens;
        Name = "SessionCell";
        ThemeTypeVariation = "Chip";
        FocusMode = FocusModeEnum.All;
        SetMeta("slot", "cell.session");
        Refresh();
    }

    public override void _EnterTree()
    {
        model.Changed += Refresh;
        Refresh();
    }

    public override void _ExitTree() => model.Changed -= Refresh;

    public override void _GuiInput(InputEvent e)
    {
        if (e is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } || e.IsActionPressed("ui_accept"))
        {
            AcceptEvent();
            model.Toggle();
        }
    }

    public void Refresh()
    {
        SessionWidgets.Clear(this);
        TokenSet t = tokens();
        SizeFlagsHorizontal = model.Expanded ? SizeFlags.ExpandFill : SizeFlags.Fill;
        TooltipText = model.Expanded ? "Hide session details" : "Show session details";
        if (!model.Expanded)
        {
            var lamps = new HBoxContainer { MouseFilter = MouseFilterEnum.Pass };
            foreach (SessionLamp lamp in model.Lamps)
            {
                Label label = ChromeWidgets.Text("", "MicroLabel");
                SessionCellWidgets.Lamp(label, lamp.Slot, lamp.Lit, lamp.Tip, t);
                lamps.AddChild(label);
            }
            AddChild(lamps);
            return;
        }

        var facts = new GridContainer { Columns = 3, MouseFilter = MouseFilterEnum.Pass };
        foreach (SessionFact fact in model.Facts())
        {
            var pair = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Pass };
            pair.AddChild(ChromeWidgets.Text(fact.Name, "MicroLabel"));
            Label value = ChromeWidgets.Text(fact.Value, fact.Waiting ? "DimLabel" : "MicroLabel", clip: !fact.Waiting);
            value.CustomMinimumSize = new Vector2(t.Px("row.height"), 0);
            pair.AddChild(value);
            facts.AddChild(pair);
        }
        AddChild(facts);
    }
}
